#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

FAILED_WORKFLOWS=0
prove() { (selftest tiny-ledger "$@") || FAILED_WORKFLOWS=1; }

prove wf-refactor function-length coverage
prove wf-improve-code-quality function-length coverage error-reported
prove wf-remove-technical-debt one-rule no-cycle dead-flag error-reported function-length
exit "$FAILED_WORKFLOWS"
