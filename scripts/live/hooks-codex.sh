#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
HORCH_BIN="${HORCH_BIN:-$ROOT/target/debug/horch}"
FAKE_HERDR="${FAKE_HERDR:-$ROOT/target/debug/fake-herdr}"
HELPERS="$ROOT/scripts/live/hooks-codex"
SCRATCH="$ROOT/.worktrees/_scratch/live-hooks-codex"
SCR=""
BOUNDED="alarm shift; exec @ARGV"
BYPASS="--dangerously-bypass-hook-trust"
TRUST_PROMPT="Trust all and continue"
MODEL_ANSWER="FAKE MODEL ANSWER"
NO_INTERNET="http://127.0.0.1:9"
DENY_WORDS="live-hook-says-no"
GATE_WORDS="hook turn-gate: Task T-1 is still open."
STRICT=0
FAILS=0
MODEL_PID=""

main() {
  if [ "${1:-}" = --strict ]; then STRICT=1; fi
  require_tools
  mkdir -p "$SCRATCH"
  SCR="$(mktemp -d "$SCRATCH/run.XXXXXX")"
  trap stop_everything EXIT
  start_fake_model
  run_worlds
  check_hostile_hooks_can_run
  check_codex_asks_without_horch
  check_horch_pane
  check_quoted_folder
  check_failed_listing
  check_denied_tool
  check_turn_gate
  check_ledger_commands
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
  horch_world deny project & jobs+=($!)
  horch_world gate project & jobs+=($!)
  horch_world ledger project & jobs+=($!)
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
  local world="$SCR/$1" teammate=codex-sol pane
  make_world "$1" "$2"
  case "$1" in deny | gate | ledger)
    teammate=live-codex
    "plan_$1" "$world" ;;
  esac
  if [ "$1" = pane ]; then isolated "$1" "$2" perl -e "$BOUNDED" 60 codex app-server daemon start >"$world/daemon.txt" 2>&1; fi
  (cd "$world/$2" && isolated "$1" "$2" "$FAKE_HERDR" workspace create --label live) >"$world/workspace.json"
  if [ "$1" = gate ] || [ "$1" = ledger ]; then add_task "$1" "$2" >"$world/task.log" 2>&1; fi
  pane="$(cd "$world/$2" && isolated "$1" "$2" "$HORCH_BIN" spawn "$teammate" --exact --from-pane w1:p1 --no-tile 2>"$world/spawn.txt" | tail -1)"
  in_world "$1" "$2" env HERDR_PANE_ID="$pane" "$HORCH_BIN" worker "$teammate-1" --brief "sha256:$(shasum -a 256 "$world/state/herdr-orchestration-w1/$teammate-1.brief.json" | cut -d " " -f 1)"
}

plan_deny() {
  write_teammate "$1" "{\"pre_tool\":[{\"id\":\"live-deny\",\"run\":[\"/bin/sh\",\"-c\",\"echo $DENY_WORDS; exit 2\"],\"match\":{\"tool\":\"shell\",\"command\":\"touch *\"},\"on_fail\":\"block\"}]}"
  echo '["touch denied.txt", "echo allowed > allowed.txt"]' >"$1/calls.json"
  echo 1 >"$1/expected-runs"
}

plan_gate() {
  write_teammate "$1" '{"turn_end":[{"use":"turn-gate"}]}'
  ln -s "$HORCH_BIN" "$1/bin/horch"
  echo '["horch ledger claim"]' >"$1/calls.json"
  echo 2 >"$1/expected-runs"
}

