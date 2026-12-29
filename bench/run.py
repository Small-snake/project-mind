"""Reproducible multi-user HTTP benchmark against a fresh isolated Compose project."""

import argparse
import hashlib
import json
import math
import os
import secrets
import shutil
import statistics
import subprocess
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from urllib.error import HTTPError
from urllib.parse import urlencode
from urllib.request import Request, urlopen

from provider import DIM, TOPICS, vector

ROOT = Path(__file__).resolve().parents[1]
PROJECTS = 10


def report(**values):
    print(json.dumps(values, ensure_ascii=False), flush=True)


class Bench:
    def __init__(self, workdir, image):
        self.folder = Path(workdir)
        for path in ["compose.yaml", "bench/compose.yaml", "bench/provider.py"]:
            (self.folder / path).parent.mkdir(exist_ok=True)
            shutil.copy(ROOT / path, self.folder / path)
        for folder in ["scripts", "migrations"]:
            shutil.copytree(ROOT / folder, self.folder / folder)
        self.env = {k: v for k, v in os.environ.items() if not k.startswith(("PMIND_", "COMPOSE_"))}
        self.env.update(
            COMPOSE_PROJECT_NAME="pmindbench" + secrets.token_hex(6),
            COMPOSE_FILE="compose.yaml:bench/compose.yaml",
            PMIND_PORT="0",
            PMIND_IMAGE=image,
            PMIND_SETUP_SECRET=secrets.token_hex(32),
            POSTGRES_PASSWORD="",
            APP_PASSWORD="",
        )
        self.clients = []

    def compose(self, *args, stdin=None):
        return subprocess.check_output(
            ["docker", "compose", *args], cwd=self.folder, env=self.env, text=True, input=stdin
        ).strip()

    def sql(self, query):
        return self.compose(
            "exec",
            "-T",
            "db",
            "psql",
            "-XqAt",
            "-U",
            "postgres",
            "-d",
            "pmind",
            "-v",
            "ON_ERROR_STOP=1",
            stdin=query,
        )

    def api(self, path, token="", body=None):
        data = json.dumps(body).encode() if body is not None else None
        req = Request(
            self.url + path,
            data,
            {"Authorization": "Bearer " + token, "Content-Type": "application/json"},
        )
        with urlopen(req, timeout=90) as response:
            return json.load(response)

    def setup(self):
        self.compose("up", "-d", "--wait", "--no-build")
        self.url = "http://" + self.compose("port", "app", "8080") + "/api"
        subprocess.run(
            [
                "curl",
                "-fsS",
                "--retry",
                "10",
                "--retry-all-errors",
                "--retry-delay",
                "1",
                self.url + "/status",
            ],
            check=True,
            stdout=subprocess.DEVNULL,
        )
        self.owner = self.api(
            "/setup",
            body={
                "username": "owner",
                "password": secrets.token_hex(12),
                "secret": self.env["PMIND_SETUP_SECRET"],
            },
        )["token"]
        for i in range(PROJECTS):
            name = f"p{i}"
            user = {"username": "reader" + str(i), "password": secrets.token_hex(10)}
            self.api("/users", self.owner, user)
            path = "/projects/" + self.api("/projects", self.owner, {"name": name})["id"]
            self.api(path + "/members", self.owner, {"username": user["username"], "role": "reader"})
            self.clients.append((name, path, self.api("/login", body=user)["token"]))
        for i, (_, path, _) in enumerate(self.clients):
            try:
                self.api(path + "/search", self.clients[i - 1][2])
            except HTTPError as e:
                if e.code != 403:
                    raise
                e.close()
            else:
                raise RuntimeError("cross-project access allowed")
        key = hashlib.sha256(b"chunks-v1\nhttp://ollama:11434/v1/embeddings\nbench").hexdigest()
        rows = [
            f"({i},'{TOPICS[i] if i < 4 else '其他条款'}','{json.dumps(vector(i))}','{key}')"
            for i in range(40)
        ]
        self.sql(
            "CREATE TABLE buckets(i int PRIMARY KEY,topic text,embedding vector,model text);"
            "INSERT INTO buckets VALUES " + ",".join(rows) + "; ANALYZE buckets;"
        )
        report(
            image=self.env["PMIND_IMAGE"],
            dimensions=DIM,
            projects=PROJECTS,
            denied=PROJECTS,
            database=self.sql(
                "SHOW server_version; SELECT extversion FROM pg_extension WHERE extname='vector';"
            ),
        )

    def seed(self, prev, size):
        start = time.perf_counter()
        stmt = (ROOT / "bench/seed.sql").read_text()
        self.sql(
            stmt.replace(":start_n", str(prev // PROJECTS + 1)).replace(":end_n", str(size // PROJECTS))
        )
        total = int(self.sql("SELECT count(*) FROM records;"))
        if total != size:
            raise RuntimeError(f"expected {size}, saw {total}")
        self.per = size // PROJECTS
        report(
            records=size,
            seed_s=round(time.perf_counter() - start, 1),
            db_mib=int(self.sql("SELECT pg_database_size(current_database())/1048576;")),
        )

    def probe(self, mode, i):
        name, path, token = self.clients[i % PROJECTS]
        topic = (i % PROJECTS + i // PROJECTS) % 4
        q = TOPICS[topic] if topic % 2 else TOPICS[topic][:2]
        start = time.perf_counter()
        result = self.api(path + "/search?" + urlencode({"q": q, "mode": mode}), token)
        elapsed = (time.perf_counter() - start) * 1000
        records = result["records"]
        versions = result["versions"]
        expected = (self.per - topic) // 400 + int(topic != 0)
        evidence = [r for v in versions for r in v["evidence"]]
        if (
            result["search_mode"] != mode
            or result["semantic_status"] != "ready"
            or len(records) != min(50, self.per // 40)
            or len(versions) != min(50, expected)
            or len(evidence) != len(versions)
            or any(
                not r["text"].startswith(name + "|") or q not in r["text"] for r in records + evidence
            )
        ):
            raise RuntimeError(
                f"incorrect or out-of-scope results: {name} {mode} {q} {len(records)} {len(versions)} {result['semantic_status']} {result['search_mode']}"
            )
        return elapsed

    def measure(self, mode, count, workers):
        with ThreadPoolExecutor(workers) as pool:

            def query(i):
                return self.probe(mode, i)

            list(pool.map(query, range(PROJECTS)))
            start = time.perf_counter()
            samples = sorted(pool.map(query, range(count)))
            duration = time.perf_counter() - start
        report(
            records=self.per * PROJECTS,
            mode=mode,
            workers=workers,
            n=count,
            rps=round(count / duration, 2),
            p50_ms=round(statistics.median(samples), 2),
            p95_ms=round(samples[math.ceil(count * 0.95) - 1], 2),
            max_ms=round(samples[-1], 2),
        )

    def memory(self):
        def peak(service):
            stats = self.compose(
                "exec",
                "-T",
                service,
                "sh",
                "-c",
                "cat /sys/fs/cgroup/memory.peak 2>/dev/null || echo 0",
            )
            return round(int(stats) / 1048576, 1)

        report(records=self.per * PROJECTS, app_peak_mib=peak("app"), db_peak_mib=peak("db"))

    def queue(self, deadline):
        # Use an extra project so the search corpus and metrics stay unchanged.
        pid = self.api("/projects", self.owner, {"name": "queue"})["id"]
        start = time.perf_counter()
        self.sql(
            f"INSERT INTO records(project_id,text,source,author) SELECT '{pid}', '新增 '||i,'测试','owner' FROM generate_series(1,512) i;"
        )
        while time.perf_counter() - start < deadline:
            if (
                self.sql(f"SELECT count(*) FROM search_items WHERE project_id='{pid}' AND model<>'';")
                == "512"
            ):
                report(queue_n=512, queue_s=round(time.perf_counter() - start, 2))
                return
            time.sleep(0.1)
        done = int(
            self.sql(f"SELECT count(*) FROM search_items WHERE project_id='{pid}' AND model<>'';")
        )
        report(queue_n=512, completed=done, timeout_s=deadline)
        raise RuntimeError("indexing timeout")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--image", default="projectmind:dev")
    parser.add_argument("--max", type=int, choices=(10000, 100000, 1000000), default=10000)
    parser.add_argument("--workers", type=int, default=8)
    parser.add_argument("--requests", type=int, default=80)
    parser.add_argument("--queue-timeout", type=int, default=600)
    parser.add_argument(
        "--baseline", action="store_true", help="Omit the new index for the pre-optimization image"
    )
    args = parser.parse_args()
    if min(args.workers, args.requests, args.queue_timeout) < 1:
        parser.error("choose positive counts")
    with tempfile.TemporaryDirectory() as folder:
        b = Bench(folder, args.image)
        if args.baseline:
            # Only the ephemeral copy is changed. Keep the old image and schema together.
            (b.folder / "migrations/005-search.sql").write_text("-- intentionally omitted for baseline")
        report(baseline=args.baseline)
        try:
            b.setup()
            prev = 0
            for size in (10000, 100000, 1000000):
                if size > args.max:
                    break
                b.seed(prev, size)
                for mode in ("keyword", "semantic", "hybrid"):
                    b.measure(mode, args.requests, args.workers)
                b.memory()
                prev = size
            b.queue(args.queue_timeout)
        finally:
            b.compose("down", "--volumes", "--timeout", "1")


if __name__ == "__main__":
    main()
