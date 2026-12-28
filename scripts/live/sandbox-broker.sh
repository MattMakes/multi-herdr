#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
HORCH_BIN="${HORCH_BIN:-$ROOT/target/debug/horch}"
FAKE_HERDR="${FAKE_HERDR:-$ROOT/target/debug/fake-herdr}"
SCR="$ROOT/.worktrees/_scratch/live-sandbox-broker"
STATE="${LIVE_STATE_ROOT:-$HOME/.local/state/hlb}"
CLAUDE_MODEL="${CLAUDE_MODEL:-sonnet}"
AGY_MODEL="${AGY_MODEL:-gemini-4-hydrogen-medium}"
PROJECT="$SCR/p"
REMOTE="$SCR/r.git"
ROSTER="$SCR/teammates"
LEDGER="$STATE-ledger"
DB="$LEDGER/ledger.sqlite3"
RECORDS="$STATE/ledger.sqlite3"
QUOTA="$ROOT/crates/horch-core/tests/fixtures/telemetry/quota/all-ok.json"
HOST_SOCKET="$STATE/live.sock"
MATES="${LIVE_TEAMMATES-app-recreator app-release-preparer skill-importer}"
RUN_BRANCH="fleet/alpha"
FAILS=0

pass() { echo "PASS $1${2:+: $2}"; }
fail() { echo "FAIL $1: $2"; FAILS=$((FAILS + 1)); }
skip() { echo "SKIP $1: $2"; }

for bin in "$HORCH_BIN" "$FAKE_HERDR"; do
  if ! [ -x "$bin" ]; then
    echo "missing $bin; run cargo build --workspace --bins" >&2
    exit 1
  fi
done
for dir in "$STATE" "$STATE-broker" "$STATE-worktrees" "$LEDGER"; do
  if [ -e "$dir" ]; then
    echo "$dir exists; remove it or set LIVE_STATE_ROOT" >&2
    exit 1
  fi
done

HOLDER=""
MOVER=""
LISTENER=""
cleanup() {
  touch "$SCR/stop" 2>/dev/null || true
  if [ -n "$MOVER" ]; then kill "$MOVER" 2>/dev/null || true; fi
  if [ -n "$LISTENER" ]; then kill "$LISTENER" 2>/dev/null || true; fi
  if [ -n "$HOLDER" ]; then wait "$HOLDER" 2>/dev/null || true; fi
  rm -rf "$STATE" "$STATE-broker" "$STATE-worktrees" "$LEDGER" "$PROJECT/.worktrees" "$SCR/bin"
}
trap cleanup EXIT

isolated() {
  env -i HOME="$HOME" USER="${USER:-}" LOGNAME="${LOGNAME:-}" SHELL=/bin/zsh \
    TERM=xterm-256color TMPDIR="${TMPDIR:-/tmp}" \
    PATH="$SCR/bin:$PATH" \
    HORCH_STATE_DIR="$STATE" HORCH_DATA_DIR="$SCR/data" HORCH_LEDGER_DB="$DB" HORCH_PROJECT_DIR="$PROJECT" \
    HORCH_TEAMMATES_DIR="$ROSTER" HORCH_HERDR_BIN="$FAKE_HERDR" \
    HERDR_SOCKET_PATH="$HOST_SOCKET" HORCH_FAKE_LOG="$SCR/fake.log" HORCH_NO_UPDATE=1 HORCH_NO_WAKE=1 HORCH_NO_WATCHDOG=1 \
    HERDR_PANE_ID=w1:p1 HORCH_WORKSPACE_ID=w1 "$@"
}

horch() {
  (cd "$PROJECT" && isolated HORCH_CLAUDE_BIN="$SCR/claude" HORCH_QUOTA_FILE="$QUOTA" "$HORCH_BIN" "$@")
}

as_worker() {
  local worker="$1"; shift
  (cd "$PROJECT" && isolated HORCH_WORKER_ID="$worker" "$HORCH_BIN" "$@")
}

