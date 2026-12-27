"""Deterministic provider for integration tests. Never run on the production network."""
import json
from http.server import BaseHTTPRequestHandler, HTTPServer


class Provider(BaseHTTPRequestHandler):
    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        inputs = body["input"]
        if inputs == ["simulate failure"]:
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
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.end_headers()
        self.wfile.write(response)


HTTPServer(("0.0.0.0", 11434), Provider).serve_forever()
