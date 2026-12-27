#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

FAILED_WORKFLOWS=0
prove() { (selftest tiny-ledger "$@") || FAILED_WORKFLOWS=1; }

prove wf-refactor no-file one-rule coverage
prove wf-improve-code-quality no-file one-rule coverage error-reported
prove wf-remove-technical-debt no-file one-rule no-cycle dead-flag error-reported
exit "$FAILED_WORKFLOWS"
