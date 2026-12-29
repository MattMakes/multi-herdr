#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

ORACLE="$WORKFLOWS/tiny-ledger.oracle"
FAILED_WORKFLOWS=0
prove() { (selftest tiny-ledger "$@") || FAILED_WORKFLOWS=1; }

texts_have_a_syntax_error() { echo "def broken(" >>"$1/ledger/texts.py"; }
disprove() { selftest_fault tiny-ledger "$1" texts_have_a_syntax_error "${@:2}" || FAILED_WORKFLOWS=1; }

report_has_only_the_amount() { seed_git "$1" apply "$ORACLE/faults/report-with-the-amount.patch"; }
report_has_no_input() { seed_git "$1" apply "$ORACLE/faults/report-with-no-input.patch"; }

selftest_good tiny-ledger wf-improve-code-quality report_has_only_the_amount || FAILED_WORKFLOWS=1
selftest_fault tiny-ledger wf-improve-code-quality report_has_no_input error-reported || FAILED_WORKFLOWS=1
disprove wf-improve-code-quality recorded-outputs no-file one-rule coverage error-reported
disprove wf-remove-technical-debt recorded-outputs no-file one-rule no-cycle error-reported
prove wf-refactor no-file one-rule coverage
prove wf-improve-code-quality no-file one-rule coverage error-reported
prove wf-remove-technical-debt no-file one-rule no-cycle dead-flag error-reported
exit "$FAILED_WORKFLOWS"
