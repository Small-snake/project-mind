#!/bin/sh
# Run against a live Postgres 17 instance before upgrading a v0.1 deployment.
set -eu
cd "$(dirname "$0")/.."
db=${PMIND_DB:-}
if [ -z "$db" ] && [ -f .env ]; then
    db=$(sed -n 's/^PMIND_DB=//p' .env | tail -1)
fi
db=${db:-pmind}
case "$db" in [0-9]*|*[!a-z0-9_]*) echo "Invalid database name" >&2; exit 1;; esac
docker compose exec -T db psql -X -v ON_ERROR_STOP=1 -U postgres -d "$db" < migrations/003-semantic.sql
