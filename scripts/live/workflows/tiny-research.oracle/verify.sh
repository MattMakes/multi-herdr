#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

[ "$1" = wf-research ] || die "verify.sh: tiny-research has no workflow $1"
make_work
copy_tree "$2" "$WORK/project"
bounded "$ORACLE_LIMIT" python3 -B "$WORKFLOWS/tiny-research.oracle/verify.py" \
    "$WORK/project/ai_docs/research/email-length"
