"""Exercise the actual release CLI and MCP server against a disposable app."""
import json
import os
import subprocess


def check_agent(project, token, original):
    app = subprocess.check_output(["docker", "compose", "ps", "-q", "app"], text=True).strip()
    env = dict(os.environ, PMIND_TOKEN=token, PMIND_SERVER="http://127.0.0.1:8080")
    command = [
        "docker", "run", "--rm", "-i", "--network", "container:" + app,
        "--tmpfs", "/tmp:mode=1777", "-w", "/tmp", "-e", "PMIND_TOKEN",
        "-e", "PMIND_SERVER", env["PMIND_IMAGE"], "sh", "-ec",
        'pmind init --server "$PMIND_SERVER" --project "$1"; pmind search 退款 --json; exec pmind mcp',
        "test", project,
    ]
    with subprocess.Popen(command, env=env, text=True, stdin=subprocess.PIPE, stdout=subprocess.PIPE) as proc:
        cli = json.loads(proc.stdout.readline())

        def rpc(method, params, request_id=None):
            msg = {"jsonrpc": "2.0", "method": method, "params": params}
            if request_id is not None:
                msg["id"] = request_id
            print(json.dumps(msg), file=proc.stdin, flush=True)
            if request_id is not None:
                return json.loads(proc.stdout.readline())["result"]

        rpc("initialize", {"protocolVersion": "2025-06-18", "capabilities": {},
                           "clientInfo": {"name": "smoke", "version": "1"}}, 1)
        rpc("notifications/initialized", {})
        tools = rpc("tools/list", {}, 2)["tools"]
        assert {t["name"] for t in tools} == {"search", "source", "history"}
        result = rpc("tools/call", {"name": "search", "arguments": {"q": "退款"}}, 3)
        assert result["structuredContent"]["records"][0]["text"] == original
        assert original in result["content"][0]["text"]
        proc.stdin.close()
        assert proc.wait(timeout=10) == 0
    for data in [cli, result["structuredContent"]]:
        assert data["records"][0]["text"] == original
        assert data["records"][0].get("category") == "售后"
        pending = next(v for v in data["versions"] if v["state"] == "pending")
        assert pending.get("conflict") is True
        assert data.get("chat_enabled") is False
    print("Release CLI and MCP verified")
