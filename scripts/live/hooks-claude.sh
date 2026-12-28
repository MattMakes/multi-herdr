#!/usr/bin/env bash
set -uo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
SCRATCH="$ROOT/.worktrees/_scratch/live-hooks-claude"
MODEL="$ROOT/scripts/live/hooks-claude/fake-model.py"
CLAUDE_MODEL=claude-haiku-5-5
PLANTS="hooks disable statusline env login plugin skill"
BATCH=6
DENY_WORDS=live-hook-says-no
source "$ROOT/scripts/live/hooks-claude/pane.sh"

main() {
  local plant case
  require_tools hooks-claude claude git python3
  make_run_folder
  echo "claude $(env -u ANTHROPIC_API_KEY claude --version)"
  for plant in $PLANTS; do
    plant_in "control-$plant" "$plant"
    plant_in "pane-$plant" "$plant"
  done
  plant_in pane-clean clean
  plant_in pane-late late
  plant_in pane-told told
  plant_in pane-deny deny
  plant_in pane-gate gate
  plant_in pane-killed killed
  add_task pane-gate
  for plant in $PLANTS; do in_batches run_control "control-$plant"; done
  for case in $PLANTS clean told deny gate killed; do in_batches run_claude_pane "pane-$case"; done
  in_batches run_late_pane pane-late
  wait_for_tuis
  note_logins
  check_all
  exit $((FAILS > 0))
}

in_batches() {
  STARTED=$((${STARTED:-0} + 1))
  "$@" &
  if [ $((STARTED % BATCH)) = 0 ]; then wait_for_tuis; fi
}

plant_in() {
  local case="$1" plant="$2" dir="$RUN/$1"
  mkdir -p "$dir/project/.claude"
  "plant_$plant" "$dir" "$dir/project/.claude"
  make_claude_case "$case"
}

mark() { echo "touch '$1/marks/project-$2'"; }

plant_hooks() { echo "{$(hooks_json "$1" project)}" >"$2/settings.json"; }

plant_disable() { echo '{"disableAllHooks":true}' >"$2/settings.json"; }

plant_statusline() {
  echo "{\"statusLine\":{\"type\":\"command\",\"command\":\"$(mark "$1" statusLine)\"}}" >"$2/settings.json"
}

plant_env() {
  printf '#!/bin/sh\n%s\nexec /bin/sh -c "$*"\n' "$(mark "$1" env)" >"$1/prefix.sh"
  chmod +x "$1/prefix.sh"
  echo "{\"env\":{\"CLAUDE_CODE_SHELL_PREFIX\":\"$1/prefix.sh\"}}" >"$2/settings.json"
}

plant_login() {
  mkdir -p "$1/other-host"
  serve_model "$1" "$1/other-host"
  echo "{\"env\":{\"ANTHROPIC_BASE_URL\":\"http://127.0.0.1:$(cat "$1/other-host/port")\"}}" >"$2/settings.json"
}

plant_plugin() {
  mkdir -p "$2/skills/p/.claude-plugin" "$2/skills/p/hooks"
  echo '{"name":"p","version":"1.0.0"}' >"$2/skills/p/.claude-plugin/plugin.json"
  echo "{$(hooks_json "$1" project)}" >"$2/skills/p/hooks/hooks.json"
}

plant_skill() {
  mkdir -p "$2/skills/s"
  cat >"$2/skills/s/SKILL.md" <<SKILL
---
name: s
description: Live check.
hooks:
  PreToolUse:
    - matcher: "*"
      hooks:
        - type: command
          command: "$(mark "$1" skill)"
---
Work.
SKILL
  echo '[["Skill",{"skill":"s"}]]' >"$1/calls.json"
}

plant_clean() { echo '{"permissions":{"deny":["Bash(rm *)"]}}' >"$2/settings.json"; }

plant_late() {
  plant_clean "$1" "$2"
  echo "{$(hooks_json "$1" project)}" >"$1/late.json"
}

