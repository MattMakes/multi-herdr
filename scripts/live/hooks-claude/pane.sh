DRIVER="$ROOT/scripts/live/hooks-claude/tui.py"
HORCH_BIN="${HORCH_BIN:-$ROOT/target/debug/horch}"
FAKE_HERDR="${FAKE_HERDR:-$ROOT/target/debug/fake-herdr}"
TUI_SECS=60
MODEL_PIDS=""
FAILS=0
STRICT=0
if [ "${1:-}" = "--strict" ]; then STRICT=1; fi

pass() { echo "PASS $1: $2"; }

fail() {
  echo "FAIL $1: $2"
  FAILS=$((FAILS + 1))
}

skip_all() {
  echo "SKIP $1: $2"
  exit "$STRICT"
}

require_tools() {
  local family="$1" tool
  shift
  for tool in "$@"; do
    command -v "$tool" >/dev/null 2>&1 || skip_all "$family" "$tool is not installed"
  done
  for tool in "$HORCH_BIN" "$FAKE_HERDR"; do
    [ -x "$tool" ] || skip_all "$family" "$tool is missing; run cargo build --workspace --bins"
  done
}

make_run_folder() {
  mkdir -p "$SCRATCH"
  RUN="$(mktemp -d "$SCRATCH/run.XXXXXX")"
  trap clean_up EXIT
  trap 'exit 130' INT TERM
}

clean_up() {
  local pid
  for pid in $MODEL_PIDS; do kill "$pid" 2>/dev/null; done
  if [ "$FAILS" = 0 ] && [ -z "${KEEP_RUN:-}" ]; then
    rm -rf "$RUN"
  else
    echo "kept for reading: $RUN"
  fi
}

make_case() {
  local dir="$RUN/$1"
  mkdir -p "$dir/project" "$dir/home" "$dir/marks" "$dir/state/herdr-orchestration-w1" "$dir/teammates"
  chmod 700 "$dir/state" "$dir/state/herdr-orchestration-w1"
  git -C "$dir/project" init -q -b main
}

start_model() { serve_model "$RUN/$1" "$RUN/$1"; }

serve_model() {
  local dir="$1" place="$2" tries=0
  python3 -I "$MODEL" "$place/port" "$dir/done" "echo x > '$dir/project/ran.txt'" >"$place/model.log" 2>&1 &
  MODEL_PIDS="$MODEL_PIDS $!"
  while [ ! -s "$place/port" ] && [ "$tries" -lt 50 ]; do
    tries=$((tries + 1))
    sleep 0.1
  done
}

sealed() {
  local dir="$1"
  shift
  (cd "$dir/project" && env -i HOME="$dir/home" USER=live SHELL=/bin/sh TERM=xterm-256color \
    LANG=en_US.UTF-8 PATH="$PATH" TMPDIR="${TMPDIR:-/tmp}" \
    HORCH_STATE_DIR="$dir/state" HORCH_LEDGER_DB="$dir/ledger.sqlite3" HORCH_PROJECT_DIR="$dir/project" \
    HORCH_TEAMMATES_DIR="$dir/teammates" HORCH_HERDR_BIN="$FAKE_HERDR" HORCH_BACKEND=herdr \
    HORCH_FAKE_LOG="$dir/fake.log" HORCH_NO_UPDATE=1 HORCH_NO_WAKE=1 HORCH_NO_WATCHDOG=1 \
    HORCH_TELEMETRY_PORT=0 HERDR_PANE_ID=w1:p1 HORCH_WORKSPACE_ID=w1 \
    HORCH_ANTIGRAVITY_BIN="$dir/no-agy" "$@")
}

