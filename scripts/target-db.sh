#!/bin/sh
# Print only the database name. Compose resolves quoting and overrides in .env.
set -eu
environment=$(docker compose config --environment)
configured=$(printf '%s\n' "$environment" | sed -n 's/^PMIND_DB=//p')
unset environment
running=$(docker compose ps -q app)
if [ -n "$running" ]; then
    # Older app images received DATABASE_URL directly, newer ones get PMIND_DB.
    db=$(docker compose exec -T app sh -ec '
        if [ -n "${PMIND_DB:-}" ]; then printf "%s" "$PMIND_DB"
        elif [ -n "${DATABASE_URL:-}" ]; then printf "%s" "${DATABASE_URL##*/}"
        else exit 1; fi')
    # A backup can follow the live app. Upgrades must also match the next
    # Compose start, including compose.yaml's default when an override expired.
    if [ "$1" = upgrade ]; then configured=${configured:-pmind}; fi
    if [ -n "$configured" ] && [ "$configured" != "$db" ]; then
        echo "PMIND_DB differs from the running app. Verify the database and persist PMIND_DB in .env before continuing." >&2
        exit 1
    fi
elif [ -n "$configured" ]; then
    db=$configured
elif [ "$1" = upgrade ]; then
    # Fresh local-search installs start Postgres before creating the app.
    db=$(docker compose exec -T db psql -XAt -v ON_ERROR_STOP=1 -U postgres -d postgres \
        -c "SELECT datname FROM pg_database WHERE NOT datistemplate AND datname <> 'postgres'")
    if [ "$db" != pmind ]; then
        echo "Cannot identify the app database. Set PMIND_DB explicitly." >&2
        exit 1
    fi
else
    echo "Start the app or specify PMIND_DB before backing up." >&2
    exit 1
fi
case "$db" in ''|[0-9]*|*[!a-z0-9_]*) echo "Invalid app database name" >&2; exit 1;; esac
printf '%s\n' "$db"
