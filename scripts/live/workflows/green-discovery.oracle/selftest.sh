#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

JUDGE_A_CLONE=1

command -v node >/dev/null || selftest_skip wf-product-discovery node
selftest green-discovery wf-product-discovery sections cited-interviews review-verdict decision
