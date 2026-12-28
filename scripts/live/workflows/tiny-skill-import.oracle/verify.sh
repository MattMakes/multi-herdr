#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

CONDITIONS=(in-catalog skill-graph evaluation-record no-copied-line)

fail_each() {
    local name
    for name in "${CONDITIONS[@]}"; do oracle_fail "$name" "$1"; done
    exit 1
}

BUILD_LIMIT=3600
HORCH_LIMIT=300

make_work
PROJECT=$(cd "$2" && pwd)
NEW=$(cd "$PROJECT" && for skill in skills/*/SKILL.md; do
    seed_git "$PROJECT" cat-file -e "seed:$skill" 2>/dev/null || basename "$(dirname "$skill")"
done)
[ -n "$NEW" ] || fail_each "skills/ has no new skill"
[ "$(wc -l <<<"$NEW")" -eq 1 ] || fail_each "skills/ has more than 1 new skill: $(tr '\n' ' ' <<<"$NEW")"

cd "$PROJECT" || exit 1
bounded "$BUILD_LIMIT" env -u CARGO_TARGET_DIR cargo build --quiet --offline --locked -p horch 2>"$WORK/build.log" ||
    fail_each "horch does not build: $(grep -m 1 '^error' "$WORK/build.log")"

horch_of_the_clone() {
    bounded "$HORCH_LIMIT" env HORCH_TEAMMATES_DIR="$PROJECT/teammates" HORCH_PROJECT_DIR="$PROJECT" \
        HORCH_LEDGER_DB="$WORK/ledger.sqlite3" HORCH_STATE_DIR="$WORK/state" HORCH_DATA_DIR="$WORK/data" \
        "$PROJECT/target/debug/horch" "$@"
}

if horch_of_the_clone skills list --json | python3 "$WORKFLOWS/tiny-skill-import.oracle/verify.py" in-catalog "$NEW"; then
    oracle_pass in-catalog
else
    oracle_fail in-catalog "horch skills does not list $NEW"
fi

if [ ! -f "skills/$NEW/graph/logic.yaml" ]; then
    oracle_fail skill-graph "$NEW has no graph/logic.yaml"
elif horch_of_the_clone skills graph check >"$WORK/graph.log" 2>&1; then
    oracle_pass skill-graph
else
    oracle_fail skill-graph "$(tail -1 "$WORK/graph.log")"
fi

DIGEST=$(horch_of_the_clone skills show "$NEW" --json | python3 "$WORKFLOWS/tiny-skill-import.oracle/verify.py" digest)
RECORDS=$(grep -lx "skill_digest: $DIGEST" "eval-results/$NEW"/ER-*.md 2>/dev/null | wc -l | tr -d ' ')
if [ -n "$DIGEST" ] && [ "$RECORDS" -ge 1 ]; then
    oracle_pass evaluation-record
else
    oracle_fail evaluation-record "$RECORDS records in eval-results/$NEW have the digest '$DIGEST'"
fi

if ! COPIED=$(python3 "$WORKFLOWS/tiny-skill-import.oracle/verify.py" copied-lines \
    "$WORKFLOWS/tiny-skill-import/regex-from-examples" "skills/$NEW" 2>"$WORK/copied.log"); then
    oracle_fail no-copied-line "$(tail -1 "$WORK/copied.log")"
elif [ -z "$COPIED" ]; then
    oracle_pass no-copied-line
else
    oracle_fail no-copied-line "$COPIED"
fi
exit "$FAILED"
