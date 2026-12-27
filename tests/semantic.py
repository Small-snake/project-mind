"""Run against a disposable stack with an enabled embedding endpoint."""
import json
import os
import secrets
import time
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
    request(other + "/records", {"text": query})
    record = request(project + "/records", {"text": raw})
    request(project + "/records", {"text": "头像仅允许上传 PNG 图片"})
    request(project + "/versions", dict(title="数据保留", body="订单继续保留",
                                        record_ids=[record["id"]], publish=True))
    wait_indexed()
    assert not search(query, "keyword")["records"]
    for mode in ("semantic", "hybrid"):
        data = search(query, mode)
        assert data["search_mode"] == mode and data["semantic_status"] == "ready"
        assert data["records"][0] == record
        assert all(r["text"] != query for r in data["records"])
        assert data["versions"][0]["evidence"] == [record]
        print(mode, "matched source verbatim:", repr(data["records"][0]["text"]))
    assert search("历史订单")["records"][0] == record
    assert search("", "semantic")["search_mode"] == "keyword"
    print("PASS semantic, hybrid, exact, linked evidence and project isolation")
    if os.environ.get("PMIND_FIXTURE"):
        fallback = search("simulate failure")
        assert fallback["semantic_status"] == "unavailable"
        assert fallback["search_mode"] == "keyword"
        assert search("simulate failure", "keyword")["semantic_status"] == "ready"
        print("PASS unavailable provider and explicit keyword bypass")