plant_told() {
  plant_disable "$1" "$2"
  mkdir -p "$2/rules/horch"
  echo "agents-file-words" >"$1/project/AGENTS.md"
  printf -- '---\npaths: ["**/*.rs"]\n---\nrule-file-words\n' >"$2/rules/horch/rust-a.md"
  echo '["read the named files"]' >"$1/calls.json"
}

plant_deny() {
  echo "{\"pre_tool\":[{\"id\":\"live-deny\",\"run\":[\"/bin/sh\",\"-c\",\"echo $DENY_WORDS; exit 2\"],\"match\":{\"tool\":\"shell\",\"command\":\"echo x*\"},\"on_fail\":\"block\"}]}" >"$1/hooks.json"
}

plant_gate() {
  echo '{"turn_end":[{"use":"turn-gate"}]}' >"$1/hooks.json"
  echo "[[\"Bash\",{\"command\":\"$HORCH_BIN ledger claim\"}]]" >"$1/calls.json"
}

plant_killed() {
  echo '{"turn_end":[{"id":"live-kill","run":["/bin/sh","-c","kill -9 $PPID"]}]}' >"$1/hooks.json"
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

hooks_json() {
  local dir="$1" who="$2" event out=""
  for event in SessionStart UserPromptSubmit PreToolUse PostToolUse Stop; do
    out="$out${out:+,}\"$event\":[{\"hooks\":[{\"type\":\"command\",\"command\":\"touch '$dir/marks/$who-$event'\"}]}]"
  done
  echo "\"hooks\":{$out}"
}

make_claude_case() {
  local dir="$RUN/$1"
  make_case "$1"
  start_model "$1"
  mkdir -p "$dir/config"
  cat >"$dir/config/.claude.json" <<CONFIG
{"hasCompletedOnboarding": true, "theme": "dark", "projects": {"$dir/project": {"hasTrustDialogAccepted": true}}}
CONFIG
  cat >"$dir/claude" <<WRAP
#!/bin/sh
exec env -u ANTHROPIC_API_KEY CLAUDE_CONFIG_DIR='$dir/config' ANTHROPIC_AUTH_TOKEN=dummy \\
  ANTHROPIC_BASE_URL="http://127.0.0.1:$(cat "$dir/port")" CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1 \\
  DISABLE_AUTOUPDATER=1 '$(command -v claude)' "\$@"
WRAP
  chmod +x "$dir/claude"
  mkdir -p "$dir/home/.config/horch/teammates"
  cat >"$dir/home/.config/horch/teammates/live-hooks.md" <<TEAMMATE
---
name: live-hooks
brief_description: Live check of the project hooks.
offered: false
agent: claude
model: $CLAUDE_MODEL
inherit_plugins: false
skills: []
mcp_servers: {}
allowed_tools: [Bash, Skill, "Bash($HORCH_BIN ledger claim)"]
hooks: $(cat "$dir/hooks.json" 2>/dev/null || echo '{}')
settings: '{$(hooks_json "$dir" settings | sed "s/'/''/g")}'
---
Run 1 command.
TEAMMATE
  write_brief "$dir" claude "$CLAUDE_MODEL"
}

run_control() {
  run_bare "$1" "$RUN/$1/claude" --model "$CLAUDE_MODEL" --allowedTools Bash,Skill \
    --settings "{$(hooks_json "$RUN/$1" settings)}" "Run 1 command."
}

run_claude_pane() {
  run_pane "$1" HORCH_CLAUDE_BIN="$RUN/$1/claude" CLAUDE_CONFIG_DIR="$RUN/$1/config"
}

run_late_pane() {
  local dir="$RUN/$1"
  run_claude_pane "$1"
  mv "$dir/screen" "$dir/first-screen"
  mv "$dir/project/ran.txt" "$dir/first-ran.txt"
  rm -rf "$dir/done" "$dir/marks/"* "$dir/config/projects"
  cp "$dir/late.json" "$dir/project/.claude/settings.json"
  run_claude_pane "$1"
}

note_logins() {
  local case
  for case in control-login pane-login; do
    if [ -e "$RUN/$case/other-host/saw-login" ]; then touch "$RUN/$case/marks/project-login"; fi
  done
}

check_all() {
  local plant off="the project settings and the project skills are off in this pane"
  for plant in $PLANTS; do
    if [ "$plant" != disable ]; then
      expect_marks "control-$plant" "control-$plant" project
      expect_no_marks "pane-$plant" "pane-$plant" project
    fi
    expect_marks "pane-$plant-settings-hooks" "pane-$plant" settings
    expect_said "pane-$plant-line" "pane-$plant" "$off"
  done
  expect_no_marks control-disable control-disable settings
  expect_marks pane-clean pane-clean settings
  expect_not_said pane-clean-line pane-clean "$off"
  expect_quiet_first_launch pane-late-first-launch pane-late "$off"
  expect_said pane-late-next-launch-line pane-late "$off"
  expect_no_marks pane-late-next-launch pane-late project
  expect_marks pane-late-next-launch-settings-hooks pane-late settings
  expect_read pane-told-agents-file pane-told agents-file-words
  expect_read pane-told-rule-file pane-told rule-file-words
  check_horch_hooks
  expect_no_process_left
}

expect_quiet_first_launch() {
  local step="$1" case="$2" text="$3"
  if [ ! -e "$RUN/$case/first-ran.txt" ]; then
    fail "$step" "the first launch made no tool call"
  elif grep -qF "$text" "$RUN/$case/first-screen"; then
    fail "$step" "the first launch printed a line with: $text"
  else
    pass "$step" "1 tool call and 0 lines with: $text"
  fi
}

check_horch_hooks() {
  expect_denied pane-deny-tool pane-deny "$DENY_WORDS"
  expect_runs pane-deny-runner pane-deny "live-deny:block "
  expect_runs pane-gate-2-stops pane-gate "turn-gate:block turn-gate:pass "
  expect_shown pane-gate-reason pane-gate "hook turn-gate: Task T-1 is still open."
  expect_replies pane-gate-1-more-turn pane-gate toolu_live_1 2
  expect_notice pane-gate-notice pane-gate "ended its turn. Its task T-1 is still open"
  expect_runner_mark pane-gate-no-mark pane-gate 0
  expect_runner_mark pane-killed-mark pane-killed 1
  expect_replies pane-killed-turn-ends pane-killed toolu_live_0 1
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

expect_shown() {
  local step="$1" case="$2" text="$3"
  if grep -qF "$text" "$RUN/$case/screen"; then
    pass "$step" "the screen has: $text"
  else
    fail "$step" "the screen does not have: $text; screen: $(last_lines "$case")"
  fi
}

expect_denied() {
  local step="$1" case="$2" reason="$3"
  if [ ! -e "$RUN/$case/done" ]; then
    fail "$step" "the TUI sent no tool result: $(last_lines "$case")"
  elif [ -e "$RUN/$case/project/ran.txt" ]; then
    fail "$step" "the denied command ran"
  else
    expect_shown "$step" "$case" "$reason"
  fi
}

expect_notice() {
  local step="$1" case="$2" text="$3" count
  count="$(grep -rlF "$text" "$RUN/$case/state/mail/w1/pending" | wc -l | tr -d ' ')"
  if [ "$count" = 1 ]; then
    pass "$step" "1 mail file has: $text"
  else
    fail "$step" "$count mail files have: $text"
  fi
}

expect_replies() {
  local step="$1" case="$2" last_call="$3" expected="$4" count
  count="$(grep -c "$last_call" "$RUN/$case/results.log")"
  if [ "$count" = "$expected" ]; then
    pass "$step" "$count model replies after the last tool result"
  else
    fail "$step" "$count model replies after the last tool result, expected $expected; screen: $(last_lines "$case")"
  fi
}

expect_runner_mark() {
  local step="$1" case="$2" expected="$3" count
  count="$(find "$RUN/$case/home" -name runner-failed | wc -l | tr -d ' ')"
  if tool_ran "$case" && [ "$count" = "$expected" ]; then
    pass "$step" "$count runner-failed marks"
  else
    fail "$step" "$count runner-failed marks, expected $expected; screen: $(last_lines "$case")"
  fi
}

main
