#!/bin/sh
# Refuse existing databases. The destination must already have the pmind_app role.
set -eu
file=${1:?Usage: sh scripts/restore.sh private.dump new_database}
db=${2:?Specify a NEW database name}
test -r "$file"
case "$db" in ''|[0-9]*|*[!a-z0-9_]*) echo "Expected a lowercase database identifier" >&2; exit 1;; esac
docker compose exec -T db createdb -U postgres "$db"
docker compose exec -T db pg_restore -U postgres --exit-on-error --single-transaction -d "$db" < "$file"
echo "Restored to $db. Verify before changing the app database."
