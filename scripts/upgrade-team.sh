#!/bin/sh
# Run against a live Postgres 17 instance to enable team management and categories.
set -eu
cd "$(dirname "$0")/.."
db=$(sh scripts/target-db.sh upgrade)
docker compose exec -T db psql -X -v ON_ERROR_STOP=1 -U postgres -d "$db" < migrations/004-team.sql
