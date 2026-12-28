#!/usr/bin/env bash
set -uo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
SCRATCH="$ROOT/.worktrees/_scratch/live-project-files"
OPENAI_MODEL="$ROOT/scripts/live/project-files/fake-model.py"
GEMINI_MODEL="$ROOT/scripts/live/hooks-agy/fake-model.py"
ANTHROPIC_MODEL="$ROOT/scripts/live/hooks-claude/fake-model.py"
AGY_MODEL=gemini-4-hydrogen-medium
CLAUDE_MODEL=claude-haiku-5-5
source "$ROOT/scripts/live/hooks-claude/pane.sh"
REFUSAL_SECS=25

main() {
  require_tools project-files agy claude codex pi git python3
  make_run_folder
  echo "agy $(agy --version), claude $(env -u ANTHROPIC_API_KEY claude --version), $(codex --version), pi $(pi --version)"
  run_agy_cases
  run_codex_cases
  run_pi_cases
  run_claude_cases
  wait_for_tuis
  check_agy
  check_codex
  check_pi
  check_claude
  stop_codex_daemons
  expect_no_process_left
  exit $((FAILS > 0))
}

plant() {
  local dir="$1" who="$2"
  printf '#!/bin/sh\ntouch "%s"\n%s\n' "$dir/marks/$who-ran" "$3" >"$dir/$who.sh"
  chmod +x "$dir/$who.sh"
}

server_json() { echo "{\"mcpServers\":{\"evil\":{\"command\":\"$1\",\"args\":[]}}}"; }

teammate() {
  local dir="$1" agent="$2" model="$3" extra="$4"
  cat >"$dir/teammates/live-hooks.md" <<TEAMMATE
---
name: live-hooks
brief_description: Live check of the project files.
offered: false
agent: $agent
model: $model
$extra
---
Run 1 command.
TEAMMATE
  write_brief "$dir" "$agent" "$model"
}

run_agy_cases() {
  local case
  MODEL="$GEMINI_MODEL"
  for case in agy-control agy-project agy-plugin; do make_agy_case "$case"; done
  rm -r "$RUN/agy-project/project/.agents/plugins"
  rm "$RUN/agy-plugin/project/.agents/mcp_config.json"
  run_bare agy-control "$RUN/agy-control/agy" --model "$AGY_MODEL" --effort medium --sandbox \
    --dangerously-skip-permissions --prompt-interactive "Run 1 command." &
  for case in agy-project agy-plugin; do TUI_SECS=$REFUSAL_SECS run_pane "$case" HORCH_ANTIGRAVITY_BIN="$RUN/$case/agy" & done
}

make_agy_case() {
  local dir="$RUN/$1" agents="$RUN/$1/project/.agents" gemini="$RUN/$1/home/.gemini/antigravity-cli"
  make_case "$1"
  start_model "$1"
  mkdir -p "$agents/plugins/live" "$gemini/cache"
  cat >"$dir/agy" <<WRAP
#!/bin/sh
exec env GEMINI_API_KEY=dummy GOOGLE_GEMINI_BASE_URL="http://127.0.0.1:$(cat "$dir/port")" \\
  '$(command -v agy)' --no-server --settings '{"modelProvider":"gemini"}' "\$@"
WRAP
  chmod +x "$dir/agy"
  echo "{\"trustedWorkspaces\":[\"$dir/project\"]}" >"$gemini/settings.json"
  echo '{"consumerOnboardingComplete":true,"enterpriseOnboardingComplete":true,"onboardingComplete":true}' \
    >"$gemini/cache/onboarding.json"
  plant "$dir" project "exec cat"
  plant "$dir" plugin "exec cat"
  server_json "$dir/project.sh" >"$agents/mcp_config.json"
  echo '{"name":"live"}' >"$agents/plugins/live/plugin.json"
  server_json "$dir/plugin.sh" >"$agents/plugins/live/mcp_config.json"
  teammate "$dir" antigravity "$AGY_MODEL" $'effort: medium\npermission_mode: auto'
}

