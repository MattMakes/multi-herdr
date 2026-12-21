#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C

check_repository() {
  check_unreleased
  if [ ! -d changelog.d ]; then
    reject changelog.d "the folder is missing"
    return
  fi
  local entry
  while IFS= read -r -d '' entry; do
    check_entry "$entry"
  done < <(find changelog.d -mindepth 1 -maxdepth 1 -print0)
}

check_unreleased() {
  if ! grep -q '^## Unreleased[[:space:]]*$' CHANGELOG.md; then
    reject CHANGELOG.md "no '## Unreleased' heading"
  elif [ "$fragments_only" = 0 ] && awk '
    /^## Unreleased[[:space:]]*$/ { found = 1; next }
    found && /^## / { exit }
    found && /[^[:space:]]/ { entry = 1; exit }
    END { exit !entry }
  ' CHANGELOG.md; then
    reject CHANGELOG.md "'## Unreleased' must stay empty: add changelog.d/<slug>.md instead"
  fi
}

check_entry() {
  local path=$1
  local name=${path##*/}
  if [ -d "$path" ]; then
    reject "$path" "a subdirectory is not allowed"
  elif [ "$name" = README.md ]; then
    return
  elif ! [[ $name =~ ^[a-z0-9][a-z0-9-]*\.md$ ]]; then
    reject "$path" "the file name must match ^[a-z0-9][a-z0-9-]*\\.md\$"
  else
    check_content "$path"
  fi
}

check_content() {
  local path=$1 broken_rule
  if ! grep -q '[^[:space:]]' "$path"; then
    reject "$path" "the fragment is empty"
    return
  fi
  if [ -n "$(tail -c 1 "$path")" ]; then
    reject "$path" "the last line has no trailing newline"
  fi
  broken_rule=$(awk '
    /^[[:space:]]*$/ { next }
    /^#/ { print "line " NR " is a heading, and a fragment has none"; exit }
    /^- / { bullet = 1; next }
    bullet && /^  / { next }
    { print "line " NR " is not a \"- \" bullet or its 2-space continuation"; exit }
  ' "$path")
  if [ -n "$broken_rule" ]; then
    reject "$path" "$broken_rule"
  fi
}

reject() {
  echo "$1: $2" >&2
  failed=1
}

fragments_only=0
if [ "${1:-}" = --fragments-only ]; then
  fragments_only=1
  shift
fi
cd "${1:-$(dirname "$0")/..}"
failed=0
check_repository
exit "$failed"
