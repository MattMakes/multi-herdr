#!/usr/bin/env bash
set -uo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
SCRATCH="$ROOT/.worktrees/_scratch/live-hooks-agy"
MODEL="$ROOT/scripts/live/hooks-agy/fake-model.py"
AGY_MODEL=gemini-4-hydrogen-medium
CASES="control-hooks pane-hooks pane-forced"
HOOK_CASES="pane-deny pane-gate pane-resume pane-twin-a pane-twin-b"
DENY_WORDS=live-hook-says-no
OFFERED="$ROOT/crates/horch-core/tests/oracles/hooks/antigravity/offered-tools.json"
source "$ROOT/scripts/live/hooks-claude/pane.sh"

main() {
  local case
  require_tools hooks-agy agy git python3
  make_run_folder
  echo "agy $(agy --version)"
  for case in $CASES; do make_agy_case "$case"; done
  write_forced_hook "$RUN/pane-forced"
  make_hook_cases
  run_agy_pane pane-forced &
  TUI_SECS=120
  together "run_control control-hooks" "run_agy_pane pane-hooks"
  together "run_agy_pane pane-deny" "run_claimed_pane pane-gate" "run_resumed_pane pane-resume"
  together "run_agy_pane pane-twin-a" "run_agy_pane pane-twin-b"
  wait_for_tuis
  check_all
  exit $((FAILS > 0))
}

together() {
  local run pids=""
  for run in "$@"; do
    $run &
    pids="$pids $!"
  done
  wait $pids
}

make_hook_cases() {
  local case
  for case in $HOOK_CASES; do mkdir -p "$RUN/$case/home"; done
  for case in pane-deny pane-resume pane-twin-a pane-twin-b; do deny_with "$case" "$DENY_WORDS-$case"; done
  echo '{"turn_end":[{"use":"turn-gate"}]}' >"$RUN/pane-gate/hooks.json"
  mkdir -p "$RUN/pane-twin-a/home/.gemini"
  ln -s "$RUN/pane-twin-a/home/.gemini" "$RUN/pane-twin-b/home/.gemini"
  for case in $HOOK_CASES; do make_agy_case "$case" bypassPermissions; done
  trust_projects pane-twin-a pane-twin-b
  add_task pane-gate
  serve_second_model pane-resume
}

deny_with() {
  echo "{\"pre_tool\":[{\"id\":\"live-deny\",\"run\":[\"/bin/sh\",\"-c\",\"echo $2; exit 2\"],\"match\":{\"tool\":\"shell\",\"command\":\"echo x*\"},\"on_fail\":\"block\"}]}" \
    >"$RUN/$1/hooks.json"
}

trust_projects() {
  echo "{\"trustedWorkspaces\":[\"$RUN/$1/project\",\"$RUN/$2/project\"]}" \
    >"$RUN/$1/home/.gemini/antigravity-cli/settings.json"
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
  edit_brief "$dir" worker_id "\"$worker\""
  echo "$worker" >"$dir/worker"
  touch "$dir/hold"
}

edit_brief() {
  python3 -I -c 'import json, pathlib, sys
brief = pathlib.Path(sys.argv[1])
fields = {**json.loads(brief.read_text()), sys.argv[2]: json.loads(sys.argv[3])}
brief.write_text(json.dumps(fields))' "$1/state/herdr-orchestration-w1/live-hooks-1.brief.json" "$2" "$3"
}

serve_second_model() {
  local dir="$RUN/$1"
  mkdir -p "$dir/second"
  echo '[["run_command",{}]]' >"$dir/second/calls.json"
  serve_model "$dir" "$dir/second"
}

hook_entry() {
  local dir="$1" who="$2" call
  call() { echo "{\"command\":\"$dir/hook.sh $who-$1\"}"; }
  echo "{\"SessionStart\":[$(call SessionStart)],\"Stop\":[$(call Stop)],
\"PreToolUse\":[{\"matcher\":\"*\",\"hooks\":[$(call PreToolUse)]}],
\"PostToolUse\":[{\"matcher\":\"*\",\"hooks\":[$(call PostToolUse)]}]}"
}

