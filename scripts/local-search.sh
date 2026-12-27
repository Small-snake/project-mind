#!/bin/sh
# Explicitly opt in to local indexing for all projects. No host model port.
set -eu
cd "$(dirname "$0")/.."
sh scripts/configure.sh
export COMPOSE_FILE=compose.yaml:compose.local.yaml
docker compose up -d --wait db ollama
sh scripts/upgrade-search.sh
if ! docker compose exec -T ollama ollama show qwen3-embedding:0.6b >/dev/null 2>&1; then
  docker compose exec -T ollama ollama pull qwen3-embedding:0.6b
fi
docker compose up -d --build app
