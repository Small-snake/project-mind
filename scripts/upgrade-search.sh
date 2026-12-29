#!/bin/sh
# Run against a live Postgres 17 instance before upgrading a v0.1 deployment.
set -eu
cd "$(dirname "$0")/.."
db=$(sh scripts/target-db.sh upgrade)
docker compose exec -T db psql -X -v ON_ERROR_STOP=1 -U postgres -d "$db" < migrations/003-semantic.sql
