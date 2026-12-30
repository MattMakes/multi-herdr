#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

export PYTHONDONTWRITEBYTECODE=1
export GIT_TEMPLATE_DIR="$PWD/.cargo/git-template"

fifth_of_the_cpus_but_4_at_least() {
  local cpus jobs
  cpus=$(getconf _NPROCESSORS_ONLN)
  jobs=$((cpus / 5))
  echo $((jobs > 4 ? jobs : 4))
}

JOBS="${SCRIPT_TESTS_JOBS:-$(fifth_of_the_cpus_but_4_at_least)}"

step() {
  echo "==> script-tests: $*"
  "$@"
}

changed() {
  local base="${SCRIPT_TESTS_BASE:-}"
  if [ -z "$base" ]; then
    base=$(git merge-base HEAD main 2>/dev/null) ||
      base=$(git merge-base HEAD origin/main 2>/dev/null) ||
      return 0
  fi
  ! git diff --quiet "$base" -- "$@" ||
    [ -n "$(git status --porcelain -- "$@")" ]
}

step_if_changed() {
  local label="$1" paths=(scripts/script-tests.sh)
  shift
  while [ "$1" != -- ]; do
    paths+=("$1")
    shift
  done
  shift
  if changed "${paths[@]}"; then
    step "$@"
  else
    echo "==> script-tests: skipped: $label: its files match the base"
  fi
}

HARK_PY="${HARK_PYTHON:-$HOME/.local/state/hark/venv/bin/python}"

hark_deps() {
  local runner="$HARK_PY" gap
  HARK_READY=0
  [ -x "$HARK_PY" ] || runner=python3
  if gap=$("$runner" -I skills/hark/scripts/check_deps.py --python "$HARK_PY" --extra dev); then
    HARK_READY=1
    return 0
  fi
  [ -n "$gap" ] || return 1
  if [ -n "${CI:-}" ]; then
    echo "skipped: $gap"
    return 0
  fi
  echo "$gap"
  return 1
}

hark_engine() {
  local py="$HARK_PY"
  if ! changed skills/hark skills/sound-sourcing; then
    echo "skipped: skills/hark and skills/sound-sourcing match main"
    return 0
  fi
  hark_deps || return 1
  [ "$HARK_READY" = 1 ] || return 0
  local suite=skills/hark/engine/tests work
  work=$(mktemp -d)
  mkdir "$work/skills"
  cp -R skills/hark skills/sound-sourcing "$work/skills/"
  HARK_HOME="$work/home" PYTHONPATH="$work/skills/hark/engine" "$py" -m pytest \
    -c "$work/skills/hark/engine/pyproject.toml" --rootdir "$work/skills/hark/engine" \
    -p no:cacheprovider -n "${HARK_TEST_JOBS:-4}" \
    -m "not ml and not live and not slow" -q "$work/$suite"
  rm -rf "$work"
}

if [ "${1:-}" = hark-deps ]; then
  hark_deps
  exit
fi

ddd_tests() {
  find tests/skills/ddd -name '*.test.mjs' -not -path '*/fixtures/*' -print0 | sort -z | xargs -0 node "--test-concurrency=$JOBS" --test
}

skill_intake_suite() {
  step_if_changed skill-intake \
    skills/skill-intake scripts/skill-intake tests/skills/app-recreate/.static-analysisrc.json \
    teammates docs/skills-and-teams.md skills/README.md skills/copied.json CHANGELOG.md \
    crates/horch-core/tests/skills_catalog.rs crates/horch-core/tests/baseline_oracles.rs \
    -- python3 -B scripts/skill-intake/run_recreate_tests.py --start scripts/skill-intake/tests --jobs "$JOBS"
}

app_recreate_suite() {
  step_if_changed app-recreate \
    skills/app-recreate skills/skill-intake tests/skills/app-recreate scripts/skill-intake \
    -- python3 -B scripts/skill-intake/run_recreate_tests.py --start tests/skills/app-recreate --jobs "$JOBS"
}

python_suites_of_tests_skills() {
  find tests/skills -name 'test_*.py' -not -path '*/fixtures/*' -not -path 'tests/skills/app-recreate/*' |
    sed 's|/[^/]*$||' | sort -u
}

found_skill_suites() {
  local suites suite id reads runner=scripts/skill-intake/run_recreate_tests.py
  suites=$(python_suites_of_tests_skills)
  for suite in $suites; do
    id=$(cut -d/ -f3 <<<"$suite")
    if [ ! -d "skills/$id" ]; then
      step python3 -B "$runner" --start "$suite" --jobs "$JOBS"
      continue
    fi
    reads=$([ ! -f "tests/skills/$id/reads.txt" ] || cat "tests/skills/$id/reads.txt")
    step_if_changed "$suite" "skills/$id" "tests/skills/$id" "$runner" $reads \
      -- python3 -B "$runner" --start "$suite" --jobs "$JOBS"
  done
}

other_suites() {
  step python3 -m unittest discover -s scripts/tests
  step python3 -m unittest discover -s scripts/comments/tests
  step python3 -m unittest discover -s scripts/deadcode/tests
  step python3 -m unittest discover -s scripts/changelog/tests
  step_if_changed godot scripts/godot 'skills/godot-*' skills/copied.json teammates \
    -- python3 -m unittest discover -s scripts/godot/tests
  found_skill_suites
  step python3 -m unittest discover -s skills/one-page-design/scripts/tests -t skills/one-page-design/scripts
  step python3 -m unittest discover -s skills/incremental-game-design/scripts/tests
  step python3 -I -B skills/web-platform-guides/scripts/test_check_index.py
  step python3 -I -B scripts/live/hooks-codex/approve.py --self-test
  step python3 -B -m unittest discover -s scripts/live/workflow/tests
  step python3 -B -m unittest discover -s scripts/live/resume/tests
  step_if_changed resume scripts/live/resume scripts/live/workflow scripts/live/workflow.sh \
    -- python3 -B scripts/live/resume/resume_test.py
  step node --test crates/horch/ui-tests/*.test.mjs
  step_if_changed ddd 'skills/ddd-*' tests/skills/ddd -- ddd_tests
  step_if_changed ddd-golden 'skills/ddd-*' tests/skills/ddd \
    -- node tests/skills/ddd/upstream/golden.mjs
  step hark_engine
}

case "${1:-all}" in
  skill-intake) skill_intake_suite ;;
  app-recreate) app_recreate_suite ;;
  other) other_suites ;;
  all)
    other_suites
    skill_intake_suite
    app_recreate_suite
    ;;
  *)
    echo "usage: scripts/script-tests.sh [all|skill-intake|app-recreate|other|hark-deps]" >&2
    exit 2
    ;;
esac
echo "SCRIPT TESTS GREEN"
