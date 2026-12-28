#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

FAILED_WORKFLOWS=0
prove() { (selftest tiny-ledger "$@") || FAILED_WORKFLOWS=1; }

texts_have_a_syntax_error() { echo "def broken(" >>"$1/ledger/texts.py"; }
disprove() { selftest_fault tiny-ledger "$1" texts_have_a_syntax_error "${@:2}" || FAILED_WORKFLOWS=1; }

disprove wf-improve-code-quality recorded-outputs no-file one-rule coverage error-reported
disprove wf-remove-technical-debt recorded-outputs no-file one-rule no-cycle error-reported
prove wf-refactor no-file one-rule coverage
prove wf-improve-code-quality no-file one-rule coverage error-reported
prove wf-remove-technical-debt no-file one-rule no-cycle dead-flag error-reported
exit "$FAILED_WORKFLOWS"
