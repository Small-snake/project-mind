"""Run against a disposable stack with an enabled embedding endpoint."""
import json
import os
import secrets
import time
from urllib.error import HTTPError
from urllib.parse import urlencode
from urllib.request import Request, urlopen

base = os.environ["PMIND_URL"] + "/api"
token = ""


def request(path, data=None):
    payload = json.dumps(data).encode() if data is not None else None
    headers = {"Content-Type": "application/json", "Authorization": "Bearer " + token}
    with urlopen(Request(base + path, payload, headers), timeout=30) as res:
        return json.load(res)


def search(query, mode="hybrid"):
    return request(project + "/search?" + urlencode(dict(q=query, mode=mode)))


def wait_indexed():
    for _ in range(120):
        status = search("")["semantic_status"]
        if status == "ready":
            return
        if os.environ.get("PMIND_FIXTURE") and status == "unavailable":
            raise AssertionError("fixture rejected indexing request")
        time.sleep(1)
    raise AssertionError("index not ready: " + status)


if __name__ == "__main__":
    assert not request("/status")["initialized"]
    token = request("/setup", dict(secret=os.environ["PMIND_SETUP_SECRET"],
                                   username="test", password=secrets.token_hex(20)))["token"]
    project = "/projects/" + request("/projects", {"name": "商城"})["id"]
    other = "/projects/" + request("/projects", {"name": "酒店"})["id"]
    raw = "  PM 确认用户注销账号后，历史订单仍然保留。\n"
    query = "删除账户后还能查到购买记录吗"
    foreign = request(other + "/records", {"text": query + " 绝密"})
    record = request(project + "/records", {"text": raw, "source": "需求评审会"})
    assert record["text"] == raw and record["source"] == "需求评审会"
    assert request(project + "/records/" + record["id"]) == record
    request(project + "/records", {"text": "头像仅允许上传 PNG 图片"})
    request(project + "/versions", dict(title="数据保留", body="订单继续保留",
                                        record_ids=[record["id"]], publish=True))
    wait_indexed()
    assert not search(query, "keyword")["records"]
    for mode in ("semantic", "hybrid"):
        data = search(query, mode)
        assert data["search_mode"] == mode and data["semantic_status"] == "ready"
        assert data["records"][0] == record
        assert all(r["id"] != foreign["id"] for r in data["records"])
        assert data["versions"][0]["evidence"] == [record]
        print(mode, "matched source verbatim:", repr(data["records"][0]["text"]))
    assert search("历史订单")["records"][0] == record
    assert search("", "semantic")["search_mode"] == "keyword"
    print("PASS semantic, hybrid, exact, linked evidence and project isolation")
    owner = token
    token = request(project + "/tokens", {"name": "lookup", "write": False})["token"]
    assert search(query, "semantic")["records"][0] == record
    for path in [other + "/search?q=test&mode=hybrid", other + "/records/" + foreign["id"],
                 project + "/records/" + foreign["id"]]:
        try:
            request(path)
        except HTTPError as error:
            with error:
                assert error.code in (403, 404)
        else:
            raise AssertionError("project token read foreign data")
    token = owner
    print("PASS project token cannot search or dereference another project's sources")
    if os.environ.get("PMIND_FIXTURE"):
        fallback = search("simulate failure")
        assert fallback["semantic_status"] == "unavailable"
        assert fallback["search_mode"] == "keyword"
        assert search("simulate failure", "keyword")["semantic_status"] == "ready"
        invalid = search("simulate invalid", "semantic")
        assert invalid["search_mode"] == "keyword" and invalid["semantic_status"] == "unavailable"
        assert search(query)["records"][0] == record
        print("PASS provider outage, invalid response, recovery and keyword bypass")
        if os.environ.get("PMIND_FIXTURE_PATH") == "/api/embed":
            import subprocess

            def ask_denied(path, text, code):
                try:
                    request(path + "/ask", {"question": text})
                except HTTPError as err:
                    with err:
                        assert err.code == code, err.code
                else:
                    raise AssertionError("unexpected answer")

            assert not search("")["chat_enabled"]
            ask_denied(project, query, 403)
            settings = "/settings/chat"
            pid = project.split("/")[-1]
            payload = dict(base_url=os.environ["PMIND_CHAT_BASE_URL"],
                           model=os.environ["PMIND_CHAT_MODEL"], projects=[pid])
            assert not request(settings)["has_key"]
            models = settings + "/models"
            endpoint = payload["base_url"]
            expected = {"models": ["fixture-chat", "z-chat"]}

            def reject_list(data, status):
                try:
                    request(models, data)
                except HTTPError as err:
                    with err:
                        assert err.code == status, err.code
                        assert b"private" not in err.read()
                else:
                    raise AssertionError("unexpected model discovery success")

            assert request(models, dict(base_url=endpoint + "/", key=os.environ["PMIND_CHAT_KEY"])) == expected
            assert not request(settings)["has_key"] and not search("")["chat_enabled"]
            reject_list(dict(base_url=endpoint, key="wrong"), 502)
            reject_list(dict(base_url=endpoint + "?key=secret"), 400)
            reject_list(dict(base_url="http://ollama:11434/redirect"), 502)
            reject_list(dict(base_url="http://ollama:11434/empty"), 502)
            request(settings, dict(payload, key=os.environ["PMIND_CHAT_KEY"]))
            assert request(models, dict(base_url=endpoint)) == expected
            reject_list(dict(base_url="http://ollama:11434/local"), 400)
            assert request(models, dict(base_url="http://ollama:11434/local", key="")) == {"models": ["local-chat"]}
            print("PASS model discovery, saved key scope, no side effects and upstream errors")
            assert request(settings) == dict(payload, has_key=True, managed=False)
            for invalid in [dict(base_url="https://other.test/v1"),
                            dict(base_url="http://other.test/v1", key=""),
                            dict(projects=["11111111-1111-4111-8111-111111111111"])]:
                try:
                    request(settings, {**payload, **invalid})
                except HTTPError as error:
                    with error:
                        assert error.code == 400
                else:
                    raise AssertionError("invalid provider settings accepted")
            assert search("")["chat_enabled"]
            ask_denied(other, query, 403)
            request(settings, dict(payload, projects=[]))
            ask_denied(project, query, 403)
            request(settings, payload)
            subprocess.run(["docker", "compose", "up", "-d", "--force-recreate", "--no-deps", "--no-build", "--timeout", "1", "app"], check=True)
            def refresh_address():
                global base
                base = "http://" + subprocess.check_output(
                    ["docker", "compose", "port", "app", "8080"], text=True).strip() + "/api"
                subprocess.run(["curl", "-fsS", "--retry-all-errors", "--retry", "10", "--retry-delay", "1",
                                base + "/status"], check=True)
            refresh_address()
            assert request(settings) == dict(payload, has_key=True, managed=False)
            assert request(project + "/ask", {"question": query})["evidence"] == [record]
            print("PASS admin model settings, redaction, project opt-in, key protection and persistence")
            os.environ["PMIND_CHAT_PROJECTS"] = pid
            subprocess.run(["docker", "compose", "up", "-d", "--no-build", "--timeout", "1", "app"], check=True)
            refresh_address()
            assert request(settings) == dict(payload, has_key=True, managed=True)
            reject_list(dict(base_url=endpoint), 403)
            try:
                request(settings, payload)
            except HTTPError as error:
                with error:
                    assert error.code == 403
            else:
                raise AssertionError("environment configuration was overridden")
            assert search("")["chat_enabled"]
            ask_denied(other, query, 403)
            ask_denied(project, "购买记录错误编号", 502)
            ask_denied(project, "购买记录不可用", 502)
            ask_denied(project, "购买记录拒答", 422)
            lookup = request(project + "/tokens", {"name":"qa", "write":False})["token"]
            token = lookup
            ask_denied(other, query, 403)
            result = request(project + "/ask", {"question": query})
            assert result == {"answer":"注销后保留订单。", "evidence":[record]}
            print("PASS opt-in chat, exact quote, restricted project, invalid citations and outage")
