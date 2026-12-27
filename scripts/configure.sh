#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
umask 077
set -C
file=${1:-.env}
if [ -e "$file" ]; then echo "$file already exists, keeping it"; exit 0; fi
secret() { openssl rand -hex 32; }
owner=$(secret)
app=$(secret)
setup=$(secret)
printf 'POSTGRES_PASSWORD=%s\nAPP_PASSWORD=%s\nPMIND_SETUP_SECRET=%s\nPMIND_PORT=8080\n' "$owner" "$app" "$setup" > "$file"
echo "Saved settings in $file. Read PMIND_SETUP_SECRET there for first sign-in."
