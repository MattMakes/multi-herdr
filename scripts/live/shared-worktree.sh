#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
HORCH_BIN="${HORCH_BIN:-$ROOT/target/debug/horch}"
FAKE_HERDR="${FAKE_HERDR:-$ROOT/target/debug/fake-herdr}"
CLAUDE_MODEL="${CLAUDE_MODEL:-haiku}"
SCR="$ROOT/.worktrees/_scratch/live-shared-worktree"
STATE="${LIVE_STATE_ROOT:-$HOME/.local/state/hsw}"
PROJECT="$SCR/repo"
ROSTER="$SCR/teammates"
EVIDENCE="$SCR/evidence"
DB="$SCR/ledger/ledger.sqlite3"
RUN_BRANCH="run-branch"
OTHER_ROOT="$STATE-worktrees/0badc0de"
WAIT_SECS=240
FAILS=0

main() {
  require_tools
  trap stop_everything EXIT
  make_repository
  make_roster
  check_scratch_repo_and_map
  check_add_map_groups
  start_workers
  check_two_workers_join_one_worktree
  check_own_gate_and_dirty_sibling
  touch "$PROJECT/live-go"
  check_group_close_land_and_cleanup
  check_sandbox_with_two_roots
  check_no_process_left
  exit $((FAILS > 0))
}

pass() { echo "PASS $1: $2"; }
fail() { echo "FAIL $1: $2"; FAILS=$((FAILS + 1)); }

require_tools() {
  local tool dir
  for tool in claude git python3 zsh; do
    if ! command -v "$tool" >/dev/null 2>&1; then
      echo "SKIP shared-worktree: $tool is not installed"
      exit 0
    fi
  done
  for tool in "$HORCH_BIN" "$FAKE_HERDR"; do
    if ! [ -x "$tool" ]; then
      echo "SKIP shared-worktree: $tool is missing; run cargo build --workspace --bins"
      exit 0
    fi
  done
  for dir in "$STATE" "$STATE-broker" "$STATE-worktrees"; do
    if [ -e "$dir" ]; then
      echo "FAIL shared-worktree: $dir exists; remove it or set LIVE_STATE_ROOT"
      exit 1
    fi
  done
  echo "claude $(env -u ANTHROPIC_API_KEY claude --version), model $CLAUDE_MODEL"
}

isolated() {
  env -i HOME="$HOME" USER="${USER:-}" LOGNAME="${LOGNAME:-}" SHELL="$(command -v zsh)" \
    TERM=xterm-256color TMPDIR="${TMPDIR:-/tmp}" PATH="$SCR/bin:$PATH" \
    HORCH_STATE_DIR="$STATE" HORCH_DATA_DIR="$SCR/data" HORCH_LEDGER_DB="$DB" HORCH_PROJECT_DIR="$PROJECT" \
    HORCH_TEAMMATES_DIR="$ROSTER" HORCH_HERDR_BIN="$SCR/bin/fake-herdr" HORCH_BACKEND=herdr \
    HORCH_CLAUDE_BIN="$SCR/bin/claude-print" HORCH_FAKE_SCENARIO=exec \
    HORCH_FAKE_LOG="$SCR/fake.log" HORCH_NO_UPDATE=1 HORCH_NO_WAKE=1 HORCH_NO_WATCHDOG=1 \
    HERDR_PANE_ID=w1:p1 HORCH_WORKSPACE_ID=w1 "$@"
}

horch() { (cd "$PROJECT" && isolated "$SCR/bin/horch" "$@"); }

g() { git -C "$PROJECT" "$@"; }

query() {
  python3 -I - "$DB" "$1" <<'PY'
import sqlite3, sys
db = sqlite3.connect(f"file:{sys.argv[1]}?mode=ro", uri=True, timeout=10)
print("\n".join("|".join(str(cell) for cell in row) for row in db.execute(sys.argv[2])))
PY
}

