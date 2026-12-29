#!/bin/sh
# Stub Docker to exercise the onboarding script without downloading a model.
set -eu
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir "$tmp/scripts" "$tmp/migrations"
cp scripts/target-db.sh scripts/configure.sh scripts/upgrade-search.sh scripts/upgrade-team.sh scripts/upgrade-performance.sh scripts/local-search.sh "$tmp/scripts/"
touch "$tmp/migrations/003-semantic.sql" "$tmp/migrations/004-team.sql" "$tmp/migrations/005-search.sql"
cd "$tmp"
printf '%s\n' '#!/bin/sh' 'test "$COMPOSE_FILE" = compose.yaml:compose.local.yaml' 'case "$*" in *pg_database*) echo pmind;; *indisvalid*) echo t;; esac' > docker
chmod +x docker
export PATH="$tmp:$PATH"
sh scripts/local-search.sh
grep -qx 'COMPOSE_FILE=compose.yaml:compose.local.yaml' .env
cp .env expected
sh scripts/local-search.sh
cmp expected .env
printf 'COMPOSE_FILE=compose.yaml:custom.yaml\n' > .env
cp .env expected
sh scripts/local-search.sh
cmp expected .env
echo "PASS local search persists across restarts and preserves custom Compose files"
