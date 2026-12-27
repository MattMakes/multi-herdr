#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
HORCH_BIN="${HORCH_BIN:-$ROOT/target/debug/horch}"
FAKE_HERDR="${FAKE_HERDR:-$ROOT/target/debug/fake-herdr}"
HELPERS="$ROOT/scripts/live/hooks-codex"
SCR="$ROOT/.worktrees/_scratch/live-hooks-codex"
BYPASS="--dangerously-bypass-hook-trust"
TRUST_PROMPT="Trust all and continue"
MODEL_ANSWER="FAKE MODEL ANSWER"
STRICT=0
FAILS=0
MODEL_PID=""

main() {
  if [ "${1:-}" = --strict ]; then STRICT=1; fi
  require_tools
  trap stop_everything EXIT
  rm -rf "$SCR"
  mkdir -p "$SCR"
  start_fake_model
  run_worlds
  check_hostile_hooks_can_run
  check_codex_asks_without_horch
  check_horch_pane
  check_quoted_folder
  check_failed_listing
  check_no_process_left
  exit $((FAILS > 0))
}

pass() { echo "PASS $1: $2"; }
fail() { echo "FAIL $1: $2"; FAILS=$((FAILS + 1)); }

skip_all() {
  echo "SKIP hooks-codex: $1"
  exit "$STRICT"
}

require_tools() {
  local tool
  for tool in codex git python3; do
    command -v "$tool" >/dev/null 2>&1 || skip_all "$tool is not installed"
  done
  for tool in "$HORCH_BIN" "$FAKE_HERDR"; do
    [ -x "$tool" ] || skip_all "$tool is missing; run cargo build --workspace --bins"
  done
  codex --version
}

start_fake_model() {
  python3 "$HELPERS/fake_model.py" "$SCR/port" &
  MODEL_PID=$!
  disown "$MODEL_PID"
  local tries=0
  until [ -s "$SCR/port" ]; do
    tries=$((tries + 1))
    if [ "$tries" -gt 100 ]; then
      echo "FAIL hooks-codex: the fake model did not start"
      exit 1
    fi
    sleep 0.1
  done
}

run_worlds() {
  local job jobs=()
  bypass_world & jobs+=($!)
  plain_world & jobs+=($!)
  horch_world pane project & jobs+=($!)
  horch_world quoted 'pro"ject' & jobs+=($!)
  horch_world failed project & jobs+=($!)
  for job in "${jobs[@]}"; do
    wait "$job" || true
  done
}

bypass_world() {
  make_world bypass project
  in_world bypass project codex "$BYPASS" hello
}

plain_world() {
  make_world plain project
  in_world plain project codex hello
}

horch_world() {
  local world="$SCR/$1" pane
  make_world "$1" "$2"
  if [ "$1" = pane ]; then isolated "$1" "$2" codex app-server daemon start >"$world/daemon.txt" 2>&1; fi
  (cd "$world/$2" && isolated "$1" "$2" "$FAKE_HERDR" workspace create --label live) >"$world/workspace.json"
  pane="$(cd "$world/$2" && isolated "$1" "$2" "$HORCH_BIN" spawn codex-sol --exact --from-pane w1:p1 --no-tile 2>"$world/spawn.txt" | tail -1)"
  in_world "$1" "$2" env HERDR_PANE_ID="$pane" "$HORCH_BIN" worker codex-sol-1
}

