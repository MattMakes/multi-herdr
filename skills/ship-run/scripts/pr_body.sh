#!/bin/bash
set -euo pipefail

usage() {
  cat <<'H'
usage: pr_body.sh [--goal TEXT] [--run RUN] [--base REF] [--head REF] [--existing FILE]

Print a pull request body for a horch run to stdout.

  --goal TEXT      what the run does; without it, the body holds a FILL IN line
  --run RUN        run id or slug; default: the 1 active run of this project
  --base REF       base of the commit list; default: the base branch of the run
  --head REF       end of the commit list; default: the run branch
  --existing FILE  the present PR body; its horch:task sections are kept
  --help           print this text

Reads: horch ledger status --json, horch ledger events --json,
       git log <base>..<head> --oneline
Needs: horch, git, jq
Exit:  0 printed, 2 bad argument or missing input
H
}

die() { printf 'pr_body: %s\n' "$1" >&2; exit 2; }

goal="" run="" base="" head="" existing=""
while [ $# -gt 0 ]; do
  case "$1" in
    --help|-h) usage; exit 0 ;;
    --goal|--run|--base|--head|--existing)
      [ $# -ge 2 ] || die "$1 needs a value"
      case "$1" in
        --goal) goal=$2 ;;
        --run) run=$2 ;;
        --base) base=$2 ;;
        --head) head=$2 ;;
        --existing) existing=$2 ;;
      esac
      shift 2 ;;
    *) die "unknown argument: $1" ;;
  esac
done

for tool in horch git jq; do
  command -v "$tool" > /dev/null || die "$tool is not on PATH"
done
[ -z "$existing" ] || [ -f "$existing" ] || die "no file: $existing"

ledger() {
  local verb=$1
  if [ -n "$run" ]; then
    horch ledger "$verb" --json --run "$run"
  else
    horch ledger "$verb" --json
  fi
}

status="$(ledger status || true)"
jq -e '.run' > /dev/null 2>&1 <<< "$status" || die "horch ledger status --json printed no run"
events="$(ledger events)" || die "horch ledger events --json failed"

field() { jq -r --arg k "$1" '.run[$k] // empty' <<< "$status"; }
[ -n "$base" ] || base="$(field base_branch)"
[ -n "$head" ] || head="$(field run_branch)"
[ -n "$base" ] || die "the run has no base branch; pass --base"
[ -n "$head" ] || die "the run has no run branch; pass --head"
tip="$(git rev-parse --verify --quiet "$head^{commit}")" || die "no such ref: $head"
commits="$(git log "$base..$head" --oneline)" || die "no such range: $base..$head"

rows() {
  local text
  text="$(jq -r "$1" <<< "$status")"
  printf '%s\n' "${text:-- none}"
}

printf '## Goal\n\n%s\n' "${goal:-FILL IN: the goal of the run}"

printf '\n## Landed tasks\n\n'
rows '(.worktrees | map(select(.scratch | not) | select(.status == "cleaned" or .status == "landed") | .task)) as $landed
  | .tasks[].task | "T-\(.seq)" as $id
  | select(.status == "done" and (.kind == "work") and ($landed | index($id)))
  | "- \($id) \(.title)"'

printf '\n## Checks that ran\n\n'
jq -r --arg tip "$tip" '
  [.[] | select(.text | startswith("Run gate on \($tip):"))] | last
  | if . then "- \(.text)" else "- No run gate is recorded on \($tip)." end' <<< "$events"

printf '\n## Not done\n\n'
rows '.worktrees as $w | .tasks[].task | "T-\(.seq)" as $id
  | ([$w[] | select(.task == $id and (.scratch | not)) | .status]) as $s
  | if .status != "done" then "- \($id) \(.title): \(.status)\(if .status == "cancelled" and .summary then " (\(.summary | sub("^cancelled: "; "")))" else "" end)"
    elif ($s | any(. != "cleaned" and . != "landed")) then "- \($id) \(.title): done, worktree \($s | join(", "))"
    else empty end'

printf '\n## Commits\n\n<details><summary>%s..%s</summary>\n\n' "$base" "$head"
if [ -n "$commits" ]; then
  sed 's/^/- /' <<< "$commits"
else
  printf -- '- none\n'
fi
printf '\n</details>\n'

if [ -n "$existing" ]; then
  tr -d '\r' < "$existing" | awk '
    /^<!-- horch:task / { on = 1; print "" }
    on { print }
    /^<!-- \/horch:task / { on = 0 }'
fi
