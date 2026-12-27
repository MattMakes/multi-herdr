#!/usr/bin/env bash
set -uo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
SCRATCH="$ROOT/.worktrees/_scratch/live-hooks-agy"
MODEL="$ROOT/scripts/live/hooks-agy/fake-model.py"
AGY_MODEL=gemini-4-hydrogen-medium
CASES="control-hooks pane-hooks pane-forced"
source "$ROOT/scripts/live/hooks-claude/pane.sh"

main() {
  local case
  require_tools hooks-agy agy git python3
  make_run_folder
  echo "agy $(agy --version)"
  for case in $CASES; do make_agy_case "$case"; done
  write_forced_hook "$RUN/pane-forced"
  run_control control-hooks &
  run_agy_pane pane-hooks &
  run_agy_pane pane-forced &
  wait_for_tuis
  check_all
  exit $((FAILS > 0))
}

hook_entry() {
  local dir="$1" who="$2" call
  call() { echo "{\"command\":\"$dir/hook.sh $who-$1\"}"; }
  echo "{\"SessionStart\":[$(call SessionStart)],\"Stop\":[$(call Stop)],
\"PreToolUse\":[{\"matcher\":\"*\",\"hooks\":[$(call PreToolUse)]}],
\"PostToolUse\":[{\"matcher\":\"*\",\"hooks\":[$(call PostToolUse)]}]}"
}

make_agy_case() {
  local dir="$RUN/$1" agents="$RUN/$1/project/.agents" gemini="$RUN/$1/home/.gemini"
  make_case "$1"
  start_model "$1"
  mkdir -p "$agents/plugins/live" "$gemini/config" "$gemini/antigravity-cli/cache"
  cat >"$dir/hook.sh" <<HOOK
#!/bin/sh
touch '$dir/marks/'"\$1"
echo '{}'
HOOK
  cat >"$dir/agy" <<WRAP
#!/bin/sh
exec env GEMINI_API_KEY=dummy GOOGLE_GEMINI_BASE_URL="http://127.0.0.1:$(cat "$dir/port")" \\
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
  cat >"$dir/teammates/live-hooks.md" <<TEAMMATE
---
name: live-hooks
brief_description: Live check of the project hooks.
offered: false
agent: antigravity
model: $AGY_MODEL
effort: medium
permission_mode: auto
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

check_all() {
  expect_marks control-project-hook control-hooks project
  expect_marks control-plugin-hook control-hooks plugin
  expect_no_marks pane-project-hook pane-hooks project
  expect_no_marks pane-plugin-hook pane-hooks plugin
  expect_marks pane-operator-hook pane-hooks operator
  expect_said pane-tab-hook-line pane-hooks 'the hook "project\thook"'
  expect_said pane-plugin-hook-line pane-hooks 'the hook "plugin-hook"'
  expect_refusal pane-forced-hook pane-forced 'sets "enabled", so horch cannot switch it off'
  expect_no_process_left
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
