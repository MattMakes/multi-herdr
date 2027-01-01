#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

unset GIT_ALTERNATE_OBJECT_DIRECTORIES GIT_CEILING_DIRECTORIES GIT_COMMON_DIR \
  GIT_CONFIG GIT_CONFIG_COUNT GIT_CONFIG_PARAMETERS GIT_DIR GIT_GRAFT_FILE \
  GIT_IMPLICIT_WORK_TREE GIT_INDEX_FILE GIT_INTERNAL_SUPER_PREFIX \
  GIT_NAMESPACE GIT_NO_REPLACE_OBJECTS GIT_OBJECT_DIRECTORY GIT_PREFIX \
  GIT_REPLACE_REF_BASE GIT_SHALLOW_FILE GIT_WORK_TREE
for v in $(compgen -e | grep -E '^GIT_CONFIG_(KEY|VALUE)_' || true); do
  unset "$v"
done

choice=$(python3 scripts/affected.py "$@")
echo "$choice"
SCRIPT_TESTS_BASE=$(awk -F'\t' '$1 == "base" { print $2 }' <<<"$choice")
export SCRIPT_TESTS_BASE

suite_of() {
  case "$*" in
    "cargo fmt "*) echo format ;;
    "cargo build "*) echo build ;;
    "cargo clippy "*" --release "*) echo release-lint ;;
    "cargo clippy "*) echo clippy ;;
    *" cargo doc "*) echo docs ;;
    "cargo test "*) echo tests ;;
    named_tests) echo read-tests ;;
    *" teammates --check") echo roster ;;
    scripts/check-req-coverage.sh) echo requirements ;;
    scripts/check-deps.sh) echo dependencies ;;
    scripts/verify-telemetry-e2e.sh) echo telemetry ;;
    "scripts/script-tests.sh "*) echo "$2" ;;
    godot_skills) echo godot ;;
    *) echo text ;;
  esac
}

step() {
  local suite crates argument command=()
  suite=$(suite_of "$@")
  if ! grep -q "^run"$'\t'"$suite"$'\t' <<<"$choice"; then
    echo "==> gate: skipped: $*"
    return 0
  fi
  read -ra crates <<<"$(arguments_of "$suite" | head -1)"
  for argument in "$@"; do
    if [ "$argument" = --workspace ]; then
      command+=("${crates[@]}")
    else
      command+=("$argument")
    fi
  done
  echo "==> gate: ${command[*]}"
  "${command[@]}"
}

arguments_of() {
  awk -F'\t' -v suite="$1" '$1 == "run" && $2 == suite { print $3 }' <<<"$choice"
}

named_tests() {
  local tests failed=0
  while read -ra tests; do
    cargo test --no-fail-fast "${tests[@]}" </dev/null || failed=1
  done < <(arguments_of read-tests)
  return "$failed"
}

no_spec_todo() {
  local hits token="SPEC-""TODO" pending="^[[:space:]]*PEND""ING:"
  hits=$({
    git grep -n "$token" -- .
    git grep -nE "$pending" -- '*.md'
  } || true)
  if [ -n "$hits" ]; then
    echo "unresolved spec markers found (close them):" >&2
    echo "$hits" >&2
    return 1
  fi
}

comment_ban() {
  python3 scripts/comments/comment_lint.py check
}

dead_code() {
  python3 scripts/deadcode/dead_lint.py check
}

skill_evals() {
  python3 scripts/skill-evals/evals.py check
}

godot_skills() {
  local dirs=(skills/godot-*/)
  if [ ! -d "${dirs[0]}" ]; then
    echo "skipped: no skills/godot-*"
    return 0
  fi
  python3 scripts/godot/xref_check.py
  python3 scripts/godot/api_check.py --strict-own skills/copied.json "${dirs[@]}"
  python3 scripts/godot/gdscript_blocks_check.py --strict-own skills/copied.json "${dirs[@]}"
  python3 scripts/godot/csharp_blocks_check.py --strict-own skills/copied.json "${dirs[@]}"
}

warn_on_other_rust_version() {
  local pinned installed
  pinned=$(sed -n 's/^channel = "\(.*\)"$/\1/p' rust-toolchain.toml)
  installed=$(rustc --version | awk '{print $2}')
  if [ "$installed" != "$pinned" ]; then
    echo "warning: rustc is $installed, but rust-toolchain.toml and CI use $pinned" >&2
  fi
}

warn_on_other_rust_version
step no_spec_todo
step comment_ban
step dead_code
step skill_evals
step scripts/check-changelog-fragments.sh
step cargo fmt --all --check
step cargo build --workspace --all-targets
step cargo build --workspace --bins
step cargo clippy --workspace --all-targets -- -D warnings
step cargo clippy --workspace --bins --release -- -D warnings
step env RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace
step cargo test --workspace --no-fail-fast
step named_tests
step env HORCH_TEAMMATES_DIR=teammates cargo run --quiet --bin horch -- teammates --check
step scripts/check-req-coverage.sh
step scripts/check-deps.sh
step scripts/verify-telemetry-e2e.sh
step scripts/script-tests.sh other
step scripts/script-tests.sh skill-intake
step scripts/script-tests.sh app-recreate
step godot_skills
echo "GATE GREEN"
