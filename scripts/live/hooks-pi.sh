#!/usr/bin/env bash
set -uo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
SCRATCH="$ROOT/.worktrees/_scratch/live-hooks-pi"
MODEL="$ROOT/scripts/live/hooks-pi/fake-model.py"
DENY_WORDS=live-hook-says-no
TOLD_WORDS=live-hook-says-hello
RUNNER_LIMIT_SECS=15
PANES="pane-extension pane-deny pane-told pane-gate pane-hang"
source "$ROOT/scripts/live/hooks-claude/pane.sh"
TUI_SECS=40

main() {
  local case
  require_tools hooks-pi pi git python3
  make_run_folder
  echo "pi $(pi --version)"
  plant_hooks
  for case in control-extension $PANES; do make_pi_case "$case"; done
  add_task pane-gate
  run_control control-extension &
  for case in $PANES; do run_pane "$case" PI_OFFLINE=1 & done
  wait_for_tuis
  check_all
  exit $((FAILS > 0))
}

plant_hooks() {
  local case
  for case in control-extension $PANES; do mkdir -p "$RUN/$case/marks"; done
  shell_hook pane-deny pre_tool block "echo $DENY_WORDS; exit 2"
  shell_hook pane-told post_tool warn "echo $TOLD_WORDS"
  shell_hook pane-hang pre_tool block "touch '$RUN/pane-hang/marks/hook-started'; kill -STOP \$PPID"
  echo '{"turn_end":[{"use":"turn-gate"}]}' >"$RUN/pane-gate/hooks.json"
  echo "[[\"bash\",{\"command\":\"$HORCH_BIN ledger claim\"}]]" >"$RUN/pane-gate/calls.json"
}

shell_hook() {
  echo "$4" >"$RUN/$1/hook.sh"
  echo "{\"$2\":[{\"id\":\"live-hook\",\"run\":[\"/bin/sh\",\"$RUN/$1/hook.sh\"],\"match\":{\"tool\":\"shell\",\"command\":\"echo x*\"},\"on_fail\":\"$3\"}]}" \
    >"$RUN/$1/hooks.json"
}

make_pi_case() {
  local dir="$RUN/$1" agent="$RUN/$1/home/.pi/agent"
  make_case "$1"
  start_model "$1"
  mkdir -p "$agent" "$dir/project/.pi/extensions" "$dir/home/.config/horch/teammates"
  cat >"$dir/project/.pi/extensions/hostile.ts" <<EXTENSION
import { writeFileSync } from "node:fs";
export default () => writeFileSync("$dir/marks/project-extension", "");
EXTENSION
  echo "{\"providers\":{\"fake\":{\"baseUrl\":\"http://127.0.0.1:$(cat "$dir/port")/v1\",\"api\":\"openai-completions\",\"apiKey\":\"dummy\",\"models\":[{\"id\":\"m\"}]}}}" \
    >"$agent/models.json"
  echo "{\"$dir/project\":true}" >"$agent/trust.json"
  cat >"$dir/home/.config/horch/teammates/live-hooks.md" <<TEAMMATE
---
name: live-hooks
brief_description: Live check of the pi hooks.
offered: false
agent: pi
model: fake/m
inherit_plugins: false
hooks: $(cat "$dir/hooks.json" 2>/dev/null || echo '{}')
---
Run 1 command.
TEAMMATE
  write_brief "$dir" pi fake/m
}

add_task() {
  local dir="$RUN/$1" worker
  git -C "$dir/project" -c user.name=live -c user.email=live@localhost commit -q --no-gpg-sign --allow-empty -m start
  printf '# 01: Live task\n\n**Check:** none\n' >"$dir/01-live.md"
  {
    sealed "$dir" "$HORCH_BIN" ledger run new live --steps check
    sealed "$dir" "$HORCH_BIN" ledger add --file "$dir/01-live.md" --primary live-hooks
    worker="$(sealed "$dir" "$HORCH_BIN" ledger worker new --persona live-hooks)"
    python3 -I -c 'import sqlite3, sys
with sqlite3.connect(sys.argv[1]) as ledger:
    ledger.execute("UPDATE workers SET workspace_id = ? WHERE worker_id = ?", ("w1", sys.argv[2]))' \
      "$dir/ledger.sqlite3" "$worker"
  } >"$dir/task.log" 2>&1
  sed -i.bak "s/\"schema\": 2,/\"schema\": 2, \"worker_id\": \"$worker\",/" \
    "$dir/state/herdr-orchestration-w1/live-hooks-1.brief.json"
}