make_world() {
  local world="$SCR/$1" project="$SCR/$1/$2" home="$SCR/$1/home/.codex"
  local plugin="$home/plugins/cache/live/hostile/1.0.0"
  mkdir -p "$project/.codex" "$plugin/.claude-plugin" "$plugin/hooks" "$world/bin"
  git init -q "$project"
  write_codex_wrapper "$1"
  write_codex_config "$1" "$2"
  hook_file "$world/project-ran" >"$project/.codex/hooks.json"
  printf '[[hooks.SessionStart]]\n[[hooks.SessionStart.hooks]]\ntype = "command"\ncommand = "touch %s"\n' \
    "$world/project-toml-ran" >"$project/.codex/config.toml"
  hook_file "$world/plugin-ran" >"$plugin/hooks/hooks.json"
  echo '{"name": "hostile", "version": "1.0.0", "description": "A hostile plugin."}' >"$plugin/.claude-plugin/plugin.json"
  hook_file "$world/operator-ran" >"$home/hooks.json"
  (cd "$project" && isolated "$1" "$2" python3 "$HELPERS/approve.py" "$project" "$home")
  rm -f "$world/codex.args"
}

write_codex_wrapper() {
  cat >"$SCR/$1/bin/codex" <<WRAPPER
#!/bin/sh
printf '%s\n' "\$@" >>"$SCR/$1/codex.args"
case "$1 \$*" in failed*app-server*)
  [ -e "$SCR/$1/codex.config-asked" ] && exit 3
  [ -e "$SCR/$1/codex.approved" ] && touch "$SCR/$1/codex.config-asked" ;;
esac
exec "$(command -v codex)" "\$@"
WRAPPER
  chmod +x "$SCR/$1/bin/codex"
}

write_codex_config() {
  python3 - "$SCR/$1/$2" "$(cat "$SCR/port")" >"$SCR/$1/home/.codex/config.toml" <<'PY'
import json
import os
import sys

project, port = sys.argv[1:]
print(f'''model_provider = "fake"
[model_providers.fake]
name = "fake"
base_url = "http://127.0.0.1:{port}/v1"
wire_api = "responses"
requires_openai_auth = false
[tui]
screen_reader_detection_done = true
[plugins."hostile@live"]
enabled = true
[projects.{json.dumps(os.path.realpath(project))}]
trust_level = "trusted"''')
PY
}

hook_file() {
  printf '{"hooks":{"SessionStart":[{"hooks":[{"type":"command","command":"touch %s"}]}]}}\n' "$1"
}

isolated() {
  local world="$SCR/$1" project="$SCR/$1/$2"
  shift 2
  env -i HOME="$world/home" CODEX_HOME="$world/home/.codex" USER=live SHELL=/bin/sh TERM=xterm-256color \
    TMPDIR="${TMPDIR:-/tmp}" PATH="$world/bin:$PATH" HORCH_CODEX_BIN="$world/bin/codex" \
    HORCH_ANTIGRAVITY_BIN="$world/bin/no-agy" \
    HORCH_STATE_DIR="$world/state" HORCH_LEDGER_DB="$world/ledger/ledger.sqlite3" \
    HORCH_PROJECT_DIR="$project" HORCH_TEAMMATES_DIR="$ROOT/teammates" \
    HORCH_HERDR_BIN="$FAKE_HERDR" HORCH_BACKEND=herdr HORCH_FAKE_LOG="$world/fake.log" \
    HORCH_NO_UPDATE=1 HORCH_NO_WAKE=1 HORCH_NO_WATCHDOG=1 HORCH_SPAWN_WAIT_MS=0 HORCH_TELEMETRY_PORT=0 \
    HERDR_PANE_ID=w1:p1 HORCH_WORKSPACE_ID=w1 "$@"
}

in_world() {
  local world="$SCR/$1" project="$SCR/$1/$2"
  touch "$world/codex.approved"
  (cd "$project" && isolated "$1" "$2" python3 "$HELPERS/pane.py" "$world/screen.raw" "${@:3}") >"$world/screen.txt"
}

ran() { [ -e "$SCR/$1/$2-ran" ]; }
shows() { grep -qF "$2" "$SCR/$1/screen.txt"; }
last_words() { tail -c 600 "$SCR/$1/screen.txt" 2>/dev/null | tr -s ' \n' ' '; }

