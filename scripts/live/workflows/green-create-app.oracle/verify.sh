#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

make_work
copy_tree "$2" "$WORK/project"
node "$WORKFLOWS/green-create-app.oracle/verify.mjs" "$WORK/project" "$WORK"
