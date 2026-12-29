"""Run only on the disposable stack created here, never the developer's .env."""

import json
import os
import secrets
import shutil
import subprocess
import tempfile
import time
import unittest
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from urllib.error import HTTPError
from urllib.parse import urlencode

ROOT = Path(__file__).resolve().parents[1]


class Stack(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        global api
        tmp = tempfile.TemporaryDirectory()
        cls.addClassCleanup(tmp.cleanup)
        cls.work = Path(tmp.name)
        for name in ["compose.yaml", "tests/provider.yaml", "tests/provider.py"]:
            (cls.work / name).parent.mkdir(exist_ok=True)
            shutil.copy(ROOT / name, cls.work / name)
        for folder in ["scripts", "migrations"]:
            shutil.copytree(ROOT / folder, cls.work / folder)
        os.environ.update(
            COMPOSE_PROJECT_NAME="pmindregr" + secrets.token_hex(6),
            COMPOSE_FILE="compose.yaml:tests/provider.yaml",
            PMIND_PORT="0",
            PMIND_SETUP_SECRET=secrets.token_hex(32),
            APP_PASSWORD="",
            POSTGRES_PASSWORD="",
            PMIND_CHAT_PROJECTS="",
            PMIND_FIXTURE_PATH="/api/embed",
            PMIND_FIXTURE="1",
            PMIND_IMAGE=os.environ.get("PMIND_TEST_IMAGE", "projectmind:dev"),
        )
        os.environ.pop("PMIND_DB", None)
        os.environ.pop("COMPOSE_ENV_FILES", None)
        cls.prepare()
        cls.addClassCleanup(cls.compose, "down", "--volumes", "--timeout", "1")
        cls.compose("up", "-d", "--no-build", "--wait")
        os.environ["PMIND_URL"] = "http://" + cls.compose("port", "app", "8080")
        import semantic as api

        api.base = os.environ["PMIND_URL"] + "/api"
        api.token = ""
        cls.run_cmd(
            "curl",
            "-fsS",
            "--retry-all-errors",
            "--retry",
            "10",
            "--retry-delay",
            "1",
            api.base + "/status",
        )
        assert not api.request("/status")["initialized"]
        api.token = api.request(
            "/setup",
            {
                "username": "owner",
                "password": secrets.token_hex(8),
                "secret": os.environ["PMIND_SETUP_SECRET"],
            },
        )["token"]

    @classmethod
    def prepare(cls):
        pass

    @classmethod
    def run_cmd(cls, *args):
        return subprocess.check_output(args, cwd=cls.work, text=True).strip()

    @classmethod
    def compose(cls, *args):
        return cls.run_cmd("docker", "compose", *args)

    def sql(self, db, stmt):
        return self.compose(
            "exec",
            "-T",
            "db",
            "psql",
            "-U",
            "postgres",
            "-d",
            db,
            "-v",
            "ON_ERROR_STOP=1",
            "-Atc",
            stmt,
        )


class PrivateCA(Stack):
    @classmethod
    def prepare(cls):
        # Generated per stack. Only the test HTTPS provider gets the leaf private key.
        def openssl(*args):
            subprocess.run(["openssl", *args], cwd=cls.work, check=True, stderr=subprocess.PIPE)

        openssl("req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1",
                "-subj", "/CN=ProjectMind Test CA", "-addext", "basicConstraints=critical,CA:TRUE",
                "-keyout", "ca.key", "-out", "ca.pem")
        openssl("req", "-new", "-newkey", "rsa:2048", "-nodes", "-subj", "/CN=ollama",
                "-keyout", "server.key", "-out", "server.csr")
        (cls.work / "extensions").write_text("subjectAltName=DNS:ollama\nextendedKeyUsage=serverAuth\n")
        openssl("x509", "-req", "-in", "server.csr", "-CA", "ca.pem", "-CAkey", "ca.key",
                "-CAcreateserial", "-days", "1", "-extfile", "extensions", "-out", "server.pem")
        (cls.work / "ca.pem").chmod(0o644)
        (cls.work / "tls.yaml").write_text("""services:
  ollama:
    volumes:
      - ./server.key:/server.key:ro
      - ./server.pem:/server.pem:ro
  app:
    environment:
      PMIND_EMBED_URL: https://ollama:11434/api/embed
""")
        shutil.copy(ROOT / "compose.ca.yaml", cls.work)
        os.environ["PMIND_CA_HOST_FILE"] = str(cls.work / "ca.pem")
        os.environ["COMPOSE_FILE"] += ":tls.yaml:compose.ca.yaml"

    def test_discovery_and_chat(self):
        config = dict(base_url="https://ollama:11434/v1", key="test-chat-only")
        self.assertIn("fixture-chat", api.request("/settings/chat/models", config)["models"])
        self.assertTrue(api.request("/settings/chat/test", dict(config, model="fixture-chat"))["ok"])

    def test_embeddings(self):
        api.project = "/projects/" + api.request("/projects", {"name": "TLS"})["id"]
        api.request(api.project + "/records", {"text": "历史订单保留"})
        api.wait_indexed()
        self.assertEqual(api.search("购买记录", "semantic")["search_mode"], "semantic")

    def test_cli_requires_explicit_ca(self):
        def search(*options):
            return self.run_cmd(
                "docker", "run", "--rm", "--network", os.environ["COMPOSE_PROJECT_NAME"] + "_default",
                "--tmpfs", "/tmp:mode=1777", "-w", "/tmp", "-e", "PMIND_SERVER=https://ollama:11434",
                "-e", "PMIND_TOKEN=fixture", "-v", f"{self.work}/ca.pem:/ca.pem:ro",
                *options, os.environ["PMIND_IMAGE"], "sh", "-ec",
                'pmind init --server "$PMIND_SERVER" --project 00000000-0000-0000-0000-000000000001; pmind search --json',
            )
        with self.assertRaises(subprocess.CalledProcessError):
            search()
        self.assertEqual(json.loads(search("-e", "PMIND_CA_FILE=/ca.pem"))["records"], [])


class Regressions(Stack):
    def setUp(self):
        self.pid = api.request("/projects", {"name": self._testMethodName})["id"]
        api.project = "/projects/" + self.pid
        api.request(
            "/settings/chat",
            {
                "base_url": "http://ollama:11434/v1",
                "model": "fixture-chat",
                "key": "test-chat-only",
                "projects": [self.pid],
            },
        )

    def post(self, path, **body):
        return api.request(api.project + "/" + path, body)

    def rule(self, record, body, publish=False, title="归档"):
        return self.post("versions", title=title, body=body, record_ids=[record["id"]], publish=publish)

    def decide(self, rule, action="approve", **fields):
        return self.post("versions/" + rule["id"] + "/decision", action=action, **fields)

    def test_question_prioritizes_matching_evidence_before_limit(self):
        records = [self.post("records", text=f"背景资料 {i}") for i in range(8)]
        records += [self.post("records", text="补签期限为三天"), self.post("records", text="历史订单保留一年")]
        self.post("versions", title="需求汇总", body="参见原文",
                  record_ids=[r["id"] for r in records], publish=True)
        api.wait_indexed()
        for q, expected in [("补签期限", records[8]), ("购买记录期限", records[9])]:
            with self.subTest(q=q):
                self.assertEqual(self.post("ask", question=q)["evidence"], [expected])

    def test_question_rechecks_standalone_record_after_inference(self):
        record = self.post("records", text="并发退款规则为七天")
        with ThreadPoolExecutor(max_workers=1) as workers:
            future = workers.submit(self.post, "ask", question="并发退款规则")
            try:
                self.compose("exec", "-T", "ollama", "sh", "-ec",
                             "for i in $(seq 100); do test ! -f /tmp/asked || exit 0; sleep .1; done; exit 1")
                self.decide(self.rule(record, "七天"), "reject")
            finally:
                self.compose("exec", "-T", "ollama", "touch", "/tmp/resume")
            with self.assertRaises(HTTPError) as stale:
                future.result()
            with stale.exception:
                self.assertEqual(stale.exception.code, 409)
        with self.assertRaises(HTTPError) as empty:
            self.post("ask", question="并发退款规则")
        with empty.exception:
            self.assertEqual(empty.exception.code, 422)

    def test_logout_audits_project_token_once(self):
        key = self.post("tokens", name="cli")
        owner = api.token
        try:
            api.token = key["token"]
            for _ in range(2):
                api.request("/logout", {})
        finally:
            api.token = owner
        self.assertEqual(api.request(api.project + "/tokens"), [])
        log = api.request(api.project + "/audit")["entries"]
        self.assertEqual([(e["actor"], e["event"]["revoked"]) for e in log if "revoked" in e["event"]],
                         [("owner", key["id"])])
        self.assertNotIn(key["token"], str(log))

    def test_import_never_creates_blank_citations(self):
        for text in ["x" * 65536 + "\n", " " * 35000 + "\n字" + "y" * 35000, "a" * 65532 + "末尾\n"]:
            with self.subTest(length=len(text)):
                ids = self.post("import", documents=[dict(source="notes.md", text=text)])["records"]
                parts = [api.request(api.project + "/records/" + i)["text"] for i in ids]
                self.assertEqual("".join(parts), text)
                self.assertTrue(all(part.strip() and len(part.encode()) <= 65536 for part in parts))
        # Excessive padding cannot always be preserved within nonblank 64 KiB records.
        with self.assertRaises(HTTPError) as invalid:
            self.post("import", documents=[dict(source="padding.md", text="a" + " " * 70000)])
        with invalid.exception:
            self.assertEqual(invalid.exception.code, 400)

    def test_empty_legacy_vector_is_not_dimension_sample(self):
        empty = self.post("records", text="旧记录")
        self.post("records", text="历史订单保留")
        api.wait_indexed()
        self.sql("pmind", f"""UPDATE search_items SET chunks='{{}}',retry_at='-infinity'
                              WHERE item_id='{empty["id"]}'""")
        self.sql("pmind", f"""UPDATE search_items SET retry_at=now() WHERE project_id='{self.pid}'
                              AND item_id<>'{empty["id"]}'""")
        self.assertEqual(api.search("购买记录", "semantic")["search_mode"], "semantic")

    def test_approval_checks_reviewed_version(self):
        r = self.post("records", text="评审")
        old = self.rule(r, "7天", True)
        a, b = self.rule(r, "15天"), self.rule(r, "10天")
        self.decide(a, expected_active_id=old["id"])
        with self.assertRaises(HTTPError) as stale:
            self.decide(b, expected_active_id=old["id"])
        with stale.exception:
            self.assertEqual(stale.exception.code, 409)
        with self.assertRaises(HTTPError) as missing:
            self.decide(b)
        with missing.exception:
            self.assertEqual(missing.exception.code, 422)
        self.assertCountEqual(
            [(v["id"], v["state"]) for v in api.search("")["versions"]],
            [(a["id"], "active"), (b["id"], "pending")],
        )
        self.decide(b, expected_active_id=a["id"])
        first = self.rule(r, "初版", title="新规")
        second = self.rule(r, "次版", title="新规")
        self.decide(first, expected_active_id=None)
        with self.assertRaises(HTTPError) as changed:
            self.decide(second, expected_active_id=None)
        with changed.exception:
            self.assertEqual(changed.exception.code, 409)

    def test_concurrent_approvals_have_one_winner(self):
        record = self.post("records", text="会议纪要")
        old = self.rule(record, "7天", True)
        proposals = [self.rule(record, body) for body in ["10天", "15天"]]

        def approve(rule):
            try:
                self.decide(rule, expected_active_id=old["id"])
                return 200
            except HTTPError as error:
                with error:
                    return error.code

        with ThreadPoolExecutor(max_workers=2) as workers:
            self.assertCountEqual(workers.map(approve, proposals), [200, 409])
        self.assertCountEqual([v["state"] for v in api.search("")["versions"]], ["active", "pending"])

    def test_index_survives_status_changes(self):
        r = self.post("records", text="评审")
        accept = self.rule(r, "历史订单仍然保留。")
        reject = self.rule(r, "另一个提案")
        split = self.rule(r, "拆分提案")
        api.wait_indexed()

        def revisions():
            return dict(
                line.split("|")
                for line in self.sql(
                    "pmind",
                    f"SELECT item_id,xmin FROM search_items WHERE project_id='{self.pid}' AND kind='version'",
                ).splitlines()
            )

        before = revisions()
        self.decide(accept, expected_active_id=None)
        self.decide(reject, "reject")
        after = revisions()
        self.assertEqual(before, after)
        result = api.search("购买记录", "semantic")
        self.assertEqual(result["semantic_status"], "ready")
        self.assertEqual(
            [(v["id"], v["state"]) for v in result["versions"]], [(accept["id"], "active")]
        )
        self.decide(split, "split", title="历史订单")
        self.assertNotEqual(revisions()[split["id"]], before[split["id"]])
        api.wait_indexed()
        self.assertIn(split["id"], [v["id"] for v in api.search("购买记录", "semantic")["versions"]])

    def test_active_and_unlinked_before_paging(self):
        proof = self.post("records", text="  PM 确认用户注销账号后，历史订单仍然保留。\n")
        note = self.post("records", text="独立确认的原话")
        self.rule(proof, "历史订单继续保留", True, title="simulate failure 归档")
        for i in range(50):
            linked = self.post("records", text=f"独立确认 草案{i}")
            self.rule(linked, "待定", title="simulate failure 归档")
        api.wait_indexed()
        self.assertTrue(api.search("归档", "keyword")["more"])
        for q, expected in [("simulate failure", proof), ("归档", proof), ("独立确认", note)]:
            with self.subTest(q=q):
                self.assertEqual(self.post("ask", question=q)["evidence"], [expected])

    def test_long_original_and_semantic_excerpt(self):
        text = (
            " " * 800 + "🧾文" * 2300 + "文" * 13500 + "\r\n  PM 确认历史订单保留七天。\n" + "完" * 2400
        )
        r = self.post("records", text=text)
        api.wait_indexed()
        for question in ["历史订单", "购买记录", "保留七天"]:
            with self.subTest(question=question):
                entry = self.post("ask", question=question)["evidence"][0]
                self.assertEqual(entry["text"], text)
                self.assertEqual(entry["id"], r["id"])
                excerpt = text[entry["excerpt_start"] : entry["excerpt_end"]]
                self.assertIn("PM 确认历史订单保留七天。", excerpt)
                self.assertLess(len(excerpt), 18000)
        self.assertEqual(api.request(api.project + "/records/" + r["id"]), r)
        self.rule(r, "客户资料留存", True)
        api.wait_indexed()
        entry = self.post("ask", question="购买记录")["evidence"][0]
        self.assertIn("PM 确认历史订单保留七天。", text[entry["excerpt_start"] : entry["excerpt_end"]])


class SearchPerformance(Stack):
    def setUp(self):
        pid = api.request("/projects", {"name": self._testMethodName})["id"]
        self.pid = pid
        self.path = api.project = "/projects/" + pid

    def test_online_index_upgrade(self):
        self.sql("pmind", "DROP INDEX IF EXISTS search_model_queue")
        self.run_cmd("sh", "scripts/upgrade-performance.sh")
        self.assertEqual(
            self.sql(
                "pmind",
                "SELECT indisvalid FROM pg_index WHERE indexrelid='search_model_queue'::regclass",
            ),
            "t",
        )

    def test_short_batch_preserves_alignment_and_publication(self):
        # Atomic import makes exactly eight documents available together.
        docs = [
            {"source": "x.md", "text": "batch-only " + ("历史订单" if i % 2 else "头像") + str(i)}
            for i in range(8)
        ]
        api.request(self.path + "/import", {"documents": docs})
        api.wait_indexed()
        self.assertCountEqual(
            [r["text"] for r in api.search("购买记录", "semantic")["records"]],
            [d["text"] for d in docs[1::2]],
        )

    def test_model_rollover_and_retry_are_distinct(self):
        api.request(self.path + "/records", {"text": "历史订单"})
        api.wait_indexed()
        # Force both lower and higher stale fingerprints and a future retry.
        self.sql(
            "pmind",
            f"""UPDATE search_items SET model='zz-old', retry_at=now()+interval '20 minutes'
                           WHERE project_id='{self.pid}'""",
        )
        self.assertEqual(api.search("")["semantic_status"], "unavailable")
        api.request(self.path + "/records", {"text": "购买记录"})

        for _ in range(50):
            results = api.search("购买记录", "semantic")
            if results["search_mode"] == "semantic":
                break
            time.sleep(0.1)
        self.assertEqual(results["search_mode"], "semantic")
        self.assertEqual(len(results["records"]), 1)
        self.sql(
            "pmind",
            f"""UPDATE search_items SET retry_at='-infinity'
                           WHERE project_id='{self.pid}'""",
        )
        api.wait_indexed()
        self.assertEqual(len(api.search("购买记录", "semantic")["records"]), 2)

    def test_rejected_batch_recovers_healthy_records(self):
        docs = [{"source": "ref.md", "text": t} for t in ["历史订单", "reject-index", "普通文档"]]
        api.request(self.path + "/import", {"documents": docs})

        for _ in range(70):
            state = api.search("购买记录", "semantic")
            if state["semantic_status"] == "unavailable" and state["search_mode"] == "semantic":
                break
            time.sleep(0.1)
        self.assertEqual(state["semantic_status"], "unavailable")
        self.assertEqual([r["text"] for r in state["records"]], ["历史订单"])
        self.assertEqual(
            self.sql(
                "pmind", f"SELECT count(*) FROM search_items WHERE project_id='{self.pid}' AND model=''"
            ),
            "1",
        )

    def test_rank_multi_chunk_and_pagination(self):
        api.request(self.path + "/records", {"text": "空" * 850 + "历史订单"})
        self.sql(
            "pmind",
            f"""INSERT INTO records(project_id,text,author,source)
            SELECT '{self.pid}', '历史订单 '||n,'owner','a' FROM generate_series(1,55) n""",
        )
        api.wait_indexed()

        for mode in ["semantic", "hybrid"]:
            first = api.search("购买记录", mode)
            second = api.request(
                self.path + "/search?" + urlencode({"q": "购买记录", "mode": mode, "offset": 50})
            )
            self.assertTrue(first["more"])
            self.assertFalse(second["more"])
            ids = [r["id"] for r in first["records"] + second["records"]]
            self.assertEqual(len(set(ids)), 56)
            self.assertEqual(ids, sorted(ids))


class Team(Stack):
    def setUp(self):
        self.owner = api.token
        self.addCleanup(setattr, api, "token", self.owner)
        self.pid = api.request("/projects", {"name": self._testMethodName})["id"]
        self.p = api.project = "/projects/" + self.pid

    def denied(self, code, path, body=None):
        with self.assertRaises(HTTPError) as rejected:
            api.request(path, body)
        with rejected.exception as error:
            self.assertEqual(error.code, code)

    def test_accounts_and_logs(self):
        user = {"username": "member", "password": "12345678"}
        api.request("/users", user)
        accounts = api.request("/users")
        self.assertNotIn("password", str(accounts))
        target = "/users/" + next(u["id"] for u in accounts if u["username"] == "member")
        admin = "/users/" + next(u["id"] for u in accounts if u["admin"])
        self.denied(400, admin, {"action": "disable"})
        self.denied(400, target, {"action": "reset", "password": "1234567"})
        api.request(self.p + "/members", {"username": "member", "role": "reader"})
        session = api.token = api.request("/login", user)["token"]
        self.denied(403, "/users")
        self.denied(403, target, {"action": "disable"})
        self.denied(403, "/audit")
        self.denied(403, self.p + "/audit")
        self.denied(403, self.p + "/import", {"documents": [{"source": "secret.md", "text": "test"}]})
        self.denied(
            403, "/settings/chat/test", {"base_url": "http://ollama:11434/v1", "model": "fixture-chat"}
        )
        token = api.request(self.p + "/tokens", {"name": "script"})["token"]
        api.token = self.owner
        api.request(target, {"action": "reset", "password": "new12345"})
        self.denied(401, "/login", user)
        for api.token in [session, token]:
            self.denied(401, self.p + "/search")
        user["password"] = "new12345"
        session = api.request("/login", user)["token"]
        api.token = session
        token = api.request(self.p + "/tokens", {"name": "other"})["token"]
        api.token = self.owner
        api.request(target, {"action": "disable"})
        self.denied(401, "/login", user)
        api.request(target, {"action": "enable"})
        for api.token in [session, token]:
            self.denied(401, self.p + "/search")
        api.token = self.owner
        self.assertTrue(api.request("/login", user)["token"])
        api.request(self.p + "/members", {"username": "member", "role": "maintainer"})
        api.request(self.p + "/members", {"username": "owner", "role": "reader"})
        self.denied(400, target, {"action": "disable"})
        api.request(self.p + "/members", {"username": "owner", "role": "maintainer"})
        log = api.request("/audit")["entries"]
        self.assertNotIn(user["password"], str(log))
        self.assertEqual(
            [e["event"]["action"] for e in log[:4]], ["enable", "disable", "reset", "create_user"]
        )
        self.assertTrue(all(e["actor"] == "owner" for e in log[:4]))

    def test_probe_uses_only_synthetic_material(self):
        url = "/settings/chat"
        before = api.request(url)
        config = {
            "base_url": "http://ollama:11434/v1",
            "model": "fixture-chat",
            "key": "test-chat-only",
        }
        result = api.request(url + "/test", config)
        self.assertTrue(result["ok"])
        self.assertNotIn("test-chat-only", str(result))
        self.assertEqual(api.request(url), before)
        self.denied(502, url + "/test", {**config, "key": "wrong"})
        api.request(url, {**config, "projects": []})
        del config["key"]
        self.assertTrue(api.request(url + "/test", config)["ok"])
        self.denied(400, url + "/test", {**config, "base_url": "http://localhost:8000"})

    def test_import_exact_text_category_conflict_and_project_audit(self):
        p = self.p
        docs = [
            {"text": "历史订单 原话🧾\r\n" * 4200, "source": "订单.docx", "category": "产品"},
            {"text": "  历史订单\n", "source": "复盘.pdf", "category": "运维"},
        ]
        self.denied(400, p + "/import", {"documents": [docs[1], {"source": "空.md", "text": " "}]})
        self.assertEqual(api.search("")["records"], [])
        report = api.request(p + "/import", {"documents": docs})
        self.assertEqual(report["documents"], 2)
        records = api.search("")["records"]
        self.assertEqual(len(records), 3)
        self.assertEqual(
            "".join(r["text"] for r in reversed(records) if r["category"] == "产品"), docs[0]["text"]
        )
        r = records[0]
        self.assertEqual(r["text"], docs[1]["text"])
        self.assertEqual(api.request(p + "/categories"), ["产品", "运维"])
        rule = {"title": "售后", "body": "7天", "record_ids": [r["id"]]}
        api.request(p + "/versions", {**rule, "publish": True})
        api.request(p + "/versions", {**rule, "body": "14天"})

        api.wait_indexed()
        for mode in ["keyword", "semantic", "hybrid"]:
            data = api.request(
                p + "/search?" + urlencode({"mode": mode, "category": "运维", "q": "历史订单"})
            )
            self.assertEqual(data["records"], [r])
            self.assertEqual(len(data["versions"]), 2)
            self.assertTrue(next(v for v in data["versions"] if v["state"] == "pending")["conflict"])
        path = "/conflicts?" + urlencode({"title": "售后"})
        self.assertCountEqual([v["body"] for v in api.request(p + path)], ["7天", "14天"])
        other = "/projects/" + api.request("/projects", {"name": "其他项目"})["id"]
        self.assertEqual(api.request(other + path), [])
        self.assertEqual(api.request(other + "/categories"), [])
        self.denied(404, other + "/records/" + r["id"] + "/category", {"category": "技术"})
        api.request(p + "/records/" + r["id"] + "/category", {"category": "技术"})
        self.assertEqual(api.request(p + "/records/" + r["id"])["text"], r["text"])
        self.assertEqual(api.request(p + "/search?" + urlencode({"category": "运维"}))["versions"], [])
        log = api.request(p + "/audit")["entries"]
        self.assertIn("import", str(log))
        self.assertNotIn("原话🧾", str(log))
        self.assertNotIn("import", str(api.request(other + "/audit")))
        api.token = api.request(p + "/tokens", {"name": "tool", "write": True})["token"]
        self.denied(403, p + "/audit")
        self.denied(403, p + "/import", {"documents": docs})

    def test_upgrade_repeatable(self):
        # Recreate the pre-upgrade shape on the disposable database with existing data.
        r = api.request(self.p + "/records", {"text": "  保持原样\r\n"})
        self.sql(
            "pmind",
            "ALTER TABLE records DROP COLUMN category; ALTER TABLE users DROP COLUMN disabled; DROP TABLE account_audit",
        )
        for _ in range(2):
            self.run_cmd("sh", "scripts/upgrade-team.sh")
            self.run_cmd("sh", "scripts/upgrade-performance.sh")
        self.assertEqual(api.request(self.p + "/categories"), [])
        self.assertEqual(api.request(self.p + "/records/" + r["id"]), r)
        self.assertFalse(api.request("/users")[0]["disabled"])


class DatabaseSwitch(Stack):
    def test_switched_database_backup_and_upgrade(self):
        self.run_cmd("sh", "scripts/backup.sh", "before.dump")
        self.run_cmd("sh", "scripts/restore.sh", "before.dump", "restored_pmind")
        (self.work / ".env").write_text("PMIND_DB = restored_pmind\n")
        self.compose("up", "-d", "--no-build", "--wait", "--timeout", "1", "app")
        self.assertEqual(self.compose("exec", "-T", "app", "printenv", "PMIND_DB"), "restored_pmind")
        self.sql("restored_pmind", "INSERT INTO projects(name) VALUES('after-restore')")
        self.run_cmd("sh", "scripts/backup.sh", "new.dump")
        self.run_cmd("sh", "scripts/restore.sh", "new.dump", "inspect_pmind")
        self.assertEqual(
            self.sql("inspect_pmind", "SELECT count(*) FROM projects WHERE name='after-restore'"), "1"
        )
        self.sql("restored_pmind", "DROP TRIGGER index_version ON versions")
        self.run_cmd("sh", "scripts/upgrade-search.sh")
        self.assertEqual(
            self.sql("restored_pmind", "SELECT count(*) FROM pg_trigger WHERE tgname='index_version'"),
            "1",
        )
        for script, args in [
            ("backup", ["conflict.dump"]),
            ("upgrade-search", []),
            ("upgrade-team", []),
            ("upgrade-performance", []),
        ]:
            with self.assertRaises(subprocess.CalledProcessError):
                self.run_cmd("env", "PMIND_DB=pmind", "sh", f"scripts/{script}.sh", *args)
        self.assertFalse((self.work / "conflict.dump").exists())
        # An ephemeral override may have disappeared from the deployer's shell.
        (self.work / ".env").write_text("")
        self.run_cmd("sh", "scripts/backup.sh", "runtime.dump")
        self.run_cmd("sh", "scripts/restore.sh", "runtime.dump", "runtime_check")
        self.assertEqual(
            self.sql("runtime_check", "SELECT count(*) FROM projects WHERE name='after-restore'"), "1"
        )

        for script in ["upgrade-search", "upgrade-team", "upgrade-performance"]:
            with self.subTest(script=script), self.assertRaises(subprocess.CalledProcessError):
                self.run_cmd("sh", f"scripts/{script}.sh")
        (self.work / ".env").write_text("PMIND_DB=restored_pmind\n")
        for script in ["upgrade-team", "upgrade-performance"]:
            self.run_cmd("sh", f"scripts/{script}.sh")
        self.compose("up", "-d", "--no-build", "--force-recreate", "--wait", "--timeout", "1", "app")
        db = self.compose("exec", "-T", "app", "printenv", "PMIND_DB")
        self.assertEqual(self.sql(db, "SELECT count(*) FROM projects WHERE name='after-restore'"), "1")


if __name__ == "__main__":
    unittest.main(verbosity=2)