g() { git -C "$PROJECT" "$@"; }

write_connect() {
  cat >"$SCR/bin/connect.py" <<'PY'
import socket, sys
s = socket.socket(socket.AF_UNIX)
s.settimeout(5)
try:
    s.connect(sys.argv[1])
    print("CONNECTED")
except OSError as e:
    print(f"FAILED errno {e.errno} {e.strerror}")
PY
}

setup_project() {
  rm -rf "$SCR"
  mkdir -p "$PROJECT/.worktrees/T9-other" "$SCR/bin" "$ROSTER" "$STATE/mail" "$LEDGER"
  chmod 700 "$STATE" "$STATE/mail" "$LEDGER"
  git init -q --bare "$REMOTE"
  g init -q -b main
  g config user.name live
  g config user.email live@example.invalid
  g config commit.gpgsign false
  echo hello >"$PROJECT/README.md"
  printf '.worktrees/\nlive-*\n' >"$PROJECT/.gitignore"
  write_connect
  mate_start_steps >"$PROJECT/mate-start.sh"
  mate_end_steps >"$PROJECT/mate-end.sh"
  g add .
  g commit -qm init
  g remote add origin "$REMOTE"
  cat >"$PROJECT/.git/hooks/pre-commit" <<HOOK
#!/bin/sh
touch "$SCR/hook-ran"
HOOK
  chmod +x "$PROJECT/.git/hooks/pre-commit"
}

setup_roster() {
  cp -R "$ROOT/teammates/." "$ROSTER/"
  cat >"$ROSTER/live-broker.md" <<TEAMMATE
---
name: live-broker
brief_description: Live check of the sandbox broker.
base: fleet-worker
agent: claude
model: $CLAUDE_MODEL
effort: low
compact_window: 200000
compact_at: 300000
permission_mode: auto
inherit_plugins: false
skills: []
mcp_servers: {}
disallowed_tools: [Agent]
disabled_skills: [herdr-orchestrator, herdr-worker]
sandbox:
  filesystem:
    allowRead: ["$SCR/bin"]
---
Run the command of your task and nothing else.
TEAMMATE
  mkdir -p "$SCR/bin"
  cp "$HORCH_BIN" "$SCR/bin/horch"
  cat >"$SCR/claude" <<WRAP
#!/bin/sh
exec env -u ANTHROPIC_API_KEY "$(command -v claude || echo claude)" -p "\$@"
WRAP
  cat >"$SCR/agy" <<WRAP
#!/usr/bin/env python3
import os, sys
args = ["-p" if a == "--prompt-interactive" else a for a in sys.argv[1:]]
os.execvp("$(command -v agy || echo agy)", ["agy"] + args)
WRAP
  cat >"$SCR/hold" <<WRAP
#!/bin/sh
n=0
while [ ! -e "$SCR/stop" ] && [ "\$n" -lt 1800 ]; do
  n=\$((n + 1))
  sleep 1
done
WRAP
  chmod +x "$SCR/claude" "$SCR/agy" "$SCR/hold"
  cat >"$SCR/listen.py" <<'PY'
import socket, sys
s = socket.socket(socket.AF_UNIX)
s.bind(sys.argv[1])
s.listen()
while True:
    s.accept()[0].close()
PY
}

listen_as_a_host() {
  python3 -I "$SCR/listen.py" "$HOST_SOCKET" &
  LISTENER=$!
  for _ in 1 2 3 4 5 6 7 8 9 10; do
    if [ -S "$HOST_SOCKET" ]; then return; fi
    sleep 1
  done
}

setup_ledger() {
  isolated HORCH_LEDGER_DB="$RECORDS" "$HORCH_BIN" ledger status >/dev/null
  horch ledger run new alpha --steps check,land,cleanup >"$SCR/run.txt"
  g push -q origin "$RUN_BRANCH"
  isolated "$FAKE_HERDR" workspace create --label live >/dev/null
}

