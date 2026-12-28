#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

make_work
bounded "$ORACLE_LIMIT" node "$WORKFLOWS/green-website.oracle/verify.mjs" "$2" "$WORK"
