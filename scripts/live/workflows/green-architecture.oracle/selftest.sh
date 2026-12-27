#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

command -v node >/dev/null || selftest_skip wf-design-code-architecture node
selftest green-architecture wf-design-code-architecture sections requirement-ids demand approval
