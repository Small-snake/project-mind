"""Run against an EMPTY disposable ProjectMind instance with python3 tests/smoke.py.

Set PMIND_URL to the server origin and PMIND_SETUP_SECRET to its setup secret.
This test initializes the instance and leaves the example projects in place.
"""

import json
import os
import secrets
import unittest
from urllib.error import HTTPError, URLError
from urllib.parse import urlencode
from urllib.request import Request, urlopen


class ProjectMindSmoke(unittest.TestCase):
    def api(self, path, token=None, data=None, *, denied=False, method=None):
        url = os.environ["PMIND_URL"].rstrip("/") + "/api" + path
        headers = {"Content-Type": "application/json"}
        if token:
            headers["Authorization"] = "Bearer " + token
        body = None if data is None else json.dumps(data, ensure_ascii=False).encode()
        request = Request(url, data=body, headers=headers, method=method)
        label = f"{request.get_method()} {path}"
        try:
            with urlopen(request, timeout=15) as response:
                self.assertFalse(denied, f"{label} unexpectedly succeeded")
                return json.load(response)
        except HTTPError as error:
            with error:
                if not denied or not 400 <= error.code < 500:
                    self.fail(f"{label} returned HTTP {error.code}: {error.read()[:300]!r}")
                self.assertTrue(json.load(error).get("error"), label)
        except URLError as error:
            raise self.failureException(f"{label} could not reach {url}: {error.reason}") from None

    def test_project_lifecycle(self):
        api = self.api
        self.assertIs(api("/status")["initialized"], False, "Use a fresh instance")
        owner = {"username": "owner", "password": secrets.token_hex(4)}
        setup = dict(owner, secret=os.environ["PMIND_SETUP_SECRET"])
        api("/setup", data=dict(setup, secret=secrets.token_urlsafe(24)), denied=True)
        api("/setup", data=dict(setup, password="一二三四五六七"), denied=True)
        admin = api("/setup", data=setup)["token"]
        self.assertTrue(api("/login", data=owner)["token"])
        api("/users", admin, {"username": "short", "password": "1234567"}, denied=True)
        eight = {"username": "eight", "password": "一二三四五六七八"}
        api("/users", admin, eight)
        self.assertTrue(api("/login", data=eight)["token"])
        self.assertIs(api("/status")["initialized"], True)
        api("/setup", data=dict(setup, username="another"), denied=True)
        self.assertTrue(api("/me", admin)["admin"])

        def project(name):
            result = api("/projects", admin, {"name": name})
            self.assertEqual(result["role"], "maintainer")
            return "/projects/" + result["id"]

        shop = project("商城")
        hotel = project("酒店")
        self.assertNotEqual(shop, hotel)

        def member(name, role):
            login = {"username": name, "password": secrets.token_urlsafe(20)}
            api("/users", admin, login)
            api(shop + "/members", admin, {"username": name, "role": role})
            return api("/login", data=login)["token"]

        writer = member("writer", "contributor")
        reader = member("viewer", "reader")
        self.assertEqual([p["name"] for p in api("/me", reader)["projects"]], ["商城"])
        api(hotel + "/search", reader, denied=True)
        api(shop + "/records", reader, {"text": "forbidden"}, denied=True)
        api(shop + "/members", reader, {"username": "viewer", "role": "maintainer"}, denied=True)

        # The issuer can access both projects, but the token can access only one.
        key = api(shop + "/tokens", admin, {"name": "lookup", "write": False})
        lookup = key["token"]
        for unauthorized in [writer, reader, lookup]:
            api("/settings/chat", unauthorized, denied=True)
            api("/settings/chat/models", unauthorized, {"base_url": "http://ollama:11434/v1"}, denied=True)
            api("/settings/chat", unauthorized, {"base_url": "", "model": "", "projects": []}, denied=True)
        api(hotel + "/search", lookup, denied=True)
        api(shop + "/records", lookup, {"text": "forbidden"}, denied=True)
        append = api(shop + "/tokens", writer, {"name": "capture", "write": True})["token"]

        original = '  退款只支持“全额”，7天内可以申请。\r\n\t原话 "100%" 🧾  \n'
        first = api(shop + "/records", append, {"text": original, "source": "会议", "category": "售后"})
        self.assertEqual(first["text"], original)
        self.assertEqual(first["author"], "writer")
        self.assertEqual(first["source"], "会议")
        self.assertTrue(first["created_at"])
        self.assertEqual(api(shop + "/records/" + first["id"], reader), first)
        foreign = api(hotel + "/records", admin, {"text": "退款期限30天"})
        api(shop + "/records/" + foreign["id"], admin, denied=True)

        def rule(title, body, record, publish=True):
            return dict(title=title, body=body, record_ids=[record["id"]], publish=publish)

        title = "退款期限"
        history = "/versions?" + urlencode({"title": title})
        search = "/search?" + urlencode({"q": "退款"})
        invalid = rule("跨项目证据", "30天", foreign)
        api(shop + "/versions", admin, invalid, denied=True)
        other = api(hotel + "/versions", admin, rule(title, "30天", foreign))
        old = api(shop + "/versions", admin, rule(title, "7天", first))
        scope = api(shop + "/versions", admin, rule("退款范围", "仅全额", first))
        self.assertEqual(old["state"], "active")
        self.assertEqual(old["evidence"], [first])
        self.assertEqual(api(hotel + search, admin)["records"], [foreign])
        self.assertEqual(api(shop + search, lookup)["records"], [first])

        second = api(shop + "/records", writer, {"text": "期限改成15天，其他不变"})
        literal = api(shop + "/search?" + urlencode({"q": "%"}), reader)
        self.assertEqual(literal["records"], [first])
        proposal = rule(title, "15天", second, publish=False)
        api(shop + "/versions", reader, proposal, denied=True)
        api(shop + "/versions", append, proposal, denied=True)
        api(shop + "/versions", writer, rule("新规则", "15天", second), denied=True)
        pending = api(shop + "/versions", writer, proposal)
        self.assertEqual(pending["state"], "pending")
        self.assertTrue(pending["conflict"])
        self.assertEqual(pending["evidence"], [second])
        self.assertCountEqual(api(shop + search, reader)["versions"], [old, scope, pending])

        if os.environ.get("PMIND_TEST_AGENT") == "1":
            from agent import check_agent
            check_agent(shop.split("/")[-1], lookup, original)

        queue = api(shop + "/search?state=pending", admin)
        self.assertEqual(queue["versions"], [pending])
        self.assertFalse(queue["more"])
        self.assertEqual(api(shop + "/search?offset=2", admin)["records"], [])

        decide = shop + "/versions/" + pending["id"] + "/decision"
        api(decide, writer, {"action": "approve", "expected_active_id": old["id"]}, denied=True)
        api(decide, admin, {"action": "approve", "expected_active_id": old["id"]})
        active = dict(pending, state="active", conflict=False)
        previous = dict(old, state="superseded")
        self.assertCountEqual(api(shop + search, lookup)["versions"], [scope, active])
        self.assertEqual(scope["evidence"], [first])
        self.assertCountEqual(api(shop + history, reader), [previous, active])
        self.assertEqual(api(hotel + history, admin), [other])
        self.assertEqual(api(shop + "/records/" + first["id"], lookup)["text"], original)

        api(shop + "/members", admin, {"username": "writer", "role": "none"})
        api(shop + search, writer, denied=True)
        api(shop + search, append, denied=True)
        api(shop + "/records", append, {"text": "revoked"}, denied=True)
        api(shop + "/tokens/" + key["id"], admin, method="DELETE")
        api(shop + search, lookup, denied=True)
        api("/logout", reader, {})
        api("/me", reader, denied=True)
        api("/logout", admin, {})
        api("/me", admin, denied=True)
        fresh = api("/login", data=owner)["token"]
        self.assertEqual(api("/me", fresh)["username"], "owner")
        api("/logout", fresh, {})


if __name__ == "__main__":
    unittest.main()
