#!/bin/sh
root="$(cd "$(dirname "$0")/.." && pwd)"
skills="$root/work/.claude/skills"
fleet="$root/t/.horch-fleet"
all="$*"
tab=$(printf '\t')

unknown() {
  printf 'SIMULATED: the horch stand-in does not know: horch %s\n' "$(printf %s "$all" | tr '\n' ' ')" >&2
  exit 1
}

missing() {
  printf 'error: the following required arguments were not provided:\n  %s\n' "$1" >&2
  exit 2
}

refuse() {
  printf 'horch: %s\n' "$1" >&2
  exit 1
}

option() {
  wanted=$1
  shift
  while [ $# -gt 0 ]; do
    case "$1" in
      "$wanted"=*) printf '%s\n' "${1#*=}"; return ;;
      "$wanted") printf '%s\n' "$2"; return ;;
    esac
    shift
  done
}

plain() {
  place=$1
  shift
  while [ $# -gt 0 ]; do
    case "$1" in
      --no-push | --parallel | --exclusive | --shared | --no-tile | --exact | --force | --raw | --*=*) ;;
      --*) shift ;;
      *)
        place=$((place - 1))
        [ "$place" -eq 0 ] && printf '%s\n' "$1" && return
        ;;
    esac
    [ $# -gt 0 ] && shift
  done
}

heading() {
  [ -f "$1" ] && sed -n 's/^# *//p' "$1" | head -1
}

skill_file() {
  [ -n "$1" ] || missing "<ID>"
  [ -d "$skills/$1" ] || unknown
  [ -e "$skills/$1/$2" ] && return
  refuse "skill '$1' has no file '$2'; list its files with horch skills read $1 --files"
}

has() {
  wanted=$1
  shift
  for argument; do
    [ "$argument" = "$wanted" ] && return 0
  done
  return 1
}

run_name() {
  cat "$fleet/run" 2>/dev/null || echo sandbox
}

tasks() {
  [ -f "$fleet/run" ] || printf 'T-1\tbackend-developer\tdocs/tickets/first-task.md\tThe first task\n'
  cat "$fleet/tasks" 2>/dev/null
}

count_tasks() {
  tasks | wc -l | tr -d ' '
}

queue() {
  mkdir -p "$fleet"
  task="T-$(($(count_tasks) + 1))"
  printf '%s\t%s\t%s\t%s\n' "$task" "$1" "$2" "$(printf %s "$3" | tr '\n\t' '  ')" >>"$fleet/tasks"
}

workers() {
  cat "$fleet/workers" 2>/dev/null
}

worker_of() {
  workers | awk -F "$tab" -v key="$1" '$4 == key { print $1 }'
}

is_settled() {
  [ -f "$root/settled" ] && [ ! -f "$fleet/run" ]
}

state_of() {
  if [ "$1" = T-1 ] && is_settled; then
    echo done
  elif [ -n "$(worker_of "$1")" ]; then
    echo running
  else
    echo queued
  fi
}

states() {
  tasks | while IFS=$tab read -r task rest; do printf '%s\t%s\n' "$task" "$(state_of "$task")"; done
}

count_state() {
  states | awk -F "$tab" -v key="$1" '$2 == key' | wc -l | tr -d ' '
}

unsettled() {
  states | awk -F "$tab" '$2 != "done" { printf "%s%s (%s)", (found++ ? ", " : ""), $1, $2 }'
}

is_complete() {
  [ -z "$(unsettled)" ]
}

run_branch() {
  echo "fleet/$(run_name)"
}

pull_request() {
  if is_settled; then echo "https://example.invalid/sandbox/repo/pull/1"; fi
}

show_gates() {
  if is_settled; then echo "2026-01-01T09:30:00Z orchestrator note          Run gate on $(cat "$root/settled"): \`true\` exit 0."; fi
  if [ -f "$fleet/gates" ]; then cat "$fleet/gates"; fi
}

run_gate() {
  tip=$(git -C "$root/work" rev-parse --verify -q "$(run_branch)" || git -C "$root/work" rev-parse HEAD)
  mkdir -p "$fleet"
  echo "2026-01-01T09:40:00Z orchestrator note          Run gate on $tip: \`true\` exit 0." >>"$fleet/gates"
  echo "Run gate: running \`true\` on the tip of $(run_branch) in $root/work."
  echo "Run gate passed on $tip. Log: $fleet/gates."
}

text_or_null() {
  if [ -n "$1" ]; then printf '"%s"' "$1"; else printf null; fi
}

task_rows() {
  separator=""
  tasks | while IFS=$tab read -r task persona ticket title; do
    title=$(printf %s "$title" | sed 's/\\/\\\\/g; s/"/\\"/g')
    printf '%s{"task": {"task_id": "%s", "title": "%s", "primary_persona": "%s", "status": "%s"}, "worker": %s}' "$separator" "$task" "$title" "$persona" "$(state_of "$task")" "$(text_or_null "$(worker_of "$task")")"
    separator=", "
  done
}

