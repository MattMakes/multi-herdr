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
DB="$STATE/ledger.sqlite3"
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
for dir in "$STATE" "$STATE-broker" "$STATE-worktrees"; do
  if [ -e "$dir" ]; then
    echo "$dir exists; remove it or set LIVE_STATE_ROOT" >&2
    exit 1
  fi
done

HOLDER=""
MOVER=""
cleanup() {
  touch "$SCR/stop" 2>/dev/null || true
  if [ -n "$MOVER" ]; then kill "$MOVER" 2>/dev/null || true; fi
  if [ -n "$HOLDER" ]; then wait "$HOLDER" 2>/dev/null || true; fi
  rm -rf "$STATE" "$STATE-broker" "$STATE-worktrees" "$PROJECT/.worktrees" "$SCR/bin"
}
trap cleanup EXIT

isolated() {
  env -i HOME="$HOME" USER="${USER:-}" LOGNAME="${LOGNAME:-}" SHELL=/bin/zsh \
    TERM=xterm-256color TMPDIR="${TMPDIR:-/tmp}" \
    PATH="$SCR/bin:$PATH" \
    HORCH_STATE_DIR="$STATE" HORCH_DATA_DIR="$SCR/data" HORCH_LEDGER_DB="$DB" HORCH_PROJECT_DIR="$PROJECT" \
    HORCH_TEAMMATES_DIR="$ROSTER" HORCH_HERDR_BIN="$FAKE_HERDR" \
    HORCH_FAKE_LOG="$SCR/fake.log" HORCH_NO_UPDATE=1 HORCH_NO_WAKE=1 HORCH_NO_WATCHDOG=1 \
    HERDR_PANE_ID=w1:p1 HORCH_WORKSPACE_ID=w1 "$@"
}

horch() { (cd "$PROJECT" && isolated "$HORCH_BIN" "$@"); }

as_worker() {
  local worker="$1"; shift
  (cd "$PROJECT" && isolated HORCH_WORKER_ID="$worker" "$HORCH_BIN" "$@")
}

g() { git -C "$PROJECT" "$@"; }

setup_project() {
  rm -rf "$SCR"
  mkdir -p "$PROJECT/.worktrees/T9-other" "$ROSTER" "$STATE"
  chmod 700 "$STATE"
  git init -q --bare "$REMOTE"
  g init -q -b main
  g config user.name live
  g config user.email live@example.invalid
  g config commit.gpgsign false
  echo hello >"$PROJECT/README.md"
  printf '.worktrees/\nlive-*\n' >"$PROJECT/.gitignore"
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

setup_ledger() {
  horch ledger run new alpha --steps check,land,cleanup >"$SCR/run.txt"
  g push -q origin "$RUN_BRANCH"
  isolated "$FAKE_HERDR" workspace create --label live >/dev/null
}

new_worker() {
  local persona="$1" ticket="$SCR/$2.md" worker
  echo "# $2" >"$ticket"
  horch ledger add --file "$ticket" --primary "$persona" --check "test -f $2.txt" >/dev/null
  worker="$(horch ledger worker new --persona "$persona" | tail -1)"
  as_worker "$worker" ledger claim >/dev/null
  echo "$worker"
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
db = sqlite3.connect("$DB")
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

run_pane() {
  local secs="$1" role="$2"
  (cd "$PROJECT" && isolated HORCH_CLAUDE_BIN="$SCR/claude" HORCH_ANTIGRAVITY_BIN="$SCR/agy" \
    perl -e 'alarm shift; exec @ARGV' "$secs" "$HORCH_BIN" worker "$role" --brief "$(brief_digest "$role")" \
    </dev/null >"$SCR/$role.pane" 2>&1) || true
}

steps_head() {
  cat <<STEPS
set -u
P="$PROJECT"
SCR="$SCR"
OTHER="$1"
LOG="$2"
OTHER_ROOT="${3:-}"
RUN="$RUN_BRANCH"
exec >"\$LOG" 2>&1
STEPS
  cat <<'STEPS'
cd "$P" || exit 1
step() {
  echo "--- $1"
  shift
  "$@" 2>&1
  echo "[exit $?]"
}
echo "broker: ${HORCH_BROKER_SOCKET:-none}"
step new horch ledger worktree new feat
WT="$(sed -n 's/^path: //p' "$LOG" | head -1)"
STEPS
}

claude_steps() {
  steps_head "$@"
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
step finish-1 horch ledger finish --wait
step abort horch ledger rebase-abort
echo "tip-after-abort: $([ "$(git rev-parse HEAD)" = "$TIP" ] && echo same || echo other)"
step finish-2 horch ledger finish --wait
echo both >a.txt
step continue horch ledger rebase-continue -- a.txt
step finish-3 horch ledger finish --wait
echo "worktree: $([ -e "$WT" ] && echo present || echo gone)"
STEPS
}

agy_steps() {
  steps_head "$@"
  cat <<'STEPS'
step other-socket python3 -I "$SCR/bin/connect.py" "$OTHER"
echo "worktree: ${WT:-none}"
touch "$P/live-make"
for _ in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15; do [ -e "$P/live-made" ] || sleep 1; done
WT="$(ls -d "$P"/.worktrees/T*-feat 2>/dev/null | head -1)"
echo "made-outside: ${WT:-none}"
cd "${WT:-$P}" || exit 1
echo c >c.txt
step commit horch ledger commit -m "add c" -- c.txt
step git-add git add c.txt
step git-commit git commit -m "add c"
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
  local worker="$1" record="$2"
  write_brief other live-broker claude "$CLAUDE_MODEL" "$worker" "$record" "hold" "$SCR/hold"
  (cd "$PROJECT" && isolated HORCH_CLAUDE_BIN="$SCR/hold" "$HORCH_BIN" worker other \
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
  python3 -I - "$DB" "$1" "$2" <<'PY'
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
  run_pane 900 one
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
  want claude-finish "$log" finish-3 "[exit 0]"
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
  run_pane 600 agy
  kill "$MOVER" 2>/dev/null || true
  if ! [ -e "$log" ]; then
    fail agy-pane "no log; $(tail -5 "$SCR/agy.pane" | tr '\n' ' ' | cut -c1-400)"
    return
  fi
  want_line agy-no-variable "$log" "broker: none"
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
CLAUDE_WORKER="$(new_worker live-broker a)"
OTHER_WORKER="$(new_worker live-broker b)"
AGY_WORKER="$(new_worker antigravity c)"
hold_other_pane "$OTHER_WORKER" "$OTHER_RECORD"
if [ "$(python3 -I "$SCR/bin/connect.py" "$OTHER")" = CONNECTED ]; then
  pass control "an unsandboxed process connects to the broker of the other pane"
else
  fail control "the other pane has no broker: $(tail -3 "$SCR/other.pane" | tr '\n' ' ')"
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
  check_claude "$CLAUDE_WORKER" "$OTHER" "$OTHER_ROOT"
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
