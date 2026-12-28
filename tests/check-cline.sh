#!/bin/sh
# Verify the bridge in a clean workspace without a live Cline account or a model.
set -eu
cd "$(dirname "$0")/.."
bridge=$PWD/scripts/cline.sh
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cd "$tmp"
export PATH="$tmp:$PATH" PMIND_SERVER=https://kb.example.org PMIND_PROJECT=example
export PMIND_TOKEN=disposable
cat > pmind <<'MOCK'
#!/bin/sh
set -eu
test "$PMIND_SERVER" = https://kb.example.org
test "$PMIND_TOKEN" = disposable
case "$1" in
  init) test "$5" = example; touch .projectmind/config.toml ;;
  search) test "$2" = --mode ;;
  mcp) echo "$*" ;;
  *) exit 1 ;;
esac
MOCK
cat > cline <<'MOCK'
#!/bin/sh
set -eu
test "$CLINE_SESSION_BACKEND_MODE" = local
test -z "${PMIND_TOKEN:-}"
test "$PWD" = "$PMIND_TEST_DIR"
echo "$PMIND_SESSION" > session-path
python3 - <<'PY'
import json, os, subprocess
with open(os.environ["CLINE_MCP_SETTINGS_PATH"]) as f:
    config = json.load(f)
assert 'disposable' not in str(config)
server = config["mcpServers"]["projectmind"]["transport"]
assert server["type"] == "stdio"
subprocess.run([server["command"], *server["args"]], check=True)
PY
MOCK
chmod +x pmind cline
export PMIND_TEST_DIR=$PWD
test "$(sh "$bridge")" = mcp
test ! -e "$(cat session-path)"
export PMIND_TOKEN=disposable
test "$(sh "$bridge" --allow-add)" = 'mcp --allow-add'
test ! -e "$(cat session-path)"
echo 'PASS Cline session isolation and optional append'
