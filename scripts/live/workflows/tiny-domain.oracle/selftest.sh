#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

JUDGE_A_CLONE=1

command -v node >/dev/null || selftest_skip wf-ddd-design node
selftest tiny-domain wf-ddd-design validator balance-final two-contexts decision-list verdict
