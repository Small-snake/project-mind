#!/bin/sh
set -eu
if [ -s /run/pmind/app ] || [ -z "${APP_PASSWORD:-}" ]; then
    APP_PASSWORD=$(cat /run/pmind/app)
fi
if [ -z "${PMIND_SETUP_SECRET:-}" ]; then
    PMIND_SETUP_SECRET=$(cat /run/pmind/setup)
    export PMIND_SETUP_SECRET
fi
export DATABASE_URL="postgres://pmind_app:${APP_PASSWORD}@db:5432/${PMIND_DB:-pmind}"
unset APP_PASSWORD
exec pmind-server
