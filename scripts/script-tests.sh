#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

export PYTHONDONTWRITEBYTECODE=1

step() {
  echo "==> script-tests: $*"
  "$@"
}

hark_changed() {
  local base
  base=$(git merge-base HEAD main 2>/dev/null) ||
    base=$(git merge-base HEAD origin/main 2>/dev/null) ||
    return 0
  ! git diff --quiet "$base" -- skills/hark skills/sound-sourcing ||
    [ -n "$(git status --porcelain -- skills/hark skills/sound-sourcing)" ]
}

hark_engine() {
  local py="${HARK_PYTHON:-$HOME/.local/state/hark/venv/bin/python}"
  if [ ! -x "$py" ]; then
    echo "skipped: no hark venv at $py"
    return 0
  fi
  if ! hark_changed; then
    echo "skipped: skills/hark and skills/sound-sourcing match main"
    return 0
  fi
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

step python3 -m unittest discover -s scripts/comments/tests
step python3 -m unittest discover -s scripts/deadcode/tests
step python3 -m unittest discover -s scripts/godot/tests
step python3 -m unittest discover -s scripts/skill-intake/tests
step python3 -m unittest discover -s tests/skills/design-system -p 'test_*.py'
step python3 -m unittest discover -s skills/one-page-design/scripts/tests -t skills/one-page-design/scripts
step python3 -m unittest discover -s skills/incremental-game-design/scripts/tests
step python3 -I -B skills/web-platform-guides/scripts/test_check_index.py
step node --test crates/horch/ui-tests/*.test.mjs
step hark_engine
echo "SCRIPT TESTS GREEN"
