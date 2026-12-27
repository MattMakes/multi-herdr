#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

make_work
node "$WORKFLOWS/made-website.oracle/verify.mjs" "$2" "$WORK"
