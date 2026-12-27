#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

apply_solution() {
    bash "$WORKFLOWS/tiny-orders.oracle/seed.sh" wf-data-model "$2" && seed_git "$2" apply "$1/change.patch"
}

selftest tiny-orders wf-data-model order-count address-columns rollback
