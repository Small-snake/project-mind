"""Run only on the disposable stack created here, never the developer's .env."""

import os
import secrets
import shutil
import subprocess
import tempfile
import unittest
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from urllib.error import HTTPError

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
        for script, args in [("backup", ["conflict.dump"]), ("upgrade-search", [])]:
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


if __name__ == "__main__":
    unittest.main(verbosity=2)