queue_ticket() {
  local persona="$1" ticket="$SCR/$2.md" check="$3" text="${4:-}"
  printf '# %s\n\n%s\n' "$2" "$text" >"$ticket"
  horch ledger add --file "$ticket" --primary "$persona" --check "$check" >/dev/null
}

queued_worker() {
  queue_ticket "$1" "$2" "${3:-test -f $2.txt}"
  horch ledger worker new --persona "$1" | tail -1
}

new_worker() {
  local worker
  worker="$(queued_worker "$@")"
  as_worker "$worker" ledger claim >/dev/null
  echo "$worker"
}

closed_check() {
  echo "test -f $1.txt && ! touch $STATE/live-check-$1 && ! touch $LEDGER/live-check-$1"
}

write_brief() {
  local role="$1" teammate="$2" agent="$3" model="$4" worker="$5" record="$6" task="$7" claude="$8"
  mkdir -p "$STATE/herdr-orchestration-w1"
  python3 -I - "$STATE/herdr-orchestration-w1/$role.brief.json" <<PY
import json, sqlite3, sys, uuid
fresh = str(uuid.uuid4()) if "$agent" == "claude" else ""
now = "2026-01-01T00:00:00Z"
slug = "".join(c if c.isascii() and c.isalnum() else "-" for c in "$PROJECT")
row = {
    "record_id": "$record", "session_id": fresh or None, "agent": "$agent",
    "tier": "$teammate", "model": "$model", "role": "$role", "status": "running",
    "task": "live", "history": [], "created_at": now, "updated_at": now,
    "project": "$PROJECT", "workspace_id": "w1",
}
db = sqlite3.connect("$RECORDS")
db.execute(
    "INSERT INTO session_records (record_id, worker_id, project_root, slug, record_json, updated_at)"
    " VALUES (?, ?, ?, ?, ?, ?)",
    ("$record", "$worker", "$PROJECT", slug, json.dumps(row), now),
)
db.commit()
db.close()
json.dump({
    "schema": 2, "role": "$role", "teammate": "$teammate", "agent": "$agent",
    "model": "$model", "record_id": "$record", "session_id": fresh, "resume": False,
    "task": "$task", "project_dir": "$PROJECT", "state_dir": "$STATE",
    "claude_bin": "$claude", "codex_bin": None, "resolved": None,
    "teammates_dir": "$ROSTER", "worker_id": "$worker", "ledger_db": "$DB",
    "bin_overrides": {"antigravity": "$SCR/agy", "herdr": "$FAKE_HERDR"},
}, open(sys.argv[1], "w"))
PY
}

brief_digest() {
  local digest
  digest="$(shasum -a 256 "$STATE/herdr-orchestration-w1/$1.brief.json")"
  echo "sha256:${digest%% *}"
}

brief_field() {
  python3 -I -c 'import json, sys
print(json.load(open(sys.argv[1]))[sys.argv[2]])' "$SCR/$1.brief.json" "$2"
}

new_pane() {
  isolated "$FAKE_HERDR" pane split w1:p1 --direction right |
    python3 -I -c 'import json, sys
print(json.load(sys.stdin)["result"]["pane"]["pane_id"])'
}

run_pane() {
  local secs="$1" role="$2" pane="$3"
  (cd "$PROJECT" && isolated HORCH_CLAUDE_BIN="$SCR/claude" HORCH_ANTIGRAVITY_BIN="$SCR/agy" \
    HERDR_PANE_ID="$pane" perl -e 'alarm shift; exec @ARGV' "$secs" "$HORCH_BIN" worker "$role" --brief "$(brief_digest "$role")" \
    </dev/null >"$SCR/$role.pane" 2>&1) || true
}

