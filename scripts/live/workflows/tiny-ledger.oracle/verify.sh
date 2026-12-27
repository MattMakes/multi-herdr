#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

make_work
copy_tree "$2" "$WORK/project"
export PYTHONDONTWRITEBYTECODE=1
exec_checks() { bounded 300 python3 "$WORKFLOWS/tiny-ledger.oracle/verify.py" "$WORK/project" "$WORK" "$@"; }

case "$1" in
    wf-refactor) exec_checks recorded-outputs function-length coverage ;;
    wf-improve-code-quality) exec_checks recorded-outputs function-length coverage error-reported ;;
    wf-remove-technical-debt) exec_checks recorded-outputs one-rule no-cycle dead-flag error-reported function-length ;;
    *) die "verify.sh: tiny-ledger has no workflow $1" ;;
esac
