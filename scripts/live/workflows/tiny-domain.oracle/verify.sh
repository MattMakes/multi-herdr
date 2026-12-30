#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

make_work
copy_tree "$2" "$WORK/project"
bounded "$ORACLE_LIMIT" node "$WORKFLOWS/tiny-domain.oracle/verify.mjs" "$WORK/project/ddd" "$ROOT/skills/ddd-orchestrate/scripts/bin/ddd.mjs"