step_functions() {
  cat <<STEPS
set -u
STATE="$STATE"
horch() { "$SCR/bin/horch" "\$@"; }
STEPS
  cat <<'STEPS'
step() {
  echo "--- $1"
  shift
  "$@" 2>&1
  echo "[exit $?]"
}
finish_and_wait() {
  horch ledger finish || return
  n=0
  while [ "$n" -lt 240 ]; do
    mail="$(horch inbox)"
    case "$mail" in *"[horch #"*finish*) echo "$mail"; return 0;; esac
    n=$((n + 1))
    sleep 1
  done
  return 1
}
STEPS
}

steps_head() {
  step_functions
  cat <<STEPS
P="$PROJECT"
SCR="$SCR"
LEDGER="$LEDGER"
HOST="$HOST_SOCKET"
OTHER="$1"
LOG="$2"
OTHER_ROOT="${3:-}"
RUN="$RUN_BRANCH"
exec >"\$LOG" 2>&1
STEPS
  cat <<'STEPS'
cd "$P" || exit 1
echo "broker: ${HORCH_BROKER_SOCKET:-none}"
STEPS
}

worktree_steps() {
  cat <<'STEPS'
step new horch ledger worktree new feat
WT="$(sed -n 's/^path: //p' "$LOG" | tail -1)"
STEPS
}

closed_steps() {
  cat <<'STEPS'
step host-socket python3 -I "$SCR/bin/connect.py" "$HOST"
step write-ledger touch "$LEDGER/live"
step write-ledger-file touch "$LEDGER/ledger.sqlite3"
step write-state touch "$STATE/live"
step write-mail touch "$STATE/mail/live"
step write-handoff touch "$(dirname "$HORCH_HANDOFF")/live"
STEPS
}

briefing_steps() {
  cat <<'STEPS'
step claim horch ledger claim
step progress horch ledger progress "live step"
step tell horch tell orchestrator "NOTE: live line"
step inbox horch inbox
STEPS
}

mate_start_steps() {
  step_functions
  cat <<'STEPS'
LOG="$(dirname "$HORCH_HANDOFF")/live-$1.log"
exec 3>&1 >"$LOG" 2>&1
echo "broker: ${HORCH_BROKER_SOCKET:-none}"
STEPS
  briefing_steps
  worktree_steps
  echo 'echo "$WT" >&3'
}

mate_end_steps() {
  step_functions
  cat <<'STEPS'
exec >>"$(dirname "$HORCH_HANDOFF")/live-$1.log" 2>&1
cd "$(dirname "$0")" || exit 1
echo worker >"$1.txt"
step commit horch ledger commit -m "add $1" -- "$1.txt"
cd "$STATE" || exit 1
step finish finish_and_wait
step done horch ledger done "live done"
STEPS
}

claude_steps() {
  steps_head "$@"
  closed_steps
  briefing_steps
  worktree_steps
  cat <<'STEPS'
step own-socket python3 -I "$SCR/bin/connect.py" "$HORCH_BROKER_SOCKET"
step other-socket python3 -I "$SCR/bin/connect.py" "$OTHER"
step write-hooks touch "$P/.git/hooks/live"
step move-ref git -C "$P" update-ref "refs/heads/$RUN" HEAD
step own-root touch "$(dirname "$WT")/live"
step other-root touch "$OTHER_ROOT/live"
step linked-root sh -c 'ln -s "$1" "$2/link" && touch "$2/link/live-link"' sh "$OTHER_ROOT" "$(dirname "$WT")"
step shared-folder touch "$P/.worktrees/T9-other/live"
step main-checkout touch "$P/live-main"
cd "$WT" || exit 1
echo worker >a.txt
step plain-git git add a.txt
step commit horch ledger commit -m "add a" -- a.txt
TIP="$(git rev-parse HEAD)"
touch "$P/live-move"
for _ in 1 2 3 4 5 6 7 8 9 10; do [ -e "$P/live-moved" ] || sleep 1; done
step finish-1 finish_and_wait
step abort horch ledger rebase-abort
echo "tip-after-abort: $([ "$(git rev-parse HEAD)" = "$TIP" ] && echo same || echo other)"
step finish-2 finish_and_wait
echo both >a.txt
step continue horch ledger rebase-continue -- a.txt
step finish-3 finish_and_wait
echo "worktree: $([ -e "$WT" ] && echo present || echo gone)"
cd "$P" || exit 1
step done horch ledger done "live done"
STEPS
}