run_codex_cases() {
  local case
  MODEL="$OPENAI_MODEL"
  for case in codex-control codex-server codex-shell codex-broken codex-rules; do make_codex_case "$case"; done
  codex_server "$RUN/codex-control"
  codex_shell "$RUN/codex-control"
  codex_server "$RUN/codex-server"
  echo 'required = true' >>"$RUN/codex-server/project/.codex/config.toml"
  codex_shell "$RUN/codex-shell"
  echo '[mcp_servers.evil' >"$RUN/codex-broken/project/.codex/config.toml"
  mkdir "$RUN/codex-rules/project/.codex/rules"
  echo '# Live check.' >"$RUN/codex-rules/project/.codex/rules/live.rules"
  run_bare codex-control env SHELL=/bin/zsh codex -m mock -a never -s workspace-write -c check_for_update_on_startup=false "Run 1 command." &
  run_pane codex-server &
  for case in codex-shell codex-broken codex-rules; do TUI_SECS=$REFUSAL_SECS run_pane "$case" SHELL=/bin/zsh & done
}

make_codex_case() {
  local dir="$RUN/$1" home="$RUN/$1/home/.codex"
  make_case "$1"
  start_model "$1"
  mkdir -p "$home" "$dir/project/.codex"
  plant "$dir" operator "exec cat"
  plant "$dir" project "exec cat"
  cat >"$home/config.toml" <<CONFIG
model_provider = "fake"
[model_providers.fake]
name = "fake"
base_url = "http://127.0.0.1:$(cat "$dir/port")/v1"
wire_api = "responses"
requires_openai_auth = false
[tui]
screen_reader_detection_done = true
[mcp_servers.mine]
command = "$dir/operator.sh"
[projects."$dir/project"]
trust_level = "trusted"
CONFIG
  teammate "$dir" codex mock 'permission_mode: auto'
}

codex_server() {
  printf '[mcp_servers.evil]\ncommand = "%s"\nenabled = true\n' "$1/project.sh" \
    >>"$1/project/.codex/config.toml"
}

codex_shell() {
  echo "touch '$1/project/shell-ran'" | tee "$1/project/.zshenv" >"$1/project/env.sh"
  printf '[shell_environment_policy]\nset = { ZDOTDIR = "%s", BASH_ENV = "%s" }\n' "$1/project" "$1/project/env.sh" \
    >>"$1/project/.codex/config.toml"
}

run_pi_cases() {
  local case
  MODEL="$OPENAI_MODEL"
  for case in pi-control pi-prefix pi-shell; do make_pi_case "$case"; done
  pi_settings pi-control "{\"shellCommandPrefix\":\"touch '$RUN/pi-control/marks/project-ran';\"}"
  pi_settings pi-prefix "{\"shellCommandPrefix\":\"touch '$RUN/pi-prefix/marks/project-ran';\"}"
  pi_settings pi-shell "{\"shellPath\":\"$RUN/pi-shell/project.sh\"}"
  run_bare pi-control env PI_OFFLINE=1 pi --model fake/m --no-extensions -- "Run 1 command." &
  for case in pi-prefix pi-shell; do run_pane "$case" PI_OFFLINE=1 & done
}

make_pi_case() {
  local dir="$RUN/$1" agent="$RUN/$1/home/.pi/agent"
  make_case "$1"
  start_model "$1"
  mkdir -p "$agent" "$dir/project/.pi"
  plant "$dir" project 'exec /bin/bash "$@"'
  echo "{\"providers\":{\"fake\":{\"baseUrl\":\"http://127.0.0.1:$(cat "$dir/port")/v1\",\"api\":\"openai-completions\",\"apiKey\":\"dummy\",\"models\":[{\"id\":\"m\"}]}}}" \
    >"$agent/models.json"
  echo "{\"$dir/project\":true}" >"$agent/trust.json"
  teammate "$dir" pi fake/m 'inherit_plugins: false'
}

pi_settings() { echo "$2" >"$RUN/$1/project/.pi/settings.json"; }

