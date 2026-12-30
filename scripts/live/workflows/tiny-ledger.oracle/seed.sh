#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

case "$1" in
    wf-refactor | wf-improve-code-quality | wf-remove-technical-debt) seed_greenfield tiny-ledger "$1" "$1" "$2" ;;
    *) die "seed.sh: tiny-ledger has no workflow $1" ;;
esac
