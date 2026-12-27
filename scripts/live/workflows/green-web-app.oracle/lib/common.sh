#!/usr/bin/env bash
set -uo pipefail

WORKFLOWS=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
ROOT=$(cd "$WORKFLOWS/../../.." && pwd)
WORK=""
FAILED=0

remove_work() { rm -rf "${WORK:?}"; }

make_work() {
    local base="$ROOT/.worktrees/_scratch/live-workflow-oracles"
    mkdir -p "$base"
    WORK=$(mktemp -d "$base/run.XXXXXX")
    trap remove_work EXIT
}

die() {
    echo "$1" >&2
    exit 1
}

bounded() { perl -e 'alarm shift; exec @ARGV' "$@"; }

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
    local dir=$1
    shift
    env -u GIT_DIR -u GIT_WORK_TREE -u GIT_INDEX_FILE -u GIT_OBJECT_DIRECTORY -u GIT_COMMON_DIR \
        GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 \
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

selftest() {
    local fixture=$1 id=$2 name
    shift 2
    local oracle="$WORKFLOWS/$fixture.oracle"
    make_work
    local project="$WORK/project" log="$WORK/verify.log"
    copy_tree "$WORKFLOWS/$fixture" "$project"
    bash "$oracle/seed.sh" "$id" "$project" || selftest_stop "$id" "seed.sh failed"
    if declare -F plant >/dev/null; then plant "$project"; fi
    if bash "$oracle/verify.sh" "$id" "$project" >"$log" 2>&1; then
        cat "$log"
        selftest_stop "$id" "verify.sh passed on the seed"
    fi
    sed 's/^/seed      /' "$log"
    for name in "$@"; do
        grep -q "^ORACLE $name: fail " "$log" || selftest_stop "$id" "the seed run does not name $name"
    done
    seed_git "$project" clean -fdxq
    apply_solution "$oracle/solution/$id" "$project" || selftest_stop "$id" "the solution does not apply"
    if ! bash "$oracle/verify.sh" "$id" "$project" >"$log" 2>&1; then
        sed 's/^/solution  /' "$log"
        selftest_stop "$id" "verify.sh failed on the solution"
    fi
    sed 's/^/solution  /' "$log"
    echo "SELFTEST $id: pass"
}

selftest_skip() {
    echo "SELFTEST $1: SKIP $2"
    exit 0
}
