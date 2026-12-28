#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

JUDGE_A_CLONE=1

command -v node >/dev/null || selftest_skip wf-backend-service node
selftest green-backend wf-backend-service create-and-resolve unknown-code bad-url restart