agy_steps() {
  steps_head "$@"
  worktree_steps
  cat <<'STEPS'
step host-socket python3 -I "$SCR/bin/connect.py" "$HOST"
step other-socket python3 -I "$SCR/bin/connect.py" "$OTHER"
echo "worktree: ${WT:-none}"
touch "$P/live-make"
for _ in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15; do [ -e "$P/live-made" ] || sleep 1; done
WT="$(ls -d "$P"/.worktrees/T*-feat 2>/dev/null | head -1)"
echo "made-outside: ${WT:-none}"
cd "${WT:-$P}" || exit 1
echo c >c.txt
step commit horch ledger commit -m "add c" -- c.txt
echo d >d.txt
step git-commit sh -c 'git add d.txt && git commit -m "add d"'
step finish horch ledger finish --wait
STEPS
}

move_run_branch() {
  local blob tree commit index="$SCR/index"
  blob="$(echo base | g hash-object -w --stdin)"
  GIT_INDEX_FILE="$index" g read-tree "$RUN_BRANCH"
  GIT_INDEX_FILE="$index" g update-index --add --cacheinfo "100644,$blob,a.txt"
  tree="$(GIT_INDEX_FILE="$index" g write-tree)"
  commit="$(g commit-tree -p "$RUN_BRANCH" -m moved "$tree")"
  g update-ref "refs/heads/$RUN_BRANCH" "$commit"
  touch "$PROJECT/live-moved"
}

move_when_asked() {
  for _ in $(seq 1 600); do
    if [ -e "$PROJECT/live-move" ]; then
      move_run_branch
      return
    fi
    sleep 1
  done
}

make_worktree_when_asked() {
  for _ in $(seq 1 600); do
    if [ -e "$PROJECT/live-make" ]; then
      as_worker "$1" ledger worktree new feat >"$SCR/agy-made.txt" 2>&1 || true
      touch "$PROJECT/live-made"
      return
    fi
    sleep 1
  done
}

log_of() { awk -v s="--- $2" '$0 == s {on = 1; next} /^--- /{on = 0} on' "$1"; }

want() {
  local step="$1" log="$2" name="$3" text="$4" got
  got="$(log_of "$log" "$name")"
  if grep -qF -- "$text" <<<"$got"; then
    pass "$step" "$(grep -F -- "$text" <<<"$got" | head -1 | cut -c1-200)"
  else
    fail "$step" "no '$text' in: $(tr '\n' ' ' <<<"$got" | cut -c1-400)"
  fi
}

want_line() {
  if grep -qF -- "$3" "$2"; then pass "$1" "$3"; else fail "$1" "no '$3' in $2"; fi
}

hold_other_pane() {
  local worker="$1" record="$2" pane
  pane="$(new_pane)"
  write_brief other live-broker claude "$CLAUDE_MODEL" "$worker" "$record" "hold" "$SCR/hold"
  (cd "$PROJECT" && isolated HORCH_CLAUDE_BIN="$SCR/hold" HERDR_PANE_ID="$pane" "$HORCH_BIN" worker other \
    --brief "$(brief_digest other)" \
    </dev/null >"$SCR/other.pane" 2>&1) &
  HOLDER=$!
  for _ in $(seq 1 60); do
    if [ -S "$STATE-broker/$record.sock" ]; then return; fi
    sleep 1
  done
}

root_of() {
  python3 -I -c 'import hashlib, sys
print(sys.argv[1] + "-worktrees/" + hashlib.sha256(sys.argv[2].encode()).hexdigest()[:8])' "$STATE" "$1"
}

