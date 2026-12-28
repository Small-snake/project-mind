#!/bin/sh
# Only the application password and first-run code cross into the app container.
set -eu
umask 077
dir=/run/pmind
provision() {
    if [ ! -s "$1" ]; then
        openssl rand -hex 32 > "$1.tmp"
        chown 65532:65532 "$1.tmp"
        chmod 400 "$1.tmp"
        mv "$1.tmp" "$1"
    fi
}
if [ -s "$dir/app" ] || [ -z "${APP_PASSWORD:-}" ]; then
    if [ -s "$PGDATA/PG_VERSION" ] && [ ! -s "$dir/app" ]; then
        echo "Existing database: restore .env or the bootstrap volume before starting." >&2
        exit 1
    fi
    provision "$dir/app"
    APP_PASSWORD=$(cat "$dir/app")
    export APP_PASSWORD
fi
provision "$dir/setup"
# Administrative access is through the local Postgres socket.
if [ -z "${POSTGRES_PASSWORD:-}" ] && [ ! -s "$PGDATA/PG_VERSION" ]; then
    POSTGRES_PASSWORD=$(openssl rand -hex 32)
    export POSTGRES_PASSWORD
fi
umask 022
exec docker-entrypoint.sh postgres