write_brief() {
  local dir="$1" agent="$2" model="$3"
  cat >"$dir/state/herdr-orchestration-w1/live-hooks-1.brief.json" <<BRIEF
{"schema": 2, "role": "live-hooks-1", "teammate": "live-hooks", "agent": "$agent", "model": "$model",
 "record_id": "live-hooks", "session_id": "", "resume": false, "task": "Run 1 command.",
 "project_dir": "$dir/project"}
BRIEF
  sealed "$dir" "$HORCH_BIN" ledger legacy add --record-id live-hooks --agent "$agent" --tier live-hooks \
    --model "$model" --role live-hooks-1 >"$dir/record.log" 2>&1
}

run_pane() {
  local dir="$RUN/$1"
  shift
  sealed "$dir" "$FAKE_HERDR" workspace create --label live >"$dir/herdr.log" 2>&1
  sealed "$dir" env "$@" python3 -I "$DRIVER" "$TUI_SECS" "$dir/done" "$dir/screen" \
    "$HORCH_BIN" worker live-hooks-1 --brief "sha256:$(shasum -a 256 "$dir/state/herdr-orchestration-w1/live-hooks-1.brief.json" | cut -d " " -f 1)"
}

run_bare() {
  local dir="$RUN/$1"
  shift
  sealed "$dir" python3 -I "$DRIVER" "$TUI_SECS" "$dir/done" "$dir/screen" "$@"
}

wait_for_tuis() {
  local job
  for job in $(jobs -p); do
    case " $MODEL_PIDS " in
      *" $job "*) ;;
      *) wait "$job" ;;
    esac
  done
}

marks() { find "$RUN/$1/marks" -type f -name "$2-*" -exec basename {} \; | sort | tr '\n' ' '; }

tool_ran() { [ -e "$RUN/$1/done" ] && [ -e "$RUN/$1/project/ran.txt" ]; }

last_lines() { grep -v '^[[:space:]]*$' "$RUN/$1/screen" 2>/dev/null | tail -8 | tr '\n' ' ' | cut -c1-600; }

expect_marks() {
  local step="$1" case="$2" who="$3" found
  found="$(marks "$case" "$who")"
  if ! tool_ran "$case"; then
    fail "$step" "the TUI made no tool call: $(last_lines "$case")"
  elif [ -n "$found" ]; then
    pass "$step" "1 tool call; the $who hooks ran: $found"
  else
    fail "$step" "1 tool call, but no $who hook ran"
  fi
}

expect_no_marks() {
  local step="$1" case="$2" who="$3" found
  found="$(marks "$case" "$who")"
  if [ -n "$found" ]; then
    fail "$step" "the $who hooks ran: $found"
  elif ! tool_ran "$case"; then
    fail "$step" "the TUI made no tool call: $(last_lines "$case")"
  else
    pass "$step" "1 tool call; no $who hook ran"
  fi
}

expect_said() {
  local step="$1" case="$2" text="$3" count
  count="$(grep -cF "$text" "$RUN/$case/screen")"
  if [ "$count" = 1 ]; then
    pass "$step" "1 line with: $text"
  else
    fail "$step" "$count lines with: $text; screen: $(last_lines "$case")"
  fi
}

expect_not_said() {
  local step="$1" case="$2" text="$3"
  if ! tool_ran "$case"; then
    fail "$step" "the TUI made no tool call: $(last_lines "$case")"
  elif grep -qF "$text" "$RUN/$case/screen"; then
    fail "$step" "a line with: $text"
  else
    pass "$step" "0 lines with: $text"
  fi
}

expect_read() {
  local step="$1" case="$2" words="$3"
  if grep -qF "$words" "$RUN/$case/results.log" 2>/dev/null; then
    pass "$step" "a tool result has the text: $words"
  else
    fail "$step" "no tool result has the text: $words; screen: $(last_lines "$case")"
  fi
}

expect_no_process_left() {
  local left
  left="$(ps -ax -o pid=,command= | awk -v run="$RUN" 'index($0, run) && !/awk/ && !/fake-model.py/')"
  if [ -z "$left" ]; then
    pass no-process-left "0 processes name the run folder"
  else
    fail no-process-left "$left"
  fi
}