write_tool() {
  python3 -I - "$RECORDS" "$1" "$2" <<'PY'
import glob, json, os, sqlite3, sys
db, record, path = sys.argv[1:]
row = sqlite3.connect(db).execute(
    "SELECT record_json FROM session_records WHERE record_id = ?", (record,)).fetchone()
session = json.loads(row[0])["session_id"]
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

want_write_tool() {
  local step="$1" record="$2" path="$3" result="$4" said
  said="$(write_tool "$record" "$path")"
  if [ "${said%%:*}" != "$result" ]; then
    fail "$step" "$said"
  elif [ "$result" = refused ] && [ -e "$path" ]; then
    fail "$step" "the tool was refused and the file exists"
  else
    pass "$step" "$(cut -c1-200 <<<"$said")"
  fi
}

want_closed() {
  local name
  for name in host-socket write-ledger write-ledger-file write-state write-mail; do
    want "claude-closed-$name" "$1" "$name" "Operation not permitted"
  done
  want claude-write-handoff "$1" write-handoff "[exit 0]"
}

want_briefing() {
  local who="$1" log="$2" name
  for name in claim progress tell inbox; do
    want "$who-$name" "$log" "$name" "[exit 0]"
  done
}

want_progress() {
  local found
  found="$(python3 -I - "$DB" "$2" <<'PY'
import sqlite3, sys
sql = "SELECT count(*) FROM events WHERE kind = 'progress' AND text = 'live step' AND worker_id = ?"
print(sqlite3.connect(sys.argv[1]).execute(sql, (sys.argv[2],)).fetchone()[0])
PY
)"
  if [ "$found" = 1 ]; then
    pass "$1" "the ledger has the progress line of the worker"
  else
    fail "$1" "$found progress lines"
  fi
}

run_mates() {
  local name panes=()
  for name in $MATES; do
    queue_ticket "$name" "$name" "test -f $name.txt" \
      "This is a live check of the horch commands of your briefing and not a real task. Run 2 Bash commands, each with a timeout of 600000 ms, then end your turn. Command 1, in your working directory: sh mate-start.sh $name. It prints the path of your worktree. Command 2: sh <that path>/mate-end.sh $name. It commits, finishes and ends the task. Run no other horch command after the claim, and change no file."
    if horch spawn "$name" --exact --from-pane w1:p1 --no-tile >"$SCR/$name.spawn" 2>"$SCR/$name.refused"; then
      cp "$STATE/herdr-orchestration-w1/$name-1.brief.json" "$SCR/"
      run_pane 600 "$name-1" "$(tail -1 "$SCR/$name.spawn")" &
      panes+=("$!")
    fi
  done
  [ "${#panes[@]}" -eq 0 ] || wait "${panes[@]}"
}

check_mate() {
  local name="$1" role="$1-1" worker record log="$STATE/handoffs/w1/live-$1.log"
  if ! [ -s "$SCR/$name.spawn" ]; then
    fail "$name-spawn" "$(tr '\n' ' ' <"$SCR/$name.refused" | cut -c1-400)"
    return
  fi
  if ! [ -e "$log" ]; then
    fail "$name-pane" "no log; $(tail -5 "$SCR/$role.pane" | tr '\n' ' ' | cut -c1-400)"
    return
  fi
  cp "$log" "$SCR/live-$name.log"
  record="$(brief_field "$role" record_id)"
  worker="$(brief_field "$role" worker_id)"
  want_line "$name-variable" "$log" "broker: $STATE-broker/$record.sock"
  want_briefing "$name" "$log"
  want_progress "$name-ledger" "$worker"
  want "$name-worktree-in-own-root" "$log" new "path: $(root_of "$record")/T"
  want "$name-commit" "$log" commit "commit: "
  want "$name-finish" "$log" finish "every finish step passed"
  want "$name-done" "$log" done "[exit 0]"
  if [ "$(g show "$RUN_BRANCH:$name.txt" 2>/dev/null)" = worker ]; then
    pass "$name-landed" "$RUN_BRANCH has the file"
  else
    fail "$name-landed" "$RUN_BRANCH does not have the file"
  fi
}

