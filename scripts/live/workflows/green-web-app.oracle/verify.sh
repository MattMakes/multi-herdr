#!/usr/bin/env bash
source "$(dirname "$0")/lib/common.sh"

make_work
copy_tree "$2" "$WORK/project"
bounded "$ORACLE_LIMIT" node "$WORKFLOWS/green-web-app.oracle/verify.mjs" "$WORK/project" "$WORK"
