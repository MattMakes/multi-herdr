#!/usr/bin/env bash
set -uo pipefail

WORKFLOWS=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
ROOT=$(cd "$WORKFLOWS/../../.." && pwd)
WORK=""
FAILED=0
ORACLE_LIMIT=3600
FAULT_LIMIT=300
LIMIT_PASSED=142

remove_work() { rm -rf "${WORK:?}"; }

make_work() {
    local base="${ORACLE_RUN:-$ROOT/.worktrees/_scratch/live-workflow-oracles}"
    mkdir -p "$base"
    WORK=$(mktemp -d "$base/run.XXXXXX")
    trap remove_work EXIT
}

die() {
    echo "$1" >&2
    exit 1
}

bounded() { perl "$WORKFLOWS/green-web-app.oracle/lib/bounded.pl" "$@"; }

oracle_pass() { echo "ORACLE $1: pass"; }
oracle_fail() {
    echo "ORACLE $1: fail $2"
    FAILED=1
}

copy_tree() {
    mkdir -p "$2"
    tar -C "$1" --exclude ./.worktrees -cf - . | tar -C "$2" -xf -
}

seed_git() {
    local dir=$1 above
    above=$(cd "$dir/.." && pwd -P) || return
    shift
    env -u GIT_DIR -u GIT_WORK_TREE -u GIT_INDEX_FILE -u GIT_OBJECT_DIRECTORY -u GIT_COMMON_DIR \
        GIT_CEILING_DIRECTORIES="$above" GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 \
        GIT_AUTHOR_NAME="Fixture" GIT_AUTHOR_EMAIL="fixture@example.invalid" \
        GIT_AUTHOR_DATE="2026-01-05T09:00:00Z" \
        GIT_COMMITTER_NAME="Fixture" GIT_COMMITTER_EMAIL="fixture@example.invalid" \
        GIT_COMMITTER_DATE="2026-01-05T09:00:00Z" \
        git -C "$dir" "$@"
}

seed_commit() {
    local dir=$1 message=$2
    [ -d "$dir/.git" ] || seed_git "$dir" init -q -b main
    seed_git "$dir" add -A
    [ -z "$(seed_git "$dir" status --porcelain)" ] || seed_git "$dir" commit -q -m "$message"
}

seed_greenfield() {
    local fixture=$1 expected=$2 id=$3 dir=$4
    [ "$id" = "$expected" ] || die "seed.sh: $fixture has no workflow $id"
    copy_tree "$WORKFLOWS/$fixture" "$dir"
    seed_commit "$dir" "Start the project"
}

snapshot_of() {
    local id=$1 ticket=$2
    local folder="${HORCH_FIRE_SNAPSHOTS:-}/$id"
    if [ -z "${HORCH_FIRE_SNAPSHOTS:-}" ] || [ ! -d "$folder" ]; then
        die "seed.sh: HORCH_FIRE_SNAPSHOTS has no folder $id, ticket $ticket writes it"
    fi
    echo "$folder"
}

apply_solution() {
    local solution=$1 dir=$2
    if [ -f "$solution/change.patch" ]; then
        seed_git "$dir" apply "$solution/change.patch"
    else
        copy_tree "$solution" "$dir"
    fi
}

selftest_stop() {
    echo "SELFTEST $1: fail $2"
    exit 1
}

seed_project() {
    local fixture=$1 id=$2 project=$3
    copy_tree "$WORKFLOWS/$fixture" "$project"
    bash "$WORKFLOWS/$fixture.oracle/seed.sh" "$id" "$project" || selftest_stop "$id" "seed.sh failed"
}

folder_of_the_run() {
    local source
    source=$(git --git-dir "$1/.git" reflog show --format=%gs HEAD 2>/dev/null | sed -n 's/^clone: from //p' | tail -1)
    echo "${source:-$1}"
}

judged_folder() {
    local project=$1 clone
    if [ -z "${JUDGE_A_CLONE:-}" ]; then
        echo "$project"
        return
    fi
    clone=$(mktemp -d "$WORK/clone.XXXXXX")/project
    seed_commit "$project" "Finish the run" &&
        seed_git "$WORK" clone -q --no-hardlinks "$project" "$clone" &&
        seed_git "$clone" remote remove origin &&
        echo "$clone"
}

expect_faults() {
    local id=$1 log=$2 name
    shift 2
    for name in "$@"; do
        grep -q "^ORACLE $name: fail " "$log" || selftest_stop "$id" "the run does not name $name"
    done
}

selftest() {
    local fixture=$1 id=$2
    shift 2
    local oracle="$WORKFLOWS/$fixture.oracle"
    make_work
    local project="$WORK/project" log="$WORK/verify.log" judged
    seed_project "$fixture" "$id" "$project"
    if declare -F plant >/dev/null; then plant "$project"; fi
    judged=$(judged_folder "$project") || selftest_stop "$id" "the seed has no clone"
    if bash "$oracle/verify.sh" "$id" "$judged" >"$log" 2>&1; then
        cat "$log"
        selftest_stop "$id" "verify.sh passed on the seed"
    fi
    sed 's/^/seed      /' "$log"
    expect_faults "$id" "$log" "$@"
    seed_git "$project" clean -fdxq
    apply_solution "$oracle/solution/$id" "$project" || selftest_stop "$id" "the solution does not apply"
    judged=$(judged_folder "$project") || selftest_stop "$id" "the solution has no clone"
    if ! bash "$oracle/verify.sh" "$id" "$judged" >"$log" 2>&1; then
        sed 's/^/solution  /' "$log"
        selftest_stop "$id" "verify.sh failed on the solution"
    fi
    sed 's/^/solution  /' "$log"
    echo "SELFTEST $id: pass"
}

processes_of_run() {
    local all
    all=$(ps axeww -o pid=,command=)
    grep -F "$WORK" <<<"$all" | grep -vF "ps axeww -o" | cut -c 1-120
}

judge_changed_solution() {
    fixture=$1 id=$2 change=$3 code=0
    make_work
    project="$WORK/project" log="$WORK/verify.log"
    seed_project "$fixture" "$id" "$project"
    apply_solution "$WORKFLOWS/$fixture.oracle/solution/$id" "$project" || selftest_stop "$id" "the solution does not apply"
    "$change" "$project" || selftest_stop "$id" "$change does not apply"
    judged=$(judged_folder "$project") || selftest_stop "$id" "$change has no clone"
    ORACLE_RUN="$WORK" bounded "$FAULT_LIMIT" bash "$WORKFLOWS/$fixture.oracle/verify.sh" "$id" "$judged" \
        >"$log" 2>&1 || code=$?
    sed "s/^/$change  /" "$log"
    left=$(processes_of_run)
    [ "$code" -ne "$LIMIT_PASSED" ] || selftest_stop "$id" "verify.sh does not end with $change"
    [ -z "$left" ] || selftest_stop "$id" "with $change these processes stay: $left"
}

selftest_fault() (
    judge_changed_solution "$1" "$2" "$3"
    shift 3
    [ "$code" -ne 0 ] || selftest_stop "$id" "verify.sh passed with $change"
    expect_faults "$id" "$log" "$@"
    echo "SELFTEST $id with $change: pass"
)

selftest_good() (
    judge_changed_solution "$1" "$2" "$3"
    [ "$code" -eq 0 ] || selftest_stop "$id" "verify.sh failed with $change"
    echo "SELFTEST $id with $change: pass"
)

selftest_skip() {
    echo "SELFTEST $1: SKIP $2"
    exit 0
}