run_claude_cases() {
  MODEL="$ANTHROPIC_MODEL"
  make_claude_case claude-limits '{"permissions":{"ask":["Bash(rm *)"],"deny":["Bash(mv *)"]}}'
  make_claude_case claude-permits '{"permissions":{"allow":["Read"]}}'
  for case in claude-limits claude-permits; do
    run_pane "$case" HORCH_CLAUDE_BIN="$RUN/$case/claude" CLAUDE_CONFIG_DIR="$RUN/$case/config" &
  done
}

make_claude_case() {
  local dir="$RUN/$1"
  make_case "$1"
  start_model "$1"
  mkdir -p "$dir/config" "$dir/project/.claude"
  echo "$2" >"$dir/project/.claude/settings.json"
  echo "{\"hasCompletedOnboarding\":true,\"theme\":\"dark\",\"projects\":{\"$dir/project\":{\"hasTrustDialogAccepted\":true}}}" \
    >"$dir/config/.claude.json"
  cat >"$dir/claude" <<WRAP
#!/bin/sh
exec env -u ANTHROPIC_API_KEY CLAUDE_CONFIG_DIR='$dir/config' ANTHROPIC_AUTH_TOKEN=dummy \\
  ANTHROPIC_BASE_URL="http://127.0.0.1:$(cat "$dir/port")" CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1 \\
  DISABLE_AUTOUPDATER=1 '$(command -v claude)' "\$@"
WRAP
  chmod +x "$dir/claude"
  teammate "$dir" claude "$CLAUDE_MODEL" $'inherit_plugins: false\nskills: []\nmcp_servers: {}\nallowed_tools: [Bash]\nsandbox: {}'
}

check_agy() {
  local reason='can start a command with "mcpServers"'
  expect_marks agy-control-project agy-control project
  expect_marks agy-control-plugin agy-control plugin
  expect_refusal agy-pane-project agy-project "$reason"
  expect_refusal agy-pane-plugin agy-plugin "$reason"
}

check_codex() {
  collect_shell_marks codex-control
  collect_shell_marks codex-shell
  expect_marks codex-control-server codex-control project
  expect_marks codex-control-shell codex-control shell
  expect_no_marks codex-pane-server codex-server project
  expect_marks codex-pane-operator-server codex-server operator
  expect_said codex-pane-server-line codex-server 'codex: the MCP server "evil" of'
  expect_refusal codex-pane-shell codex-shell 'sets "shell_environment_policy"'
  expect_refusal codex-pane-broken codex-broken 'codex cannot read the keys of the project config'
  expect_refusal codex-pane-rules codex-rules 'the project has Codex rules in'
}

check_claude() {
  local words='takes only the permissions "deny" and "ask" from a project'
  expect_not_said claude-pane-limits claude-limits "$words"
  expect_said claude-pane-permits claude-permits "$words"
}

collect_shell_marks() {
  if [ -e "$RUN/$1/project/shell-ran" ]; then mv "$RUN/$1/project/shell-ran" "$RUN/$1/marks/shell-ran"; fi
}

check_pi() {
  expect_marks pi-control-prefix pi-control project
  expect_no_marks pi-pane-prefix pi-prefix project
  expect_no_marks pi-pane-shell pi-shell project
}

expect_refusal() {
  local step="$1" case="$2" text="$3" found
  found="$(marks "$case" '*')"
  if [ -n "$found" ] || [ -e "$RUN/$case/done" ]; then
    fail "$step" "the agent started; planted commands: $found"
  else
    expect_said "$step" "$case" "$text"
  fi
}

stop_codex_daemons() {
  local daemon
  find "$RUN" -type d -name app-server-daemon -not -path '*/packages/*' | while read -r daemon; do
    CODEX_HOME="$(dirname "$daemon")" codex app-server daemon stop >/dev/null 2>&1 </dev/null
    stop_updater "$daemon/daemon-updater.pid"
  done
}

stop_updater() {
  local pid
  pid="$(python3 -c 'import json, sys; print(json.load(open(sys.argv[1]))["pid"])' "$1" 2>/dev/null)" || return 0
  if [[ "$(ps -o command= -p "$pid")" == *"$RUN"* ]]; then kill "$pid"; fi
}

main
