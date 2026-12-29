#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
sh tests/check-local.sh

check_provider() (
  export PMIND_FIXTURE_PATH=$1
  echo "Checking $PMIND_FIXTURE_PATH"
  export COMPOSE_PROJECT_NAME="pmindsearch-$(openssl rand -hex 6)"
  export POSTGRES_PASSWORD=$(openssl rand -hex 32)
  export APP_PASSWORD=$(openssl rand -hex 32)
  export PMIND_SETUP_SECRET=$(openssl rand -hex 32)
  export PMIND_PORT=0 PMIND_DB=pmind
  export PMIND_IMAGE=${PMIND_TEST_IMAGE:-projectmind:dev}
  export COMPOSE_FILE=compose.yaml:tests/provider.yaml
  export PMIND_FIXTURE=1 PMIND_CHAT_PROJECTS="" PMIND_CHAT_MODEL=fixture-chat
  export PMIND_CHAT_BASE_URL=http://ollama:11434/v1 PMIND_CHAT_KEY=test-chat-only
  trap 'docker compose down -v --timeout 1' EXIT
  docker compose up -d --no-build
  export PMIND_URL="http://$(docker compose port app 8080)"
  curl -sfS --retry 15 --retry-all-errors --retry-delay 1 "$PMIND_URL/api/status"
  python3 tests/semantic.py
  sh scripts/upgrade-search.sh
  docker compose exec -T db psql -U postgres -d pmind -v ON_ERROR_STOP=1 <<'SQL'
BEGIN;
SET LOCAL ROLE pmind_app;
DO $$
DECLARE n int;
BEGIN
  ASSERT NOT EXISTS (SELECT FROM search_items);
  PERFORM set_config('pmind.project',(SELECT id::text FROM projects WHERE name='商城'),true);
  SELECT count(*) INTO n FROM search_items WHERE cardinality(chunks)>0;
  ASSERT n=3;
  PERFORM set_config('pmind.project',(SELECT id::text FROM projects WHERE name='酒店'),true);
  ASSERT NOT EXISTS (SELECT FROM search_items WHERE project_id<>(SELECT id FROM projects WHERE name='酒店'));
END $$;
ROLLBACK;
SQL
)

check_provider /v1/embeddings
check_provider /api/embed

python3 tests/regressions.py