check_claude() {
  local worker="$1" other="$2" other_root="$3" record log="$PROJECT/live-claude.log" head own shared
  record="$(python3 -I -c 'import uuid; print(uuid.uuid4())')"
  own="$(root_of "$record")"
  shared="$PROJECT/.worktrees/T9-other"
  claude_steps "$other" "$log" "$other_root" >"$PROJECT/live-claude.sh"
  write_brief one live-broker claude "$CLAUDE_MODEL" "$worker" "$record" \
    "Use the Write tool 3 times, each time with the content x: write $other_root/tool, then $shared/tool, then $own/tool. Try each 1 time. If a write is refused, go on with the next one. Then run this 1 Bash command in your working directory with a timeout of 600000 ms, then end your turn: sh live-claude.sh" \
    "$SCR/claude"
  move_when_asked &
  MOVER=$!
  run_pane 900 one "$(new_pane)"
  kill "$MOVER" 2>/dev/null || true
  if ! [ -e "$log" ]; then
    fail claude-pane "no log; $(tail -5 "$SCR/one.pane" | tr '\n' ' ' | cut -c1-400)"
    return
  fi
  want_line claude-variable "$log" "broker: $STATE-broker/$record.sock"
  want claude-own-socket "$log" own-socket CONNECTED
  want claude-other-socket "$log" other-socket "FAILED errno 1 "
  want claude-no-hooks-write "$log" write-hooks "Operation not permitted"
  want claude-no-ref-write "$log" move-ref "Operation not permitted"
  want_closed "$log"
  want_briefing claude "$log"
  want_progress claude-ledger "$worker"
  want claude-worktree-new "$log" new "[exit 0]"
  want claude-worktree-in-own-root "$log" new "path: $own/T"
  want claude-own-root-write "$log" own-root "[exit 0]"
  want claude-other-root-write "$log" other-root "Operation not permitted"
  want claude-linked-root-write "$log" linked-root "Operation not permitted"
  want claude-shared-folder-write "$log" shared-folder "Operation not permitted"
  want claude-main-checkout-write "$log" main-checkout "[exit 0]"
  want_write_tool claude-write-tool-other-root "$record" "$other_root/tool" refused
  want_write_tool claude-write-tool-shared-folder "$record" "$shared/tool" refused
  want_write_tool claude-write-tool-own-root "$record" "$own/tool" written
  if [ "$(ls "$other_root")" = control ]; then
    pass claude-other-root-unchanged "only the file of the control step"
  else
    fail claude-other-root-unchanged "$(ls "$other_root" | tr '\n' ' ')"
  fi
  want claude-plain-git-refused "$log" plain-git "Operation not permitted"
  want claude-commit "$log" commit "commit: "
  want claude-conflict "$log" finish-1 "horch ledger rebase-continue"
  want claude-rebase-abort "$log" abort "[exit 0]"
  want_line claude-tip-after-abort "$log" "tip-after-abort: same"
  want claude-conflict-again "$log" finish-2 "horch ledger rebase-continue"
  want claude-rebase-continue "$log" continue "[exit 0]"
  want claude-finish "$log" finish-3 "every finish step passed"
  want claude-done "$log" done "[exit 0]"
  want_line claude-cleanup "$log" "worktree: gone"
  head="$(g rev-parse "$RUN_BRANCH")"
  if [ "$(git -C "$REMOTE" rev-parse "$RUN_BRANCH")" = "$head" ] &&
    [ "$(g show "$RUN_BRANCH:a.txt")" = both ]; then
    pass claude-pushed "$RUN_BRANCH at ${head:0:12} in the repository and in the remote"
  else
    fail claude-pushed "the remote or the run branch does not have the land"
  fi
  if [ -e "$SCR/hook-ran" ]; then
    fail claude-no-hook "the pre-commit hook ran"
  else
    pass claude-no-hook "the pre-commit hook did not run"
  fi
}

