"""Deterministic provider for integration tests. Never run on the production network."""
import json
import ssl
import time
from pathlib import Path
from http.server import BaseHTTPRequestHandler, HTTPServer


class Provider(BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path.startswith("/api/projects/00000000-0000-0000-0000-000000000001/search"):
            return self.reply(b'{"records":[],"versions":[]}')
        if self.path == "/v1/models":
            if self.headers.get("Authorization") != "Bearer test-chat-only":
                return self.send_error(401, "private upstream details")
            rows = [{"id": "z-chat"}, {"id": "fixture-chat"}, {"id": "z-chat"},
                    {"id": "test-chat-only"}, {"id": ""}, {"id": "bad\nmodel"}, {"id": 12}]
            return self.reply(json.dumps({"data": rows, "extra": "private"}).encode())
        if self.path == "/local/models" and "Authorization" not in self.headers:
            return self.reply(b'{"data":[{"id":"local-chat"}]}')
        if self.path == "/redirect/models":
            self.send_response(302)
            self.send_header("Location", "/local/models")
            return self.end_headers()
        if self.path == "/empty/models":
            return self.reply(b'{"data":[]}')
        self.send_error(404)

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        if self.path == "/v1/chat/completions":
            return self.chat(body)
        inputs = body["input"]
        if "reject-index" in inputs or (any(t.startswith("batch-only ") for t in inputs) and len(inputs) != 8):
            self.send_error(503)
            return
        if inputs in (["simulate failure"], ["独立确认"], ["保留七天"]):
            self.send_error(503)
            return
        native = self.path == "/api/embed"
        if native:
            if body.get("options") != {"num_thread": 3} or "encoding_format" in body:
                self.send_error(400)
                return
        elif self.path != "/v1/embeddings" or "options" in body:
            self.send_error(400)
            return
        data = []
        for i, text in enumerate(inputs):
            # Only the source matches the paraphrase. The displayed rule must
            # therefore have been retrieved through the evidence join.
            match = any(term in text for term in ["购买记录", "历史订单"])
            data.append(dict(index=i, embedding=[1, 0] if match else [0, 1]))
        if inputs == ["simulate invalid"]:
            data = []
        response = json.dumps(
            {"embeddings": [r["embedding"] for r in data]} if native else {"data": data[::-1]}
        ).encode()
        self.reply(response)

    def chat(self, body):
        if self.headers.get("Authorization") != "Bearer test-chat-only":
            return self.send_error(401, "secret upstream error")
        assert body["model"] == "fixture-chat" and body["stream"] is False
        assert [m["role"] for m in body["messages"]] == ["system", "user"]
        prompt = json.loads(body["messages"][1]["content"])
        assert "绝密" not in str(prompt["materials"])
        first = prompt["materials"][0]["text"]
        if prompt["question"] == "连接测试的结果是什么？":
            assert prompt["materials"] == [{"n":1,"rule":{"state":"note"},"text":"连接测试的结果为成功。"}]
        elif prompt["question"] in ("购买记录", "历史订单", "保留七天"):
            assert "PM 确认历史订单保留七天。" in first and len(first) < 18000
        elif prompt["question"] == "并发退款规则":
            Path("/tmp/asked").touch()
            for _ in range(150):
                if Path("/tmp/resume").exists():
                    break
                time.sleep(.1)
        elif prompt["question"] in ("补签期限", "购买记录期限"):
            assert len(prompt["materials"]) <= 8
        elif prompt["question"] == "独立确认":
            assert first == "独立确认的原话"
        else:
            assert first == "  PM 确认用户注销账号后，历史订单仍然保留。\n"
        answer = {"answer": "注销后保留订单。", "sources": [1]}
        if "错误编号" in prompt["question"]:
            answer["sources"] = [404]
        if "不可用" in prompt["question"]:
            self.send_error(503)
            return
        if "拒答" in prompt["question"]:
            answer["sources"] = []
        content = json.dumps(answer, ensure_ascii=False)
        self.reply(json.dumps({"choices": [{"message": {"content": content}}]}).encode())

    def reply(self, response):
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(response)))
        self.end_headers()
        self.wfile.write(response)


server = HTTPServer(("0.0.0.0", 11434), Provider)
if Path("/server.pem").exists():
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain("/server.pem", "/server.key")
    server.socket = context.wrap_socket(server.socket, server_side=True)
server.serve_forever()
