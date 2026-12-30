#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

make_work
copy_tree "$2" "$WORK/project"
export PYTHONDONTWRITEBYTECODE=1
(cd "$WORKFLOWS/tiny-orders" && python3 -m orders.generate "$WORK/live.sqlite3") || die "verify.sh: no live database"
bounded "$ORACLE_LIMIT" python3 "$WORKFLOWS/tiny-orders.oracle/verify.py" "$WORK/project" "$WORK"
