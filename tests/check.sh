#!/bin/sh
# Each test gets a fresh database and a port selected by Docker.
set -eu
cd "$(dirname "$0")/.."
export COMPOSE_PROJECT_NAME="pmindcheck-$(openssl rand -hex 6)"
export POSTGRES_PASSWORD="" APP_PASSWORD="" PMIND_SETUP_SECRET=""
export COMPOSE_FILE=compose.yaml PMIND_EMBED_URL="" PMIND_EMBED_PROJECTS="" PMIND_EMBED_KEY=""
export PMIND_CHAT_PROJECTS="" PMIND_CHAT_BASE_URL="" PMIND_CHAT_KEY="" PMIND_CHAT_MODEL=""
export PMIND_PORT=0
export PMIND_DB=pmind
export PMIND_IMAGE=${PMIND_TEST_IMAGE:-projectmind:dev}
tmp=$(mktemp -d)
clean() {
  docker compose down --volumes
  rm -f "$tmp/backup.dump"
  rmdir "$tmp"
}
trap clean EXIT
docker compose up -d --no-build
code=$(docker compose exec -T app setup-code)
test "${#code}" -eq 64
docker compose up -d --force-recreate --no-build --timeout 1
test "$code" = "$(docker compose exec -T app setup-code)"
export PMIND_SETUP_SECRET="$code"
echo "PASS automatic credentials and persistent setup code"
export PMIND_URL="http://$(docker compose port app 8080)"
curl -sfS --retry 15 --retry-all-errors --retry-delay 1 "$PMIND_URL/api/status"
docker compose exec -T db psql -U postgres -d pmind < tests/rls.sql
PMIND_TEST_AGENT=1 python3 tests/smoke.py
sh scripts/backup.sh "$tmp/backup.dump"
sh scripts/restore.sh "$tmp/backup.dump" verify_restore
docker compose exec -T db psql -U postgres -d verify_restore -v ON_ERROR_STOP=1 <<'SQL'
DO $$
BEGIN
 ASSERT (SELECT COUNT(*) FROM records) >= 3;
 ASSERT (SELECT COUNT(*) FROM credentials) = 0;
 ASSERT NOT EXISTS (SELECT FROM evidence e LEFT JOIN records r ON (r.project_id,r.id)=(e.project_id,e.record_id) WHERE r.id IS NULL);
 ASSERT EXISTS (SELECT FROM versions WHERE title='退款期限' AND body='15天' AND state='active');
END $$;
SQL
echo "ProjectMind smoke and restore passed"