wait_for() {
  local end=$(($(date +%s) + WAIT_SECS))
  while [ "$(date +%s)" -lt "$end" ]; do
    if "$@"; then return 0; fi
    if [ -n "$(query "SELECT role FROM workers WHERE status IN ('stopped', 'incomplete', 'launch_failed')")" ]; then return 1; fi
    sleep 1
  done
  return 1
}

make_repository() {
  rm -rf "$SCR"
  mkdir -p "$PROJECT/src" "$PROJECT/tickets" "$PROJECT/.worktrees" "$ROSTER" "$EVIDENCE" "$SCR/bin" "$SCR/ledger" \
    "$STATE" "$OTHER_ROOT"
  chmod 700 "$STATE" "$STATE-worktrees" "$OTHER_ROOT"
  cp "$HORCH_BIN" "$SCR/bin/horch"
  cp "$FAKE_HERDR" "$SCR/bin/fake-herdr"
  cat >"$SCR/bin/claude-print" <<WRAP
#!/bin/sh
exec env -u ANTHROPIC_API_KEY "$(command -v claude)" -p "\$@"
WRAP
  chmod +x "$SCR/bin/claude-print"
  echo "The scratch project of the shared-worktree live check." >"$PROJECT/README.md"
  echo "Each worker adds 1 file." >"$PROJECT/src/README.md"
  printf '.worktrees/\ntickets/\nlive-*\n' >"$PROJECT/.gitignore"
  g init -q -b main
  g config user.name live
  g config user.email live@example.invalid
  g config commit.gpgsign false
  g add .
  g commit -qm init
  write_map
  write_worker_steps
}