plan_ledger() {
  write_teammate "$1" '{}'
  ln -s "$HORCH_BIN" "$1/bin/horch"
  printf '## What changes\n\nA live check.\n\n## Why\n\nA live check.\n\n## Gotchas\n\nNone.\n' >"$1/project/note.md"
  python3 -I - "$1" <<'PY'
import json
import pathlib
import sys

world = pathlib.Path(sys.argv[1])
plain = [
    "horch ledger claim",
    "horch ledger worktree new live",
    "horch ledger progress plain",
    "horch ledger step tdd see-red",
    "horch ledger status",
    "horch ledger show T-1",
    "horch ledger steps",
    "horch ledger pr-note note.md",
    "horch ledger complexity",
    "horch note plain",
    "horch context",
    "horch skills read tdd",
    "horch skills search rust",
    "horch skills path tdd",
    "horch tell orchestrator '[live-codex-1] NOTE: plain'",
    "horch inbox",
]
script = [
    "horch ledger progress script",
    "horch ledger step tdd see-red",
    "horch ledger pr-note note.md",
    "horch note script",
]
(world / "calls.json").write_text(json.dumps(plain + [f"cd . && {call}" for call in script]))
(world / "plain-count").write_text(str(len(plain)))
PY
}

write_teammate() {
  mkdir -p "$1/home/.config/horch/teammates"
  cat >"$1/home/.config/horch/teammates/live-codex.md" <<TEAMMATE
---
name: live-codex
brief_description: Live check of the horch hooks in Codex.
offered: false
agent: codex
model: gpt-6.2-sol
permission_mode: auto
skills: []
hooks: $2
---
Run the commands.
TEAMMATE
}

add_task() {
  local world="$SCR/$1" project="$SCR/$1/$2"
  git -C "$project" -c user.name=live -c user.email=live@localhost commit -q --no-gpg-sign --allow-empty -m start
  printf '# 01: Live task\n\n**Check:** none\n' >"$world/01-live.md"
  (cd "$project" && isolated "$1" "$2" "$HORCH_BIN" ledger run new live --steps check &&
    isolated "$1" "$2" "$HORCH_BIN" ledger add --file "$world/01-live.md" --primary live-codex)
}