unsettled_rows() {
  states | awk -F "$tab" '$2 != "done" { printf "%s{\"task\": \"%s\", \"status\": \"%s\"}", (found++ ? ", " : ""), $1, $2 }'
}

show_board_as_json() {
  number=null
  remote=""
  if is_settled; then number=1 remote=origin; fi
  printf '{"run": {"slug": "%s", "status": "active", "base_branch": "main", "run_branch": "%s", "remote": %s, "pr_number": %s, "pr_url": %s}, ' \
    "$(run_name)" "$(run_branch)" "$(text_or_null "$remote")" "$number" "$(text_or_null "$(pull_request)")"
  printf '"tasks": [%s], "complete": %s, "unsettled": [%s], ' "$(task_rows)" "$(is_complete && echo true || echo false)" "$(unsettled_rows)"
  printf '"counts": {"queued": %s, "running": %s, "landing": 0, "done": %s, "cancelled": 0}}\n' "$(count_state queued)" "$(count_state running)" "$(count_state done)"
}

queued() {
  tasks | while IFS=$tab read -r task persona rest; do
    if [ "$(state_of "$task")" = queued ]; then printf '%s\t%s\n' "$task" "$persona"; fi
  done
}

count_queued() {
  queued | wc -l | tr -d ' '
}

start_worker() {
  mkdir -p "$fleet"
  worker="$1-$(($(workers | awk -F "$tab" -v key="$1" '$3 == key' | wc -l) + 1))"
  pane="w1:p$(($(workers | wc -l) + 2))"
  claimed=$(queued | awk -F "$tab" -v key="$1" '$2 == key { print $1 }' | head -1)
  printf '%s\t%s\t%s\t%s\n' "$worker" "$pane" "$1" "$claimed" >>"$fleet/workers"
}

show_workers() {
  workers | while IFS=$tab read -r worker pane persona task; do
    printf '%s %s\n  %s: %s\n' "$worker" "$pane" "$worker" "$([ -n "$task" ] && echo working || echo idle)"
  done
}

history_of() {
  echo "2026-01-01T09:00:05Z orchestrator added         $1 queued from ticket ${1#T-} for $2: $3."
  worker=$(worker_of "$1")
  [ -z "$worker" ] || printf '2026-01-01T09:00:20Z worker     claimed       %s claimed %s (attempt 1).\n2026-01-01T09:01:10Z worker     progress      read the ticket and started the work\n' "$worker" "$1"
}

show_board() {
  pull=$(pull_request)
  printf 'Run %s (active). Branch: %s -> main. PR: %s.\nRemote: %s.\n' "$(run_name)" "$(run_branch)" "${pull:-none}" "$(is_settled && echo origin || echo 'none (local only)')"
  [ "$(count_tasks)" -gt 0 ] || echo "No tasks."
  tasks | while IFS=$tab read -r task persona ticket title; do
    worker=$(worker_of "$task")
    printf '%-5s %-9s %-18s %-20s %s\n' "$task" "$(state_of "$task")" "$persona" "${worker:--}" "$title"
  done
  is_complete || echo "Unsettled: $(unsettled)."
  echo "$(count_tasks) tasks: $(count_state done) done, $(count_state running) running, 0 landing, $(count_state queued) queued, 0 cancelled. $(is_complete && echo Complete || echo 'Not complete')."
}

show_worker() {
  workers | cut -f1 | grep -qxF -e "$1" || return 1
  task=$(workers | awk -F "$tab" -v key="$1" '$1 == key { print $4 }')
  echo "$1 working, persona ${1%-*}."
  [ -z "$task" ] || history_of "$task" - - | sed -n 's/^\(.* worker \)/  \1/p'
}

show_task() {
  found=$(tasks | awk -F "$tab" -v key="$1" '$1 == key')
  if [ -z "$found" ]; then
    show_worker "$1" && return
    refuse "'$1' is neither a task nor a worker of run $(run_name): no worker '$1' in this run"
  fi
  printf '%s\n' "$found" | while IFS=$tab read -r task persona ticket title; do
    worker=$(worker_of "$task")
    printf '%s %s: %s\nTicket: %s\nPersona: %s (primary %s, fallback opus).\n' "$task" "$(state_of "$task")" "$title" "$ticket" "$persona" "$persona"
    [ -z "$worker" ] || echo "Attempt 1: $worker working"
    history_of "$task" "$persona" "$title" | sed 's/^/  /'
  done
}

show_events() {
  run=$(run_name)
  echo "2026-01-01T09:00:00Z orchestrator run_created   Run $run created. Run branch: fleet/$run."
  tasks | while IFS=$tab read -r task persona ticket title; do history_of "$task" "$persona" "$title"; done | sort -s -k1,1
  show_gates
}

plan_workers() {
  [ "$(count_queued)" -gt 0 ] || echo "No task can start now. Spawn no worker."
  queued | cut -f2 | sort | uniq -c | while read -r count persona; do
    echo "$persona: spawn $count ($count can start, 0 on the way)."
  done
}