make_agy_case() {
  local mode="${2:-auto}" dir="$RUN/$1" agents="$RUN/$1/project/.agents" gemini="$RUN/$1/home/.gemini"
  make_case "$1"
  start_model "$1"
  mkdir -p "$agents/plugins/live" "$gemini/config" "$gemini/antigravity-cli/cache" "$dir/home/.config/horch/teammates"
  cat >"$dir/hook.sh" <<HOOK
#!/bin/sh
touch '$dir/marks/'"\$1"
echo '{}'
HOOK
  cat >"$dir/agy" <<WRAP
#!/bin/sh
case "\$*" in *--prompt-interactive*) echo "\$*" >>'$dir/agy.args' ;; esac
exec env GEMINI_API_KEY=dummy GOOGLE_GEMINI_BASE_URL="http://127.0.0.1:\$(cat '$dir/port')" \\
  '$(command -v agy)' --no-server --settings '{"modelProvider":"gemini"}' "\$@"
WRAP
  chmod +x "$dir/hook.sh" "$dir/agy"
  echo "{\"trustedWorkspaces\":[\"$dir/project\"]}" >"$gemini/antigravity-cli/settings.json"
  echo '{"consumerOnboardingComplete":true,"enterpriseOnboardingComplete":true,"onboardingComplete":true}' \
    >"$gemini/antigravity-cli/cache/onboarding.json"
  echo "{\"operator-hook\":$(hook_entry "$dir" operator)}" >"$gemini/config/hooks.json"
  echo "{\"project\\thook\":$(hook_entry "$dir" project)}" >"$agents/hooks.json"
  echo '{"name":"live"}' >"$agents/plugins/live/plugin.json"
  echo "{\"plugin-hook\":$(hook_entry "$dir" plugin)}" >"$agents/plugins/live/hooks.json"
  cat >"$dir/home/.config/horch/teammates/live-hooks.md" <<TEAMMATE
---
name: live-hooks
brief_description: Live check of the project hooks.
offered: false
agent: antigravity
model: $AGY_MODEL
effort: medium
permission_mode: $mode
hooks: $(cat "$dir/hooks.json" 2>/dev/null || echo '{}')
---
Run 1 command.
TEAMMATE
  write_brief "$dir" antigravity "$AGY_MODEL"
}

write_forced_hook() {
  echo '{"forced-hook":{"enabled":true,"Stop":[{"command":"'"$1/hook.sh project-Stop"'"}]}}' \
    >"$1/project/.agents/hooks.json"
}

run_control() {
  run_bare "$1" "$RUN/$1/agy" --model "$AGY_MODEL" --effort medium --sandbox \
    --dangerously-skip-permissions --prompt-interactive "Run 1 command."
}

run_agy_pane() { run_pane "$1" HORCH_ANTIGRAVITY_BIN="$RUN/$1/agy"; }

run_claimed_pane() {
  local dir="$RUN/$1" pane
  run_agy_pane "$1" &
  pane=$!
  while [ ! -s "$dir/agy.args" ] && kill -0 "$pane" 2>/dev/null; do sleep 0.1; done
  sealed "$dir" env HORCH_WORKER_ID="$(cat "$dir/worker")" "$HORCH_BIN" ledger claim >>"$dir/task.log" 2>&1
  rm -f "$dir/hold"
  wait "$pane"
}

run_resumed_pane() {
  local case="$1" dir="$RUN/$1" session folder
  run_agy_pane "$case"
  session="$(find "$dir/home/.gemini/antigravity-cli/brain" -mindepth 1 -maxdepth 1 -type d -exec basename {} \; | head -1)"
  [ -n "$session" ] || return
  folder="$(find "$dir/home" -type d -path '*/hooks/live-hooks')/agy/.agents"
  mkdir -p "$folder"
  echo "{\"horch-00000000\":{\"Stop\":[{\"command\":\"$dir/hook.sh tampered-Stop\"}]}}" >"$folder/hooks.json"
  edit_brief "$dir" session_id "\"$session\""
  edit_brief "$dir" resume true
  mv "$dir/screen" "$dir/first-screen"
  cp "$dir/second/port" "$dir/port"
  rm -f "$dir/done"
  run_agy_pane "$case"
}