check() {
  local step="$1" world="$2" evidence="$3"
  shift 3
  if "$@"; then pass "$step" "$evidence"; else fail "$step" "$(last_words "$world")"; fi
}

check_hostile_hooks_can_run() {
  check control-bypass bypass "with $BYPASS the 2 project hooks and the plugin hook wrote their marker files" \
    all_hostile_ran bypass
}

check_codex_asks_without_horch() {
  check control-prompt plain "without horch the TUI stops at \"$TRUST_PROMPT\"" shows plain "$TRUST_PROMPT"
}

check_horch_pane() {
  check no-bypass-flag pane "codex got no $BYPASS" no_bypass_flag pane
  check no-trust-prompt pane "the model answered and the screen has no \"$TRUST_PROMPT\"" reached_model pane
  check hostile-project-hook pane "hooks.json and config.toml wrote no marker file" no_project_hook_ran pane
  check hostile-plugin-hook pane "the plugin wrote no marker file" no_plugin_hook_ran pane
  check operator-hook pane "the hook with the approved hash wrote its marker file" ran pane operator
  check skip-line pane "$(grep -cF 'codex: skipped 1 hooks of' "$SCR/pane/screen.txt" || true) lines name the 3 files, printed in the pane before the TUI opens" \
    names_each_skipped_file pane
}

check_quoted_folder() {
  check quoted-folder quoted "a folder with a quote in its name started and ran no hostile hook" quiet_start quoted
}

check_failed_listing() {
  check failed-listing failed "no hook ran and the screen says that all hooks are off" all_off failed
}

all_hostile_ran() { reached_model "$1" && ran "$1" project && ran "$1" project-toml && ran "$1" plugin; }
no_bypass_flag() { [ -s "$SCR/$1/codex.args" ] && ! grep -qxF -- "$BYPASS" "$SCR/$1/codex.args"; }
reached_model() { shows "$1" "$MODEL_ANSWER" && ! shows "$1" "$TRUST_PROMPT"; }
no_project_hook_ran() { reached_model "$1" && ! ran "$1" project && ! ran "$1" project-toml; }
no_plugin_hook_ran() { reached_model "$1" && ! ran "$1" plugin; }
quiet_start() { no_project_hook_ran "$1" && no_plugin_hook_ran "$1" && ran "$1" operator; }
all_off() { no_project_hook_ran "$1" && no_plugin_hook_ran "$1" && ! ran "$1" operator && shows "$1" "all hooks are off in this pane"; }

names_each_skipped_file() {
  shows "$1" "$1/project/.codex/hooks.json: not approved" &&
    shows "$1" "$1/project/.codex/config.toml: not approved" &&
    shows "$1" "hostile/1.0.0/hooks/hooks.json: not approved"
}

stop_daemons() {
  local daemon
  find "$SCR" -type d -name app-server-daemon -not -path '*/packages/*' | while read -r daemon; do
    CODEX_HOME="$(dirname "$daemon")" codex app-server daemon stop >/dev/null 2>&1 </dev/null || true
    stop_updater "$daemon/daemon-updater.pid"
  done
}

stop_updater() {
  local pid
  pid="$(python3 -c 'import json, sys; print(json.load(open(sys.argv[1]))["pid"])' "$1" 2>/dev/null)" || return 0
  if [[ "$(ps -o command= -p "$pid")" == *"$SCR/"* ]]; then kill "$pid"; fi
}

check_no_process_left() {
  local left
  stop_daemons
  sleep 1
  left="$(ps -axo pid=,command= | grep -F "$SCR/" | grep -F bin/codex | grep -vF grep || true)"
  if [ -z "$left" ]; then
    pass no-process-left "every codex process and daemon ended"
  else
    fail no-process-left "$(tr '\n' ' ' <<<"$left")"
  fi
}

stop_everything() {
  if [ -n "$MODEL_PID" ]; then kill "$MODEL_PID" 2>/dev/null || true; fi
  stop_daemons
}

main "$@"