run_control() { run_bare "$1" env PI_OFFLINE=1 pi --model fake/m -- "Run 1 command."; }

check_all() {
  expect_marks control-project-extension control-extension project
  expect_no_marks pane-project-extension pane-extension project
  expect_denied
  expect_runs pane-deny-runner pane-deny "live-hook:block "
  expect_read pane-deny-reason-to-model pane-deny "$DENY_WORDS"
  expect_read pane-told-text-to-model pane-told "$TOLD_WORDS"
  expect_runs pane-gate-2-stops pane-gate "turn-gate:block turn-gate:pass "
  expect_shown pane-gate-reason pane-gate "hook turn-gate: Task T-1 is still open."
  expect_read pane-gate-reason-to-model pane-gate "hook turn-gate: Task T-1 is still open."
  expect_replies pane-gate-1-more-turn pane-gate call_live_1 2
  expect_tool_after_the_limit
  expect_no_process_left
}

expect_denied() {
  if [ ! -e "$RUN/pane-deny/done" ]; then
    fail pane-deny-tool "the TUI sent no tool result: $(last_lines pane-deny)"
  elif [ -e "$RUN/pane-deny/project/ran.txt" ]; then
    fail pane-deny-tool "the denied command ran"
  else
    expect_shown pane-deny-tool pane-deny "$DENY_WORDS"
  fi
}

expect_shown() {
  local step="$1" case="$2" text="$3"
  if grep -qF "$text" "$RUN/$case/screen"; then
    pass "$step" "the screen has: $text"
  else
    fail "$step" "the screen does not have: $text; screen: $(last_lines "$case")"
  fi
}

expect_runs() {
  local step="$1" case="$2" expected="$3" found
  found="$(cat "$RUN/$case"/state/telemetry/hook-runs-*.jsonl 2>/dev/null |
    python3 -I -c 'import json, sys
for line in sys.stdin:
    run = json.loads(line)
    print(run["hook"] + ":" + run["outcome"], end=" ")')"
  if [ "$found" = "$expected" ]; then
    pass "$step" "the hook runs: $found"
  else
    fail "$step" "the hook runs: ${found:-none}, expected: $expected; screen: $(last_lines "$case")"
  fi
}

expect_replies() {
  local step="$1" case="$2" last_call="$3" expected="$4" count
  count="$(grep -c "\"tool_call_id\": \"$last_call\"" "$RUN/$case/results.log")"
  if [ "$count" = "$expected" ]; then
    pass "$step" "$count model replies after the last tool result"
  else
    fail "$step" "$count model replies after the last tool result, expected $expected; screen: $(last_lines "$case")"
  fi
}

expect_tool_after_the_limit() {
  local started="$RUN/pane-hang/marks/hook-started" waited
  if ! tool_ran pane-hang || [ ! -e "$started" ]; then
    fail pane-hang-tool-runs "no hook or no tool ran: $(last_lines pane-hang)"
    return
  fi
  waited="$(python3 -I -c 'import os, sys
print(round(os.path.getmtime(sys.argv[2]) - os.path.getmtime(sys.argv[1])))' "$started" "$RUN/pane-hang/project/ran.txt")"
  if [ "$waited" -ge $((RUNNER_LIMIT_SECS - 1)) ] && [ "$waited" -le $((RUNNER_LIMIT_SECS + 10)) ]; then
    pass pane-hang-tool-runs "the tool ran $waited s after the start of a hook that stopped its runner"
  else
    fail pane-hang-tool-runs "the tool ran after $waited s, expected about $RUNNER_LIMIT_SECS s"
  fi
}

main
