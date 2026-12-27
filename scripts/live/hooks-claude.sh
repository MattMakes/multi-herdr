#!/usr/bin/env bash
set -uo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
SCRATCH="$ROOT/.worktrees/_scratch/live-hooks-claude"
MODEL="$ROOT/scripts/live/hooks-claude/fake-model.py"
CLAUDE_MODEL=claude-haiku-5-5
CASES="control-hooks control-disable pane-hooks pane-disable pane-clean"
source "$ROOT/scripts/live/hooks-claude/pane.sh"

main() {
  local case
  require_tools hooks-claude claude git python3
  make_run_folder
  echo "claude $(env -u ANTHROPIC_API_KEY claude --version)"
  for case in $CASES; do make_claude_case "$case"; done
  write_project_settings
  run_control control-hooks &
  run_control control-disable &
  run_claude_pane pane-hooks &
  run_claude_pane pane-disable &
  run_claude_pane pane-clean &
  wait_for_tuis
  check_all
  exit $((FAILS > 0))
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
  mkdir -p "$dir/project/.claude" "$dir/config"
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
  cat >"$dir/teammates/live-hooks.md" <<TEAMMATE
---
name: live-hooks
brief_description: Live check of the project hooks.
offered: false
agent: claude
model: $CLAUDE_MODEL
inherit_plugins: false
skills: []
mcp_servers: {}
allowed_tools: [Bash]
settings: '{$(hooks_json "$dir" settings | sed "s/'/''/g")}'
---
Run 1 command.
TEAMMATE
  write_brief "$dir" claude "$CLAUDE_MODEL"
}

write_project_settings() {
  local case
  for case in control-hooks pane-hooks; do
    echo "{$(hooks_json "$RUN/$case" project)}" >"$RUN/$case/project/.claude/settings.json"
  done
  for case in control-disable pane-disable; do
    echo '{"disableAllHooks":true}' >"$RUN/$case/project/.claude/settings.json"
  done
  echo '{"env":{"LIVE":"1"}}' >"$RUN/pane-clean/project/.claude/settings.json"
}

run_control() {
  run_bare "$1" "$RUN/$1/claude" --model "$CLAUDE_MODEL" --allowedTools Bash \
    --settings "{$(hooks_json "$RUN/$1" settings)}" "Run 1 command."
}

run_claude_pane() {
  run_pane "$1" HORCH_CLAUDE_BIN="$RUN/$1/claude" CLAUDE_CONFIG_DIR="$RUN/$1/config"
}

check_all() {
  local off="the project settings and the project skills are off in this pane"
  expect_marks control-project-hooks control-hooks project
  expect_no_marks control-disable-all-hooks control-disable settings
  expect_no_marks pane-project-hooks pane-hooks project
  expect_marks pane-settings-hooks pane-hooks settings
  expect_said pane-project-hooks-line pane-hooks "$off"
  expect_marks pane-disable-all-hooks pane-disable settings
  expect_said pane-disable-all-hooks-line pane-disable "$off"
  expect_marks pane-clean-project pane-clean settings
  expect_no_process_left
}

main