make_world() {
  local world="$SCR/$1" project="$SCR/$1/$2" home="$SCR/$1/home/.codex" approved=0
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
  (cd "$project" && isolated "$1" "$2" python3 "$HELPERS/approve.py" "$project" "$home") || approved=$?
  rm -f "$world/codex.args"
  return "$approved"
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
  python3 - "$SCR/$1/$2" "$(cat "$SCR/port")/$1" >"$SCR/$1/home/.codex/config.toml" <<'PY'
import json
import os
import sys

project, model = sys.argv[1:]
print(f'''model_provider = "fake"
[model_providers.fake]
name = "fake"
base_url = "http://127.0.0.1:{model}/v1"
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
    TMPDIR="${TMPDIR:-/tmp}" PATH="$world/bin:$PATH" HORCH_CODEX_BIN="$world/bin/codex" HTTPS_PROXY="$NO_INTERNET" \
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
  check failed-listing-record failed "telemetry has $(hook_runs failed)" has_runs failed "vet:error "
}

check_denied_tool() {
  check horch-hook-runs deny "telemetry has $(hook_runs deny)" has_runs deny "live-deny:block "
  check denied-tool deny "the denied command did not run, the next command ran" only_the_allowed_tool_ran deny
  check denied-reason deny "the screen and the model have: $DENY_WORDS" gives_the_deny_reason deny
  check denied-hostile-hook deny "the project hooks wrote no marker file" no_project_hook_ran deny
}

check_turn_gate() {
  check gate-2-stops gate "telemetry has $(hook_runs gate)" has_runs gate "turn-gate:block turn-gate:pass "
  check gate-reason gate "the model got 1 request with: $GATE_WORDS" refused_once gate
  check gate-hostile-hook gate "the project hooks wrote no marker file" no_project_hook_ran gate
}

check_ledger_commands() {
  read_the_mail_of_the_orchestrator ledger project
  no_wrong_call ledger-plain plain "each horch command of the briefing worked: $(cat "$SCR/ledger/plain-count") commands"
  no_wrong_call ledger-script script "each write from a script failed and named the plain command"
}

read_the_mail_of_the_orchestrator() {
  (cd "$SCR/$1/$2" && isolated "$1" "$2" "$HORCH_BIN" inbox) >"$SCR/$1/inbox.txt" 2>&1 || true
}

no_wrong_call() {
  local wrong
  wrong="$(wrong_calls ledger "$2")" || wrong="the results were not read"
  if [ -z "$wrong" ]; then pass "$1" "$3"; else fail "$1" "$wrong"; fi
}

wrong_calls() {
  python3 -I - "$SCR/$1" "$2" <<'PY'
import json
import pathlib
import sys

world, part = pathlib.Path(sys.argv[1]), sys.argv[2]
calls = json.loads((world / "calls.json").read_text())
count = int((world / "plain-count").read_text())
requests = (world / "requests.log").read_text().splitlines()
results = [str(result) for result in json.loads(requests[-1])["results"]]
results += ["no result"] * (len(calls) - len(results))


def worked(call, result):
    passed = "exited with code 0" in result
    if part == "plain":
        return passed or ("complexity" in call and "exited with code 2" in result) or (
            "status" in call and "Not complete." in result
        )
    return not passed and "run exactly this" in result and call.split("&& ")[1] in result


span = slice(count) if part == "plain" else slice(count, None)
for call, result in list(zip(calls, results))[span]:
    if not worked(call, result):
        print(f"{call} -> {result[-300:]!r}", end="; ")
PY
}

hook_runs() {
  cat "$SCR/$1"/state/telemetry/hook-runs-*.jsonl 2>/dev/null |
    python3 -I -c 'import json, sys
for line in sys.stdin:
    run = json.loads(line)
    print(run["hook"] + ":" + run["outcome"], end=" ")'
}

has_runs() { [ "$(hook_runs "$1")" = "$2" ] && no_bypass_flag "$1"; }
only_the_allowed_tool_ran() { [ ! -e "$SCR/$1/project/denied.txt" ] && [ -e "$SCR/$1/project/allowed.txt" ]; }
gives_the_deny_reason() { shows "$1" "$DENY_WORDS" && grep -qF "$DENY_WORDS" "$SCR/$1/requests.log"; }
refused_once() { [ "$(grep -cF "$GATE_WORDS" "$SCR/$1/requests.log")" = 1 ] && shows "$1" "$GATE_WORDS"; }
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

run_processes() {
  ps axeww -o pid=,command= |
    awk -v run="$SCR/" -v model="$MODEL_PID" '$1 != model && $2 !~ /awk$/ && index($0, run)' | cut -c 1-200
}

stop_daemons() {
  local daemon tries=0 quiet=0
  find "$SCR" -type d -name app-server-daemon -not -path '*/packages/*' | while read -r daemon; do
    CODEX_HOME="$(dirname "$daemon")" perl -e "$BOUNDED" 60 codex app-server daemon stop >/dev/null 2>&1 </dev/null || true
  done
  while [ "$quiet" -lt 3 ] && [ "$tries" -lt 20 ]; do
    tries=$((tries + 1))
    if stop_recorded_processes || [ -n "$(run_processes)" ]; then quiet=0; else quiet=$((quiet + 1)); fi
    sleep 1
  done
}

stop_recorded_processes() {
  local record stopped=1
  for record in "$SCR"/*/home/.codex/app-server-daemon/*.pid; do
    if stop_recorded_process "$record"; then stopped=0; fi
  done
  return "$stopped"
}

stop_recorded_process() {
  local pid started now
  read -r pid started < <(python3 -I -c 'import json, sys
record = json.load(open(sys.argv[1]))
print(record["pid"], record["processStartTime"])' "$1" 2>/dev/null) || return 1
  read -r now < <(env -u TZ LC_ALL=C ps -o lstart= -p "$pid") || return 1
  [ "$now" = "$started" ] && kill "$pid" 2>/dev/null
}

check_no_process_left() {
  local left
  stop_daemons
  left="$(run_processes)"
  if [ -z "$left" ]; then
    pass no-process-left "every process and daemon of the run folder ended"
  else
    fail no-process-left "$(tr '\n' ' ' <<<"$left")"
  fi
}

stop_everything() {
  if [ -n "$MODEL_PID" ]; then kill "$MODEL_PID" 2>/dev/null || true; fi
  if [ -n "$(run_processes)" ]; then stop_daemons; fi
  if [ "$FAILS" = 0 ]; then rm -rf "$SCR"; else echo "kept for reading: $SCR"; fi
}

main "$@"
