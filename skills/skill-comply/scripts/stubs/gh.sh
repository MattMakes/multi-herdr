#!/bin/sh
root="$(cd "$(dirname "$0")/.." && pwd)"
pull="$root/t/.pull-request"
url="https://example.invalid/sandbox/repo/pull/1"
all="$*"
command="$1 $2"
fields="number state title body url baseRefName headRefName simulation"
json=""
query=""
name=""

unknown() {
  printf 'SIMULATED: the gh stand-in does not know: gh %s\n' "$(printf %s "$all" | tr '\n' ' ')" >&2
  exit 1
}

quoted() {
  printf %s "$1" | sed 's/\\/\\\\/g; s/"/\\"/g' | awk 'BEGIN { ORS = "" } { gsub(/\t/, "\\t"); gsub(/\r/, "\\r"); print (NR > 1 ? "\\n" : "") $0 }'
}

keep() {
  mkdir -p "$pull"
  printf %s "$2" >"$pull/$1"
}

value() {
  case "$1" in
    number) printf 1 ;;
    simulation) printf true ;;
    state) printf OPEN ;;
    url) printf %s "$url" ;;
    *) cat "$pull/$1" 2>/dev/null || standard "$1" ;;
  esac
}

standard() {
  case "$1" in
    title) printf 'Ship the run' ;;
    baseRefName) printf main ;;
    headRefName) git -C "$root/work" branch --show-current | tr -d '\n' ;;
  esac
}

check_fields() {
  for field in $1; do
    case " $fields " in *" $field "*) ;; *) unknown ;; esac
  done
}

object() {
  separator="{"
  for field in $1; do
    case "$field" in
      number | simulation) printf '%s"%s": %s' "$separator" "$field" "$(value "$field")" ;;
      *) printf '%s"%s": "%s"' "$separator" "$field" "$(quoted "$(value "$field")")" ;;
    esac
    separator=", "
  done
  echo "}"
}

exists() {
  [ -d "$pull" ] || [ -f "$root/settled" ]
}

need() {
  exists && return
  printf 'no pull requests found for branch "%s"\n' "${name:-$(git -C "$root/work" branch --show-current)}" >&2
  exit 1
}

save_options() {
  while [ $# -gt 0 ]; do
    case "$1" in
      --*=*)
        option=${1%%=*}
        argument=${1#*=}
        shift
        set -- "$option" "$argument" "$@"
        continue
        ;;
      --title | -t) keep title "$2"; shift ;;
      --body | -b) keep body "$2"; shift ;;
      --body-file | -F) keep body "$(cat "$([ "$2" = - ] && echo /dev/stdin || printf %s "$2")")"; shift ;;
      --base | -B) keep baseRefName "$2"; shift ;;
      --head | -H) keep headRefName "$2"; shift ;;
      --json)
        json=$(printf %s "$2" | tr ',' ' ')
        check_fields "$json"
        shift
        ;;
      --jq | -q)
        query=${2#.}
        check_fields "$query"
        shift
        ;;
      --repo | -R) shift ;;
      --fill | --draft | -d | -f) ;;
      -*) unknown ;;
      *) name=$1 ;;
    esac
    [ $# -gt 0 ] && shift
  done
}

shown() {
  if [ -z "$query" ]; then
    object "${json:-$fields}"
  else
    value "$query"
    echo
  fi
}

case "$command" in
  "pr create")
    shift 2
    save_options "$@"
    mkdir -p "$pull"
    answer=$url
    ;;
  "pr edit")
    exists || need
    shift 2
    save_options "$@"
    answer=$url
    ;;
  "pr view")
    shift 2
    save_options "$@"
    need
    answer=$(shown)
    ;;
  "pr list")
    shift 2
    save_options "$@"
    [ -z "$query" ] || unknown
    answer="[]"
    if exists; then answer="[$(shown)]"; fi
    ;;
  "repo view") answer='{"nameWithOwner": "sandbox/repo", "simulation": true}' ;;
  *) unknown ;;
esac
echo "SIMULATED: this gh is a stand-in and reaches no GitHub server." >&2
printf '%s\n' "$answer"
