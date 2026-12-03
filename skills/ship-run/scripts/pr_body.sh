#!/bin/bash
set -euo pipefail

usage() {
  cat <<'H'
usage: pr_body.sh --parts FILE [--existing FILE] [--drop-sections]

Print the pull request body of a horch run to stdout: the run-level parts,
then the task sections of the present body in 1 closed <details> block.

  --parts FILE      the run-level parts: "## What changes", "## Why" and
                    "## Gotchas", each with text
  --existing FILE   the present PR body; its horch:task sections are kept
  --drop-sections   print only the "Closes #<n>" lines of the task sections
  --help            print this text

Refuses a parts file with an empty part, or with a path under /Users/ or
/home/.
Exit: 0 printed, 2 bad argument or refused input
H
}

die() { printf 'pr_body: %s\n' "$1" >&2; exit 2; }

parts="" existing="" drop=""
while [ $# -gt 0 ]; do
  case "$1" in
    --help|-h) usage; exit 0 ;;
    --drop-sections) drop=1; shift ;;
    --parts|--existing)
      [ $# -ge 2 ] || die "$1 needs a value"
      case "$1" in
        --parts) parts=$2 ;;
        --existing) existing=$2 ;;
      esac
      shift 2 ;;
    *) die "unknown argument: $1" ;;
  esac
done

[ -n "$parts" ] || die "--parts is needed"
[ -f "$parts" ] || die "no file: $parts"
[ -z "$existing" ] || [ -f "$existing" ] || die "no file: $existing"

for part in "What changes" "Why" "Gotchas"; do
  awk -v want="## $part" '
    /^## / { on = ($0 == want); next }
    on && NF { found = 1 }
    END { exit !found }' "$parts" || die "the part '## $part' is missing or empty in $parts"
done
if grep -nE '/(Users|home)/' "$parts" >&2; then
  die "$parts holds a private path"
fi

cat "$parts"
[ -n "$existing" ] || exit 0

sections="$(tr -d '\r' < "$existing" | awk '
  /^<!-- horch:task / { if (seen++) print ""; on = 1 }
  on { print }
  /^<!-- \/horch:task / { on = 0 }')"
[ -n "$sections" ] || exit 0

if [ -n "$drop" ]; then
  closes="$(grep -E '^Closes #[0-9]+$' <<< "$sections" | sort -u || true)"
  [ -z "$closes" ] || printf '\n%s\n' "$closes"
else
  printf '\n<details>\n<summary>Each change in detail</summary>\n\n%s\n\n</details>\n' "$sections"
fi
