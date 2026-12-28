#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

WHOLE_LIMIT=14400
bounded "$WHOLE_LIMIT" python3 -B "$WORKFLOWS/tiny-csv.oracle/oracle.py" "$@"
