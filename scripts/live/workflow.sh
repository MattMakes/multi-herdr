#!/usr/bin/env bash
set -euo pipefail

usage="usage: scripts/live/workflow.sh <id> [--trial] [--limit <minutes>]
       scripts/live/workflow.sh --verify <id> [--trial]
       scripts/live/workflow.sh --score <run folder>
       scripts/live/workflow.sh --self-test"

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
[ "$#" -gt 0 ] || { echo "$usage" >&2; exit 2; }
unset ANTHROPIC_API_KEY
export PYTHONDONTWRITEBYTECODE=1
exec python3 "$ROOT/scripts/live/workflow/fire.py" "$@"
