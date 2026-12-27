#!/bin/sh
# Private whole-instance backup. Never commit or publish the dump.
set -eu
umask 077
set -C
out=${1:?Usage: sh scripts/backup.sh private.dump}
db=${PMIND_DB:-}
if [ -z "$db" ] && [ -f .env ]; then
  db=$(sed -n 's/^PMIND_DB=//p' .env | tail -1)
fi
db=${db:-pmind}
case "$db" in [0-9]*|*[!a-z0-9_]*) echo "Invalid PMIND_DB" >&2; exit 1;; esac
docker compose exec -T db pg_dump -U postgres -d "$db" -Fc --exclude-table-data=public.credentials > "$out"
echo "Saved $out without live sessions and API tokens"
