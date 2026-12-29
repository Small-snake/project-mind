#!/bin/sh
# Explicitly opt in to local indexing for all projects. No host model port.
set -eu
cd "$(dirname "$0")/.."
umask 077
touch .env
export COMPOSE_FILE=compose.yaml:compose.local.yaml
docker compose up -d --wait db ollama
sh scripts/upgrade-search.sh
sh scripts/upgrade-team.sh
sh scripts/upgrade-performance.sh
if ! docker compose exec -T ollama ollama show qwen3-embedding:0.6b >/dev/null 2>&1; then
  docker compose exec -T ollama ollama pull qwen3-embedding:0.6b
fi
docker compose up -d --build app
# Keep ordinary Compose restarts on the same stack. Never replace a custom list.
if ! grep -Eq '^[[:space:]]*(export[[:space:]]+)?COMPOSE_FILE[[:space:]]*(=|:|$)' .env; then
  printf '\nCOMPOSE_FILE=%s\n' "$COMPOSE_FILE" >> .env
  echo "Saved local search in .env for future docker compose commands."
elif ! grep -Fqx "COMPOSE_FILE=$COMPOSE_FILE" .env; then
  echo "Kept your custom COMPOSE_FILE. Use docker compose -f compose.yaml -f compose.local.yaml for local search." >&2
fi
