#!/usr/bin/env bash
set -uo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
SCRATCH="$ROOT/.worktrees/_scratch/live-hooks-claude"
MODEL="$ROOT/scripts/live/hooks-claude/fake-model.py"
CLAUDE_MODEL=claude-haiku-5-5
PLANTS="hooks disable statusline env login plugin skill"
BATCH=6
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
  for plant in $PLANTS; do in_batches run_control "control-$plant"; done
  for case in $PLANTS clean told; do in_batches run_claude_pane "pane-$case"; done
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
  echo '[["Bash",{"command":"sleep 4"}]]' >"$1/calls.json"
}

plant_told() {
  plant_disable "$1" "$2"
  mkdir -p "$2/rules/horch"
  echo "agents-file-words" >"$1/project/AGENTS.md"
  printf -- '---\npaths: ["**/*.rs"]\n---\nrule-file-words\n' >"$2/rules/horch/rust-a.md"
  echo '["read the named files"]' >"$1/calls.json"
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
allowed_tools: [Bash, Skill]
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
  local dir="$RUN/$1" tries=0
  run_claude_pane "$1" &
  while [ ! -e "$dir/marks/settings-PreToolUse" ] && [ "$tries" -lt 600 ]; do
    tries=$((tries + 1))
    sleep 0.1
  done
  cp "$dir/late.json" "$dir/project/.claude/settings.json"
  wait $!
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
  expect_marks pane-late-known-limit pane-late project
  expect_read pane-told-agents-file pane-told agents-file-words
  expect_read pane-told-rule-file pane-told rule-file-words
  expect_no_process_left
}

main
