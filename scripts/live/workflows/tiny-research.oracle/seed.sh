#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

command -v python3 >/dev/null || { echo "SKIP python3"; exit 3; }
seed_greenfield tiny-research wf-research "$1" "$2"
