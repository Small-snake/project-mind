#!/bin/sh
# Run from the business repository. Keep tokens out of the checkout and Cline's global settings.
set -eu
umask 077

pmind_command() {
  if command -v pmind >/dev/null 2>&1; then
    pmind "$@"
    return
  fi
  # Mount only the binding, never the business source tree.
  docker run --rm -i --network host -u "$(id -u):$(id -g)" \
    -v "$PWD/.projectmind:/repo/.projectmind" -w /repo \
    -e PMIND_SERVER -e PMIND_TOKEN projectmind:dev pmind "$@"
}

if [ "${1:-}" = --stdio ]; then
  PMIND_TOKEN=$(cat "$PMIND_SESSION/token")
  export PMIND_TOKEN
  if [ -f "$PMIND_SESSION/add" ]; then
    pmind_command mcp --allow-add
  else
    pmind_command mcp
  fi
  exit
fi

command -v cline >/dev/null 2>&1 || { echo '请先安装 Cline CLI。' >&2; exit 1; }
if ! command -v pmind >/dev/null 2>&1 && ! docker image inspect projectmind:dev >/dev/null 2>&1; then
  echo '请安装 pmind，或先在本机构建 ProjectMind 的 Docker 镜像。' >&2
  exit 1
fi
[ ! -L .projectmind ] || { echo '拒绝使用符号链接绑定。' >&2; exit 1; }
if [ -z "${PMIND_SERVER:-}" ]; then
  printf '知识库地址（例如 https://kb.company.com）: ' >&2
  IFS= read -r PMIND_SERVER
fi
export PMIND_SERVER
if [ ! -f .projectmind/config.toml ]; then
  if [ -z "${PMIND_PROJECT:-}" ]; then
    printf '项目 ID（从项目页复制）: ' >&2
    IFS= read -r PMIND_PROJECT
  fi
  mkdir -p .projectmind
  pmind_command init --server "$PMIND_SERVER" --project "$PMIND_PROJECT"
fi
PMIND_SESSION=$(mktemp -d)
export PMIND_SESSION
trap 'rm -rf "$PMIND_SESSION"' EXIT
if [ -z "${PMIND_TOKEN:-}" ]; then
  printf '当前项目的访问令牌（输入时不显示）: ' >&2
  saved=$(stty -g)
  trap 'stty "$saved"; exit 1' HUP INT TERM
  stty -echo
  IFS= read -r PMIND_TOKEN || PMIND_TOKEN=''
  stty "$saved"
  trap - HUP INT TERM
  printf '\n' >&2
fi
export PMIND_TOKEN
pmind_command search --mode keyword --json >/dev/null
printf '%s' "$PMIND_TOKEN" > "$PMIND_SESSION/token"
unset PMIND_TOKEN
if [ "${1:-}" = --allow-add ]; then
  touch "$PMIND_SESSION/add"
  shift
fi
PMIND_BRIDGE="$(cd "$(dirname "$0")" && pwd)/$(basename "$0")"
export PMIND_BRIDGE
# A previously running Cline hub may keep a different workspace's MCP settings.
export CLINE_SESSION_BACKEND_MODE=local
export CLINE_MCP_SETTINGS_PATH="$PMIND_SESSION/mcp.json"
cat > "$CLINE_MCP_SETTINGS_PATH" <<'JSON'
{"mcpServers":{"projectmind":{"transport":{"type":"stdio","command":"sh","args":["-c","exec sh \"$PMIND_BRIDGE\" --stdio"]}}}}
JSON
echo '已验证项目权限。本次会话只加载 ProjectMind MCP，原有 Cline 设置保持不变。' >&2
echo '可以这样问：请用 ProjectMind 查退款期限，逐字引用原话并附链接。' >&2
cline "$@"
