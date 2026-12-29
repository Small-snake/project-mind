#!/bin/sh
# Private whole-instance backup. Never commit or publish the dump.
set -eu
umask 077
set -C
out=${1:?Usage: sh scripts/backup.sh private.dump}
db=$(sh "$(dirname "$0")/target-db.sh" backup)
docker compose exec -T db pg_dump -U postgres -d "$db" -Fc --exclude-table-data=public.credentials > "$out"
echo "Saved $out without live sessions and API tokens"
