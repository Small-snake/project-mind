#!/bin/sh
# A concurrent build can leave an invalid index behind after interruption.
set -eu
cd "$(dirname "$0")/.."
db=$(sh scripts/target-db.sh upgrade)
run_sql() {
    docker compose exec -T db psql -X -v ON_ERROR_STOP=1 -U postgres -d "$db" "$@"
}
run_sql < migrations/005-search.sql
ready=$(run_sql -Atc "SELECT indisvalid FROM pg_index WHERE indexrelid='public.search_model_queue'::regclass AND indrelid='public.search_items'::regclass")
if [ "$ready" != t ]; then
    echo "Check the search_model_queue index on search_items before retrying." >&2
    exit 1
fi
