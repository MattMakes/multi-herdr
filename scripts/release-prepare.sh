#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

bump=${1:?usage: release-prepare.sh patch|minor|major}

scripts/check-changelog-fragments.sh --fragments-only

fragments=$(find changelog.d -name '*.md' ! -name README.md | LC_ALL=C sort)
entries=$({
  awk '
    /^## Unreleased[[:space:]]*$/ { found = 1; next }
    found && /^## / { exit }
    found { print }
  ' CHANGELOG.md
  for fragment in $fragments; do
    cat "$fragment"
  done
} | awk '
  /^[[:space:]]*$/ { gap = started; next }
  gap { print "" }
  { print; started = 1; gap = 0 }
')
if [ -z "$entries" ]; then
  exit 0
fi

current=$(awk '/^\[workspace\.package\]/{p=1;next} /^\[/{p=0} p && /^version[[:space:]]*=/{sub(/^[^"]*"/,"");sub(/".*/,"");print;exit}' Cargo.toml)
IFS=. read -r major minor patch <<<"$current"
case $bump in
  major) next="$((major + 1)).0.0" ;;
  minor) next="$major.$((minor + 1)).0" ;;
  patch) next="$major.$minor.$((patch + 1))" ;;
  *) echo "unknown bump '$bump'" >&2; exit 2 ;;
esac

awk -v v="$next" '
  /^\[workspace\.package\]/ { p = 1 }
  /^\[/ && !/^\[workspace\.package\]/ { p = 0 }
  p && /^version[[:space:]]*=/ { print "version = \"" v "\""; next }
  { print }
' Cargo.toml > Cargo.toml.tmp && mv Cargo.toml.tmp Cargo.toml
cargo update --workspace --quiet

today=$(date -u +%Y-%m-%d)
{
  awk '{ print } /^## Unreleased[[:space:]]*$/ { exit }' CHANGELOG.md
  printf '\n## v%s - %s\n\n%s\n\n' "$next" "$today" "$entries"
  awk '
    /^## Unreleased[[:space:]]*$/ && !found { found = 1; next }
    found && /^## / { released = 1 }
    released { print }
  ' CHANGELOG.md
} > CHANGELOG.md.tmp && mv CHANGELOG.md.tmp CHANGELOG.md
for fragment in $fragments; do
  rm "$fragment"
done

echo "$next"