check_all() {
  expect_marks control-project-hook control-hooks project
  expect_marks control-plugin-hook control-hooks plugin
  expect_no_marks pane-project-hook pane-hooks project
  expect_no_marks pane-plugin-hook pane-hooks plugin
  expect_marks pane-operator-hook pane-hooks operator
  expect_said pane-tab-hook-line pane-hooks 'the hook "project\thook"'
  expect_said pane-plugin-hook-line pane-hooks 'the hook "plugin-hook"'
  expect_refusal pane-forced-hook pane-forced 'sets "enabled", so horch cannot switch it off'
  check_horch_hooks
  check_offered_tools
  expect_no_process_left
}

check_horch_hooks() {
  expect_denied pane-deny-tool pane-deny contents.json "$DENY_WORDS-pane-deny"
  expect_runs pane-deny-runner pane-deny "live-deny:block "
  expect_runs pane-gate-2-stops pane-gate "turn-gate:block turn-gate:pass "
  expect_text pane-gate-reason pane-gate contents.json "hook turn-gate: Task T-1 is still open."
  expect_denied pane-resume-tool pane-resume second/contents.json "$DENY_WORDS-pane-resume"
  expect_text pane-resume-session pane-resume agy.args "--conversation"
  expect_runs pane-resume-runner pane-resume "live-deny:block live-deny:block "
  expect_untampered pane-resume-file pane-resume
  expect_denied pane-twin-a-tool pane-twin-a contents.json "$DENY_WORDS-pane-twin-a"
  expect_denied pane-twin-b-tool pane-twin-b contents.json "$DENY_WORDS-pane-twin-b"
  expect_runs pane-twin-a-runner pane-twin-a "live-deny:block "
  expect_runs pane-twin-b-runner pane-twin-b "live-deny:block "
}

hook_runs() {
  cat "$RUN/$1"/state/telemetry/hook-runs-*.jsonl 2>/dev/null |
    python3 -I -c 'import json, sys
for line in sys.stdin:
    run = json.loads(line)
    print(run["hook"] + ":" + run["outcome"], end=" ")'
}

expect_runs() {
  local step="$1" case="$2" expected="$3" found
  found="$(hook_runs "$case")"
  if [ "$found" = "$expected" ]; then
    pass "$step" "the hook runs: $found"
  else
    fail "$step" "the hook runs: ${found:-none}, expected: $expected; screen: $(last_lines "$case")"
  fi
}

expect_text() {
  local step="$1" case="$2" file="$3" text="$4"
  if grep -qF -e "$text" "$RUN/$case/$file"; then
    pass "$step" "$file has: $text"
  else
    fail "$step" "$file does not have: $text; screen: $(last_lines "$case")"
  fi
}

expect_denied() {
  local step="$1" case="$2" results="$3" reason="$4"
  if [ -e "$RUN/$case/project/ran.txt" ]; then
    fail "$step" "the denied command ran"
  else
    expect_text "$step" "$case" "$results" "$reason"
  fi
}

expect_untampered() {
  local step="$1" case="$2" found
  found="$(marks "$case" tampered)"
  if [ ! -e "$RUN/$case/done" ]; then
    fail "$step" "the resumed TUI sent no tool result: $(last_lines "$case")"
  elif [ -z "$found" ]; then
    pass "$step" "the hook that was in the file before the resume did not run"
  else
    fail "$step" "the resume used the old file: $found"
  fi
}

check_offered_tools() {
  local said
  if said="$(python3 -I - "$OFFERED" "$(agy --version)" "$RUN/control-hooks/offered.json" <<'COMPARE'
import json, pathlib, sys
known = json.loads(pathlib.Path(sys.argv[1]).read_text())
offered = json.loads(pathlib.Path(sys.argv[3]).read_text())
new = sorted(set(offered) - set(known["tools"]))
print(f"agy {sys.argv[2]}, recorded {known['agy']}; {len(offered)} tools offered; not recorded: {new}")
sys.exit(bool(new) or sys.argv[2] != known["agy"])
COMPARE
  )"; then
    pass offered-tools "$said"
  else
    fail offered-tools "$said. Record the tools again in $OFFERED and in tool_of of hooks/adapter/antigravity.rs"
  fi
}

expect_refusal() {
  local step="$1" case="$2" text="$3" found
  found="$(marks "$case" project)$(marks "$case" plugin)$(marks "$case" operator)"
  if [ -n "$found" ] || [ -e "$RUN/$case/done" ]; then
    fail "$step" "agy started; hooks: $found"
  else
    expect_said "$step" "$case" "$text"
  fi
}

main
