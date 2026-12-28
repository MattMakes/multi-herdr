#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

apply_solution() {
    bash "$WORKFLOWS/tiny-orders.oracle/seed.sh" wf-data-model "$2" && seed_git "$2" apply "$1/change.patch"
}

migration_has_no_end() { cp "$WORKFLOWS/tiny-orders.oracle/faults/endless-migration.sh" "$1/scripts/migrate.sh"; }

the_run_leaves_the_live_database() { :; }

the_run_changes_the_live_database() {
    python3 -c 'import sqlite3, sys
with sqlite3.connect(sys.argv[1]) as live:
    live.execute("UPDATE orders SET address = upper(address) WHERE id = 1")' "$1/data/orders.sqlite3"
}

clone_as_the_fire_does() {
    seed_git "$WORK" clone -q --no-hardlinks "$1" "$2" && seed_git "$2" remote remove origin
}

selftest_clone() (
    fault=$1 expected=$2
    make_work
    project="$WORK/project" clone="$WORK/clone" log="$WORK/verify.log"
    seed_project tiny-orders wf-data-model "$project"
    apply_solution "$WORKFLOWS/tiny-orders.oracle/solution/wf-data-model" "$project" ||
        selftest_stop wf-data-model "the solution does not apply"
    seed_commit "$project" "Apply the solution"
    clone_as_the_fire_does "$project" "$clone" || selftest_stop wf-data-model "the clone failed"
    "$fault" "$project" || selftest_stop wf-data-model "$fault does not apply"
    ORACLE_RUN="$WORK" bounded "$FAULT_LIMIT" bash "$WORKFLOWS/tiny-orders.oracle/verify.sh" wf-data-model "$clone" \
        >"$log" 2>&1
    sed "s/^/clone $fault  /" "$log"
    grep -qx "ORACLE live-unchanged: $expected" "$log" ||
        selftest_stop wf-data-model "on a clone, with $fault, live-unchanged is not: $expected"
    echo "SELFTEST wf-data-model on a clone with $fault: pass"
)

selftest_ignored_files() (
    make_work
    project="$WORK/project"
    seed_project tiny-orders wf-data-model "$project"
    seed_git "$project" check-ignore -q --no-index data/orders.sqlite3 ||
        selftest_stop wf-data-model "git does not ignore the live database"
    ! seed_git "$project" check-ignore -q --no-index docs/data/01-access.md ||
        selftest_stop wf-data-model "git ignores docs/data/, where the run writes its reports"
    echo "SELFTEST wf-data-model ignored files: pass"
)

selftest_ignored_files || exit 1
selftest_clone the_run_leaves_the_live_database pass || exit 1
selftest_clone the_run_changes_the_live_database "fail the rows are not the old rows" || exit 1
selftest_fault tiny-orders wf-data-model migration_has_no_end order-count address-columns rollback || exit 1
selftest tiny-orders wf-data-model order-count address-columns rollback
