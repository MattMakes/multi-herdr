#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

ORACLE="$WORKFLOWS/tiny-notes.oracle"
[ -f "$ORACLE/verify/$1.mjs" ] || die "verify.sh: tiny-notes has no workflow $1"
make_work
bash "$ORACLE/seed.sh" "$1" "$WORK/seed" || exit 1
bounded "$ORACLE_LIMIT" node "$ORACLE/verify/$1.mjs" "$2" "$WORK"