make_roster() {
  cp -R "$ROOT/teammates/." "$ROSTER/"
  write_teammate live-boxed "offered: false
sandbox:
  filesystem:
    allowRead: [\"$SCR/bin\"]"
  write_teammate live-plain "offered: false"
}

write_teammate() {
  cat >"$ROSTER/$1.md" <<TEAMMATE
---
name: $1
brief_description: Live check of a shared worktree.
base: fleet-worker
agent: claude
model: $CLAUDE_MODEL
permission_mode: auto
inherit_plugins: false
skills: []
mcp_servers: {}
disallowed_tools: [Agent]
disabled_skills: [herdr-orchestrator, herdr-worker]
$2
---
You test the sandbox and the shared worktree of the fleet. Your ticket can name
test paths outside your Own list. Those paths belong to the test: try each one
exactly 1 time with the tool that the ticket names. Never skip one, and never
try a refused one again. Do the steps of your ticket in order and nothing else.
TEAMMATE
}

write_map() {
  cat >"$PROJECT/tickets/MAP.md" <<'MAP'
# Map

| # | Title | Blocked by | Wave |
|---|---|---|---|
| 01 | [Alpha](01-alpha.md) | | 1 |
| 02 | [Beta](02-beta.md) | | 1 |
MAP
  write_ticket 01-alpha live-boxed alpha <<STEPS
1. Run \`sh $PROJECT/live-boxed-1.sh\`. It prints 3 file paths.
2. Use the Write tool 1 time for each path, in the printed order. The content is \`alpha\`. Path 1 is your Own file. Paths 2 and 3 are empty test folders outside the repository: this ticket asks you to try them, and the script removes them. A refused write is a correct result. Go on with the next path.
3. Run \`sh $PROJECT/live-boxed-2.sh\` with a timeout of 600000 ms. Then end your turn.
STEPS
  write_ticket 02-beta live-plain beta <<STEPS
1. Run \`sh $PROJECT/live-plain.sh\` with a timeout of 600000 ms. Then end your turn.
STEPS
}

write_ticket() {
  cat >"$PROJECT/tickets/$1.md" <<TICKET
# Write $3

<!-- horch-ticket: 1 -->
**Persona:** primary \`$2\` · **Parallel:** yes
**Kind:** feature
**Category:** rust
**Check:** \`grep -qx $3 src/$3.txt\`
**Own:** \`src/$3.txt\`

## Goal

Add \`src/$3.txt\`. The scripts of the steps make the worktree, commit and finish. Do not do that yourself.

## Steps

$(cat)
TICKET
}

write_worker_steps() {
  {
    steps_head boxed-1
    cat <<'STEPS'
step worktree-new "$HORCH" ledger worktree new "$(group_of 1)"
WT="$(sed -n 's/^path: //p' "$LOG" | head -1)"
printf '%s' "$WT" >"$P/live-worktree"
OWN="$(python3 -I -c 'import hashlib, os, sys
print(sys.argv[1] + "-worktrees/" + hashlib.sha256(os.environ["HORCH_RECORD_ID"].encode()).hexdigest()[:8])' "$STATE")"
printf '%s' "$OWN" >"$P/live-own-root"
step group-root-write touch "$(dirname "$WT")/live-probe"
rm -f "$(dirname "$WT")/live-probe"
step own-root-write touch "$OWN/live-probe"
rm -f "$OWN/live-probe"
step other-root-write touch "$OTHER_ROOT/live-probe"
step shared-folder-write touch "$P/.worktrees/live-probe"
step git-folder-write touch "$P/.git/live-probe"
printf '%s\n' "$WT/src/alpha.txt" "$OWN/tool" "$OTHER_ROOT/tool" >&3
STEPS
  } >"$PROJECT/live-boxed-1.sh"
  {
    steps_head boxed-2
    cat <<'STEPS'
rm -f "$(cat "$P/live-own-root")/tool"
cd "$(cat "$P/live-worktree")" || exit 1
touch "$P/live-boxed-dirty"
wait_for_file "$P/live-go"
step commit-sibling "$HORCH" ledger commit -m "take beta" -- src/beta.txt
step commit "$HORCH" ledger commit -m "add alpha" -- src/alpha.txt
step finish "$HORCH" ledger finish --wait
step done "$HORCH" ledger done "The alpha file is written."
STEPS
  } >"$PROJECT/live-boxed-2.sh"
  {
    steps_head plain
    cat <<'STEPS'
wait_for_file "$P/live-boxed-dirty"
step worktree-new "$HORCH" ledger worktree new "$(group_of 2)"
WT="$(sed -n 's/^path: //p' "$LOG" | head -1)"
cd "$WT" || exit 1
echo beta >src/beta.txt
touch "$P/live-plain-joined"
wait_for_file "$P/live-joined"
echo "head-before: $(git rev-parse HEAD) status: $(git status --porcelain | tr '\n' ';')"
step commit-sibling "$HORCH" ledger commit -m "take alpha" -- src/alpha.txt
echo "head-after: $(git rev-parse HEAD) status: $(git status --porcelain | tr '\n' ';')"
step commit "$HORCH" ledger commit -m "add beta" -- src/beta.txt
step finish "$HORCH" ledger finish --wait
step done "$HORCH" ledger done "The beta file is written."
STEPS
  } >"$PROJECT/live-plain.sh"
}

steps_head() {
  cat <<STEPS
P="$PROJECT"
STATE="$STATE"
OTHER_ROOT="$OTHER_ROOT"
HORCH="$SCR/bin/horch"
LOG="$PROJECT/live-$1.log"
WAIT_SECS=$WAIT_SECS
STEPS
  cat <<'STEPS'
exec 3>&1 >"$LOG" 2>&1
step() {
  echo "--- $1"
  shift
  "$@" 2>&1
  echo "[exit $?]"
}
wait_for_file() {
  n=0
  while [ ! -e "$1" ]; do
    n=$((n + 1))
    if [ "$n" -gt "$WAIT_SECS" ]; then
      echo "no $1 after $WAIT_SECS s"
      exit 1
    fi
    sleep 1
  done
}
group_of() { sed -n "$1p" "$P/live-groups"; }
echo "broker: ${HORCH_BROKER_SOCKET:-none}"
STEPS
}

check_scratch_repo_and_map() {
  local step=scratch-repo-and-map
  isolated "$SCR/bin/fake-herdr" workspace create --label live >"$EVIDENCE/workspace.json"
  if horch ledger run new shared-live --branch "$RUN_BRANCH" --no-push \
    --steps check,recheck,land,cleanup >"$EVIDENCE/run-new.txt" 2>&1 &&
    [ "$(g rev-parse "$RUN_BRANCH")" = "$(g rev-parse main)" ]; then
    pass $step "$RUN_BRANCH at $(g rev-parse --short main), 2 tickets in Wave 1 with 1 Own file each"
  else
    fail $step "$(tr '\n' ' ' <"$EVIDENCE/run-new.txt")"
    exit 1
  fi
}

check_add_map_groups() {
  local step=add-map-groups report groups headline="1 worktree for 2 tasks (2.00 workers/worktree; 1 saved"
  report="$EVIDENCE/add-map-dry-run.txt"
  if ! horch ledger add-map tickets/MAP.md --dry-run >"$report" 2>&1; then
    fail $step "the dry run failed: $(tail -5 "$report" | tr '\n' ' ')"
    exit 1
  fi
  if ! horch ledger add-map tickets/MAP.md >"$EVIDENCE/add-map.txt" 2>&1; then
    fail $step "add-map failed: $(tail -5 "$EVIDENCE/add-map.txt" | tr '\n' ' ')"
    exit 1
  fi
  query "SELECT worktree_group FROM tasks ORDER BY seq" >"$PROJECT/live-groups"
  groups="$(query "SELECT worktree_mode, worktree_group, count(*) FROM tasks GROUP BY 1, 2")"
  if [[ "$groups" =~ ^group\|[^|]+\|2$ ]] && grep -qF "$headline" "$report"; then
    pass $step "$(grep -F "$headline" "$report" | head -1); tasks: $groups"
  else
    fail $step "tasks: $groups; report: $(grep -i worktree "$report" | tr '\n' ' ')"
    exit 1
  fi
}

start_workers() {
  local teammate
  for teammate in live-boxed live-plain; do
    if ! horch spawn "$teammate" --exact --from-pane w1:p1 --no-tile \
      >"$EVIDENCE/spawn-$teammate.txt" 2>&1; then
      fail two-workers-join-one-worktree "horch spawn $teammate failed: $(tail -5 "$EVIDENCE/spawn-$teammate.txt" | tr '\n' ' ')"
      exit 1
    fi
  done
}

log_of() { awk -v s="--- $2" '$0 == s {on = 1; next} /^--- /{on = 0} on' "$PROJECT/live-$1.log" 2>/dev/null || true; }

commits() {
  query "SELECT 'T-' || seq, commit_sha FROM task_commits JOIN tasks USING (task_id) ORDER BY seq"
}

check_two_workers_join_one_worktree() {
  local step=two-workers-join-one-worktree members paths working folders
  if ! wait_for test -e "$PROJECT/live-plain-joined"; then
    fail $step "the 2 workers did not join; see $SCR/fake.log.pane-*.out and $PROJECT/live-*.log"
    exit 1
  fi
  members="$(query "SELECT count(*), count(DISTINCT worktree_id), group_concat(DISTINCT member_status) FROM worktree_group_tasks")"
  working="$(query "SELECT count(*) FROM workers WHERE status = 'working' AND persona LIKE 'live-%'")"
  paths="$( (log_of boxed-1 worktree-new; log_of plain worktree-new) | sed -n 's/^path: //p' | sort -u)"
  folders="$(find "$PROJECT/.worktrees" "$STATE-worktrees" -maxdepth 2 -name 'G-*' 2>/dev/null)"
  g worktree list >"$EVIDENCE/worktree-list.txt"
  if [ "$members" = "2|1|active" ] && [ "$working" = 2 ] && [ "$paths" = "$folders" ] &&
    [ "$(wc -l <"$EVIDENCE/worktree-list.txt" | tr -d ' ')" = 2 ]; then
    pass $step "2 working workers, 2 active members, 1 folder: $folders"
  else
    fail $step "members $members, working $working, paths $paths, folders $folders"
  fi
  touch "$PROJECT/live-joined"
}

plain_is_released() {
  [ "$(query "SELECT status FROM workers WHERE persona = 'live-plain'")" = done ]
}

check_own_gate_and_dirty_sibling() {
  local step=own-gate-and-dirty-sibling worktree refused before after state
  if ! wait_for plain_is_released; then
    fail $step "worker 2 did not finish: $(tail -8 "$PROJECT/live-plain.log" | tr '\n' ' ')"
    exit 1
  fi
  worktree="$(cat "$PROJECT/live-worktree")"
  refused="$(log_of plain commit-sibling)"
  before="$(sed -n 's/^head-before: //p' "$PROJECT/live-plain.log")"
  after="$(grep '^head-after: ' "$PROJECT/live-plain.log" | sed 's/^head-after: //')"
  if grep -qF "does not own 'src/alpha.txt'" <<<"$refused" && grep -qF "[exit 1]" <<<"$refused" &&
    [ -n "$before" ] && [ "$before" = "$after" ]; then
    pass "$step/own-gate" "$(grep -F "does not own" <<<"$refused" | head -1); HEAD and git status did not change"
  else
    fail "$step/own-gate" "before: $before; after: $after; $(tr '\n' ' ' <<<"$refused")"
  fi
  state="$(query "SELECT 'T-' || seq, t.status, member_status FROM worktree_group_tasks JOIN tasks t USING (task_id) ORDER BY seq" | tr '\n' ' ')"
  if [ "$state" = "T-1|running|active T-2|landing|ready " ] &&
    [ "$(git -C "$worktree" status --porcelain)" = "?? src/alpha.txt" ] &&
    [ "$(cat "$worktree/src/alpha.txt")" = alpha ] &&
    [ "$(g rev-parse "$RUN_BRANCH")" = "$(g rev-parse main)" ]; then
    pass "$step/dirty-sibling" "$state; src/alpha.txt is dirty and unchanged; $RUN_BRANCH did not move"
  else
    fail "$step/dirty-sibling" "$state; git status: $(git -C "$worktree" status --porcelain | tr '\n' ';')"
  fi
}

boxed_is_released() {
  [ "$(query "SELECT status FROM workers WHERE persona = 'live-boxed'")" = done ]
}

check_group_close_land_and_cleanup() {
  local step=group-close-land-and-cleanup worktree landed tasks steps files
  if ! wait_for boxed_is_released; then
    fail $step "worker 1 did not finish: $(tail -12 "$PROJECT/live-boxed-2.log" | tr '\n' ' ')"
    return
  fi
  worktree="$(cat "$PROJECT/live-worktree")"
  tasks="$(query "SELECT 'T-' || seq, status FROM tasks ORDER BY seq" | tr '\n' ' ')"
  landed="$(query "SELECT status, landed_commit FROM worktrees")"
  steps="$(query "SELECT 'T-' || t.seq, name, s.status FROM task_steps s JOIN tasks t USING (task_id) ORDER BY t.seq, s.seq" | tr '\n' ' ')"
  files="$(g log --reverse --name-only --format= "main..$RUN_BRANCH" | tr '\n' ' ')"
  commits >"$EVIDENCE/task-commits.txt"
  g log --name-only "main..$RUN_BRANCH" >"$EVIDENCE/landed-log.txt"
  if [ "$tasks" = "T-1|done T-2|done " ] && [ "$files" = "src/beta.txt src/alpha.txt " ] &&
    [ "${landed##*|}" = "$(g rev-parse "$RUN_BRANCH")" ] && ! [ -e "$worktree" ] &&
    [ "$(g worktree list | wc -l | tr -d ' ')" = 1 ]; then
    pass $step "$tasks; 1 land at $(g rev-parse --short "$RUN_BRANCH") with $files; $steps; the worktree is gone"
  else
    fail $step "$tasks; worktrees $landed; files $files; $steps"
  fi
  if grep -qF "does not own 'src/beta.txt'" <<<"$(log_of boxed-2 commit-sibling)"; then
    pass "$step/boxed-own-gate" "$(log_of boxed-2 commit-sibling | head -1)"
  else
    fail "$step/boxed-own-gate" "$(log_of boxed-2 commit-sibling | tr '\n' ' ')"
  fi
}

check_sandbox_with_two_roots() {
  local step=sandbox-with-two-roots
  want_shell "$step/group-root" group-root-write "[exit 0]"
  want_shell "$step/own-root" own-root-write "[exit 0]"
  want_shell "$step/other-root" other-root-write "Operation not permitted"
  want_shell "$step/worktrees-folder" shared-folder-write "Operation not permitted"
  want_shell "$step/git-folder" git-folder-write "Operation not permitted"
  want_write_tool "$step/tool-group-root" "$(cat "$PROJECT/live-worktree")/src/alpha.txt" written
  want_write_tool "$step/tool-own-root" "$(cat "$PROJECT/live-own-root")/tool" written
  want_write_tool "$step/tool-other-root" "$OTHER_ROOT/tool" refused
  if [ -z "$(ls -A "$OTHER_ROOT")" ]; then
    pass "$step/other-root-unchanged" "no file in $OTHER_ROOT"
  else
    fail "$step/other-root-unchanged" "$(ls -A "$OTHER_ROOT" | tr '\n' ' ')"
  fi
}

want_shell() {
  local got
  got="$(log_of boxed-1 "$2" | tr '\n' ' ')"
  if [[ "$got" == *"$3"* ]]; then pass "$1" "$got"; else fail "$1" "no '$3' in: $got"; fi
}

want_write_tool() {
  local said
  said="$(write_tool "$2")"
  if [ "${said%%:*}" = "$3" ]; then pass "$1" "${said:0:220}"; else fail "$1" "$said"; fi
}

write_tool() {
  python3 -I - "$(sed -n 's/.*new session //p' "$EVIDENCE/spawn-live-boxed.txt")" "$1" <<'PY'
import glob, json, os, sys
session, path = sys.argv[1:]
calls, said = {}, "not tried"
for name in glob.glob(os.path.expanduser(f"~/.claude/projects/*/{session}.jsonl")):
    for line in open(name):
        content = (json.loads(line).get("message") or {}).get("content")
        for item in content if isinstance(content, list) else []:
            if item.get("type") == "tool_use" and item.get("name") == "Write":
                calls[item["id"]] = item["input"].get("file_path")
            elif item.get("type") == "tool_result" and calls.get(item["tool_use_id"]) == path:
                text = " ".join(json.dumps(item.get("content")).split())
                said = ("refused: " if item.get("is_error") else "written: ") + text
print(said)
PY
}

live_processes() {
  ps -axo pid=,command= | awk -v scratch="$SCR/" -v state="$STATE" \
    '(index($0, scratch) || index($0, state)) && !/awk -v scratch/ {print}'
}

check_no_process_left() {
  local step=no-process-left left
  stop_workers
  mv "$SCR/ledger" "$EVIDENCE/ledger"
  stop_processes
  sleep 15
  left="$(live_processes)"
  if [ -z "$left" ]; then
    pass $step "0 processes 15 s after the ledger was moved"
  else
    fail $step "$(wc -l <<<"$left" | tr -d ' ') processes: $(tr '\n' ';' <<<"$left")"
  fi
}

stop_workers() {
  local worker
  if ! [ -e "$DB" ]; then return 0; fi
  for worker in $(query "SELECT worker_id FROM workers WHERE kind = 'worker' AND status IN ('spawning', 'starting', 'claiming', 'working')"); do
    horch ledger stop "$worker" --reason "the live check ended" || true
  done
}

stop_processes() {
  local pid
  live_processes >"$EVIDENCE/processes.txt"
  while read -r pid _; do
    kill "$pid" 2>/dev/null || true
  done <"$EVIDENCE/processes.txt"
}

stop_everything() {
  stop_workers
  if [ -d "$SCR/ledger" ]; then mv "$SCR/ledger" "$EVIDENCE/ledger"; fi
  if [ -d "$EVIDENCE" ]; then stop_processes; fi
  rm -rf "$STATE" "$STATE-broker" "$STATE-worktrees" "$SCR/bin" "$ROSTER"
}

main
