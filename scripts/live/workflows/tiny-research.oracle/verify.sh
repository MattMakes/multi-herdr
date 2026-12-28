#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

[ "$1" = wf-research ] || die "verify.sh: tiny-research has no workflow $1"
FOLDER=ai_docs/research/email-length
make_work
copy_tree "$2" "$WORK/project"
LOCAL="$(folder_of_the_run "$2")/$FOLDER"
if [ ! -s "$WORK/project/$FOLDER/report.md" ] && [ -d "$LOCAL" ]; then copy_tree "$LOCAL" "$WORK/project/$FOLDER"; fi
bounded "$ORACLE_LIMIT" python3 -B "$WORKFLOWS/tiny-research.oracle/verify.py" "$WORK/project/$FOLDER"
