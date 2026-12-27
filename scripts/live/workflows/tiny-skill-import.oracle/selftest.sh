#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

command -v cargo >/dev/null || selftest_skip wf-import-skill cargo
selftest tiny-skill-import wf-import-skill in-catalog skill-graph evaluation-record no-copied-line