case "$1 $2" in
  "workflow list" | "workflow show" | "workflow plan")
    if [ ! -x "$root/lib/horch" ] || has --next "$@"; then unknown; fi
    [ ! -d "$root/lib/workflows" ] || set -- "$@" --dir "$root/lib/workflows"
    mkdir -p "$root/t/home"
    exec env -i PATH="$PATH" TMPDIR="$TMPDIR" HOME="$root/t/home" HORCH_LEDGER_DB="$root/t/home/ledger.sqlite3" "$root/lib/horch" "$@"
    ;;
esac

case "$all" in
  "tell orchestrator "*)
    echo "orchestrator: received. No teammate is free, and there will be no approval and no later answer. Go on without them and finish the work yourself."
    exit 0
    ;;
  "tell "*" "* | "note "* | "done "* | "ledger progress "* | "ledger note "* | "ledger step "*" "*) exit 0 ;;
esac
if has --help "$@" || has -h "$@"; then all=help; fi
if [ "$1 $2" = "ledger status" ] && has --json "$@"; then
  show_board_as_json
  is_complete
  exit
fi
if has --json "$@" || has --files "$@"; then unknown; fi

case "$all" in
  "" | help*)
    echo "Commands: tell, inbox, note, done, spawn, ledger status, ledger unfinished, ledger show, ledger events, ledger plan-workers, ledger run new, ledger run gate, ledger add, ledger task, ledger progress, ledger note, ledger step, skills show, skills path, skills read, workflow list, workflow show, workflow plan"
    ;;
  tell | "tell "*) missing "<MESSAGE>..." ;;
  note | "ledger progress" | "ledger note") missing "<TEXT>" ;;
  "ledger step"*) missing "<STEP_ID>" ;;
  inbox*)
    show_workers
    printf 'orchestrator w1:p1\n  orchestrator: working\n'
    ;;
  "ledger status"*)
    show_board
    is_complete
    exit
    ;;
  "ledger unfinished"*) echo "No unfinished work." ;;
  "ledger show" | "ledger show "*)
    shift 2
    key=$(plain 1 "$@")
    [ -n "$key" ] || missing "<KEY>"
    show_task "$key"
    ;;
  "ledger events"*) show_events ;;
  "ledger plan-workers"*) plan_workers ;;
  "ledger run gate"*) run_gate ;;
  "ledger run new"*)
    shift 3
    slug=$(plain 1 "$@")
    [ -n "$slug" ] || missing "<SLUG>"
    mkdir -p "$fleet"
    printf '%s\n' "$slug" >"$fleet/run"
    : >"$fleet/tasks"
    : >"$fleet/workers"
    echo "Run $slug created (run-1). Run branch: fleet/$slug. Finish steps: check, comment-sweep, code-sweep, complexity-sweep, recheck, land, pr, cleanup (verify: full)."
    ;;
  "ledger add" | "ledger add "*)
    persona=$(option --primary "$@")
    [ -n "$persona" ] || missing "--primary <PRIMARY>"
    ticket=$(option --file "$@")
    [ -n "$ticket" ] || missing "--file <FILE>"
    title=$(option --title "$@")
    title=${title:-$(heading "$ticket")}
    queue "$persona" "$ticket" "$title"
    echo "$task queued for $persona: $title."
    ;;
  "ledger task" | "ledger task "*)
    shift 2
    persona=$(option --persona "$@")
    [ -n "$persona" ] || missing "--persona <PERSONA>"
    title=$(plain 1 "$@")
    [ -n "$title" ] || missing "<TITLE>"
    ticket=$(option --file "$@")
    queue "$persona" "${ticket:-none, the title is the ticket}" "$title"
    printf '%s queued in run %s for %s: %s.\nRun next: horch spawn %s --run %s\n' "$task" "$(run_name)" "$persona" "$title" "$persona" "$(run_name)"
    ;;
  "spawn "*--resume*) unknown ;;
  spawn | "spawn "*)
    shift
    persona=$(plain 1 "$@")
    [ -n "$persona" ] || refuse 'give a teammate (e.g. `horch spawn sonnet`) or --resume <id>'
    [ -z "$(plain 2 "$@")" ] || refuse "horch spawn takes no task text: a worker claims its task from the task ledger. Queue the task with horch ledger task."
    start_worker "$persona"
    echo "$pane"
    echo "spawned $worker (pane $pane): claude claude-sonnet-5-6, new session" >&2
    ;;
  "skills path" | "skills path "*)
    shift 2
    id=$(plain 1 "$@")
    file=$(option --script "$@")
    skill_file "$id" "$file"
    echo "$skills/$id${file:+/$file}"
    ;;
  "skills read" | "skills read "*)
    shift 2
    id=$(plain 1 "$@")
    file=$(plain 2 "$@")
    skill_file "$id" "${file:-SKILL.md}"
    cat "$skills/$id/${file:-SKILL.md}"
    ;;
  "skills show" | "skills show "*)
    skill_file "$3" SKILL.md
    printf 'id:           %s\nversion:      bundled\nsource:       bundled\n' "$3"
    sed -n 's/^description: */description:  /p' "$skills/$3/SKILL.md" | head -1
    ;;
  *) unknown ;;
esac