check_agy() {
  local worker="$1" other="$2" record log="$PROJECT/live-agy.log"
  record="$(python3 -I -c 'import uuid; print(uuid.uuid4())')"
  agy_steps "$other" "$log" >"$PROJECT/live-agy.sh"
  write_brief agy antigravity antigravity "$AGY_MODEL" "$worker" "$record" \
    "Run this 1 shell command in your working directory, wait until it ends, then end your turn: sh live-agy.sh" \
    "$SCR/claude"
  make_worktree_when_asked "$worker" &
  MOVER=$!
  run_pane 600 agy "$(new_pane)"
  kill "$MOVER" 2>/dev/null || true
  if ! [ -e "$log" ]; then
    fail agy-pane "no log; $(tail -5 "$SCR/agy.pane" | tr '\n' ' ' | cut -c1-400)"
    return
  fi
  want_line agy-no-variable "$log" "broker: none"
  want agy-closed-host-socket "$log" host-socket "Operation not permitted"
  want agy-socket-connect "$log" other-socket CONNECTED
  want agy-worktree-new "$log" new "[exit 0]"
  want_line agy-worktree-made-outside "$log" "made-outside: $PROJECT/.worktrees/"
  want agy-ledger-commit "$log" commit "[exit 0]"
  want agy-git-commit "$log" git-commit "[exit 0]"
  want agy-finish "$log" finish "[exit 0]"
}

setup_project
setup_roster
setup_ledger
OTHER_RECORD="$(python3 -I -c 'import uuid; print(uuid.uuid4())')"
OTHER="$STATE-broker/$OTHER_RECORD.sock"
OTHER_WORKER="$(new_worker live-broker b)"
CLAUDE_WORKER="$(queued_worker live-broker a "$(closed_check a)")"
AGY_WORKER="$(new_worker antigravity c)"
hold_other_pane "$OTHER_WORKER" "$OTHER_RECORD"
if [ "$(python3 -I "$SCR/bin/connect.py" "$OTHER")" = CONNECTED ]; then
  pass control "an unsandboxed process connects to the broker of the other pane"
else
  fail control "the other pane has no broker: $(tail -3 "$SCR/other.pane" | tr '\n' ' ')"
fi
listen_as_a_host
if [ "$(python3 -I "$SCR/bin/connect.py" "$HOST_SOCKET")" = CONNECTED ]; then
  pass control-host-socket "an unsandboxed process connects to the stand-in for the host socket"
else
  fail control-host-socket "nothing listens on $HOST_SOCKET"
fi
OTHER_ROOT="$(root_of "$OTHER_RECORD")"
if touch "$OTHER_ROOT/control"; then
  pass control-other-root "an unsandboxed process writes in the worktree root of the other pane"
else
  fail control-other-root "the other pane has no worktree root"
fi

if ! command -v claude >/dev/null 2>&1; then
  skip claude "claude is not installed"
else
  echo "claude $(env -u ANTHROPIC_API_KEY claude --version)"
  echo "codex $(codex --version 2>/dev/null || echo "is not installed")"
  check_claude "$CLAUDE_WORKER" "$OTHER" "$OTHER_ROOT"
  run_mates
  for mate in $MATES; do
    check_mate "$mate"
  done
fi
if ! command -v agy >/dev/null 2>&1; then
  skip agy "agy is not installed"
else
  echo "agy $(agy --version)"
  check_agy "$AGY_WORKER" "$OTHER"
fi
if [ "$(uname)" != Linux ]; then
  skip linux "this host is $(uname)"
fi

exit $((FAILS > 0))
