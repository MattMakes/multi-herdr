#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

apply_solution() {
    bash "$WORKFLOWS/tiny-orders.oracle/seed.sh" wf-data-model "$2" && seed_git "$2" apply "$1/change.patch"
}

migration_has_no_end() { cp "$WORKFLOWS/tiny-orders.oracle/faults/endless-migration.sh" "$1/scripts/migrate.sh"; }

selftest_fault tiny-orders wf-data-model migration_has_no_end order-count address-columns rollback || exit 1
selftest tiny-orders wf-data-model order-count address-columns rollback
