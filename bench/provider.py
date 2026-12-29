"""Deterministic embedding fixture. No downloads or external requests."""

import json
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

TOPICS = ["退款申请", "激活流程", "换货说明", "发货时效"]
DIM = 384


def vector(bucket):
    # Repeated orthogonal +/-1 patterns make exact rank ties reproducible.
    return [1 - 2 * (((bucket + 1) & i).bit_count() % 2) for i in range(DIM)]


class Server(ThreadingHTTPServer):
    request_queue_size = 128


class Provider(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def do_POST(self):
        inputs = json.loads(self.rfile.read(int(self.headers["Content-Length"])))["input"]
        data = [
            vector(next((i for i, topic in enumerate(TOPICS) if topic.startswith(q)), 4))
            for q in inputs
        ]
        body = json.dumps({"embeddings": data}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_):
        pass


if __name__ == "__main__":
    Server(("0.0.0.0", 11434), Provider).serve_forever()
