#!/bin/sh
set -eu
if [ -n "${PMIND_SETUP_SECRET:-}" ]; then
    printf '%s\n' "$PMIND_SETUP_SECRET"
else
    cat /run/pmind/setup
fi
