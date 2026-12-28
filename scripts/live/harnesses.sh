#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
SCR="$ROOT/.worktrees/_scratch/live-harnesses"
AGY_HOME_DIR="$HOME/.gemini/antigravity-cli"
OC_MODEL="${OC_MODEL:-opencode/nemotron-3.5-lightning-free}"
AGY_MODEL="${AGY_MODEL:-gemini-4-hydrogen}"
AGY_TRUST_SCRATCH="${AGY_TRUST_SCRATCH:-0}"
FAILS=0

pass() { echo "PASS $1${2:+: $2}"; }
fail() { echo "FAIL $1: $2"; FAILS=$((FAILS + 1)); }
skip() { echo "SKIP $1: $2"; }

within() { local s="$1"; shift; perl -e 'alarm shift; exec @ARGV' "$s" "$@"; }

clean() {
  local s="$1"; shift
  env -u ANTHROPIC_API_KEY -u GEMINI_API_KEY -u GOOGLE_API_KEY -u GOOGLE_GEMINI_BASE_URL \
    perl -e 'alarm shift; exec @ARGV' "$s" "$@"
}

scratch_repo() {
  rm -rf "$1"
  mkdir -p "$1"
  (cd "$1" && git init -q && echo "hello dummy" >dummy.txt && git add dummy.txt &&
    git -c user.name=live -c user.email=live@example.invalid commit -qm init)
}

tui_screen() {
  local s="$1" out="$2"; shift 2
  env -u ANTHROPIC_API_KEY -u GEMINI_API_KEY -u GOOGLE_API_KEY -u GOOGLE_GEMINI_BASE_URL \
    python3 -I -c '
import fcntl, os, pty, re, select, signal, struct, sys, termios, time
secs, out, cmd = float(sys.argv[1]), sys.argv[2], sys.argv[3:]
pid, fd = pty.fork()
if pid == 0:
    os.execvp(cmd[0], cmd)
fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", 50, 160, 0, 0))
trust = os.environ.get("AGY_TRUST_SCRATCH") == "1"
buf, end = b"", time.time() + secs
while time.time() < end:
    if select.select([fd], [], [], 0.5)[0]:
        try:
            d = os.read(fd, 65536)
        except OSError:
            break
        if not d:
            break
        buf += d
        if trust and b"trust the contents" in buf:
            time.sleep(0.5)
            os.write(fd, b"\r")
            trust = False
os.kill(pid, signal.SIGTERM)
time.sleep(1)
try:
    os.kill(pid, signal.SIGKILL)
except OSError:
    pass
t = buf.decode("utf8", "replace")
open(out, "w").write(re.sub(r"\x1b\[[0-9;?<>=]*[a-zA-Z~]|\x1b\][^\x07]*\x07", "", t))
' "$s" "$out" "$@" </dev/null >/dev/null 2>&1 || true
}

json_get() { python3 -c 'import json,sys; t=sys.stdin.read(); print(json.loads(t[t.index("{"):]).get(sys.argv[1], ""))' "$1"; }

if ! command -v agy >/dev/null 2>&1; then
  skip agy "agy is not installed (curl -fsSL https://antigravity.google/cli/install.sh | bash)"
elif grep -q "sign in" <<<"$(clean 60 agy models 2>&1 || true)"; then
  skip agy "agy has no login: run agy once and finish the Google sign-in"
else
  AGY_VERSION="$(agy --version 2>&1 | head -1)"
  pass agy-version "$AGY_VERSION"

  HELP="$(agy --help 2>&1)"
  missing=""
  for f in --prompt-interactive --model --effort --mode --sandbox --dangerously-skip-permissions --conversation; do
    grep -q -- "^ *$f " <<<"$HELP" || missing="$missing $f"
  done
  if [ -z "$missing" ]; then pass agy-flags "all 7 adapter flags are in agy --help"; else fail agy-flags "missing:$missing"; fi

  MODELS="$(cd "$ROOT" && clean 60 agy models 2>&1 || true)"
  if grep -q "^$AGY_MODEL-medium" <<<"$MODELS"; then
    pass agy-model "agy models lists $AGY_MODEL-low|medium|high"
  elif grep -qi "auth" <<<"$MODELS"; then
    skip agy-model "agy needs a login: run agy once and finish the Google sign-in"
  else
    fail agy-model "$AGY_MODEL-medium is not in agy models"
  fi

  SETTINGS="$AGY_HOME_DIR/settings.json"
  if [ -f "$SETTINGS" ]; then
    shape="$(python3 -c 'import json,sys; d=json.load(open(sys.argv[1])); t=d.get("trustedWorkspaces"); print("provider" if "modelProvider" in d else "", type(t).__name__, all(isinstance(x,str) for x in t) if isinstance(t,list) else "")' "$SETTINGS")"
    case "$shape" in
      provider*) fail agy-no-api-key "settings.json sets modelProvider: agy may need GEMINI_API_KEY" ;;
      *) pass agy-no-api-key "settings.json has no modelProvider" ;;
    esac
    case "$shape" in
      *"list True") pass agy-trust-store "trustedWorkspaces is a list of path strings" ;;
      *) fail agy-trust-store "trustedWorkspaces is not a list of strings ($shape)" ;;
    esac
  else
    skip agy-trust-store "no $SETTINGS: run agy once"
  fi

  REPO="$SCR/agy"
  scratch_repo "$REPO"
  trusted() { [ -f "$SETTINGS" ] && python3 -c 'import json,sys; d=json.load(open(sys.argv[1])); sys.exit(0 if sys.argv[2] in d.get("trustedWorkspaces",[]) else 1)' "$SETTINGS" "$REPO" 2>/dev/null; }
  PRE_TRUSTED=0
  if trusted; then PRE_TRUSTED=1; fi
  first="$(cd "$REPO" && clean 180 agy --model "$AGY_MODEL" --effort medium \
    -p "Remember the word ZEBRA. Reply with the single word PONG." --output-format json 2>/dev/null || true)"
  CID="$(json_get conversation_id <<<"$first" 2>/dev/null || true)"
  if [ "$(json_get status <<<"$first" 2>/dev/null || true)" = "SUCCESS" ] && [ -n "$CID" ]; then
    pass agy-turn "--model $AGY_MODEL --effort medium: SUCCESS, conversation_id minted by agy"
    again="$(cd "$REPO" && clean 180 agy --model "$AGY_MODEL" --effort medium --conversation "$CID" \
      -p "Which word did I ask you to remember? Reply with that word only." --output-format json 2>/dev/null || true)"
    if grep -q ZEBRA <<<"$(json_get response <<<"$again" 2>/dev/null || true)" &&
      [ "$(json_get conversation_id <<<"$again" 2>/dev/null || true)" = "$CID" ]; then
      pass agy-resume "--conversation <id> keeps the id and recalls the first turn"
    else
      fail agy-resume "the resumed turn did not recall the word"
    fi
    plan="$(cd "$REPO" && clean 180 agy --model "$AGY_MODEL" --effort low --mode plan -p "Reply OK." --output-format json 2>/dev/null || true)"
    if [ "$(json_get status <<<"$plan" 2>/dev/null || true)" = "SUCCESS" ]; then
      pass agy-mode-plan "--mode plan is accepted"
    else
      fail agy-mode-plan "--mode plan failed"
    fi
    if [ "$PRE_TRUSTED" = "1" ]; then
      skip agy-print-no-trust "the scratch repo was trusted before this run (AGY_TRUST_SCRATCH=1)"
    elif trusted; then
      fail agy-print-no-trust "print mode added the scratch repo to trustedWorkspaces"
    else
      pass agy-print-no-trust "print mode runs in an untrusted directory and records no trust"
    fi

    if [ "$AGY_TRUST_SCRATCH" = "1" ] || trusted; then
      # shellcheck disable=SC2016 # $1 and $@ expand in the child sh, not here
      tui_screen 45 "$SCR/agy-resume.txt" sh -c 'cd "$1" && shift && exec "$@"' _ "$REPO" \
        agy --model "$AGY_MODEL" --effort low --conversation "$CID" \
        --prompt-interactive "What is 17 times 23? Reply with the number only."
      # shellcheck disable=SC2016 # $1 and $@ expand in the child sh, not here
      tui_screen 30 "$SCR/agy-control.txt" sh -c 'cd "$1" && shift && exec "$@"' _ "$REPO" \
        agy --model "$AGY_MODEL" --effort low --conversation "$CID"
      if ! grep -q ZEBRA "$SCR/agy-control.txt"; then
        skip agy-resume-prompt "control failed: the resumed TUI did not show the first turn"
      elif grep -q 391 "$SCR/agy-resume.txt" && grep -q "17 times 23" "$SCR/agy-control.txt"; then
        pass agy-resume-prompt "--prompt-interactive beside --conversation runs as a new turn of that conversation"
      else
        fail agy-resume-prompt "--prompt-interactive beside --conversation is ignored; drop it from the resume argv (as for opencode)"
      fi
    else
      skip agy-resume-prompt "the TUI asks to trust the scratch repo; run with AGY_TRUST_SCRATCH=1"
    fi
  else
    skip agy-turn "agy print mode did not succeed (log in: run agy once)"
  fi

  bad="$(cd "$REPO" && clean 60 agy --model gemini-3-1-pro --effort low -p "x" --output-format json 2>/dev/null || true)"
  if grep -q "not supported" <<<"$(json_get error <<<"$bad" 2>/dev/null || true)"; then
    pass agy-effort-refusal "agy refuses --effort for an id it does not list (gemini-3-1-pro)"
  else
    skip agy-effort-refusal "agy accepted or did not answer"
  fi

  bare="$(cd "$REPO" && clean 60 agy --model "$AGY_MODEL" -p "x" --output-format json 2>/dev/null || true)"
  if grep -q "requires --effort" <<<"$(json_get error <<<"$bare" 2>/dev/null || true)"; then
    skip agy-bare-model "agy refuses a bare model id without --effort (pre-1.4.0 behavior); the roster rule still holds"
  else
    pass agy-bare-model "agy accepts a bare model id; the roster still requires effort"
  fi

  usage="$(find "$AGY_HOME_DIR" -maxdepth 3 \( -iname '*usage*' -o -iname '*quota*' \) 2>/dev/null | head -3)"
  if [ -n "$usage" ]; then
    fail agy-no-usage-file "a usage file now exists; add a reader (U-60): $usage"
  else
    pass agy-no-usage-file "no usage or quota file under ~/.gemini/antigravity-cli ($AGY_VERSION)"
  fi

  if [ "${AGY_READ_CACHE:-0}" = "1" ] && [ -f "$AGY_HOME_DIR/cache/last_conversations.json" ]; then
    kind="$(python3 -c 'import json,sys; d=json.load(open(sys.argv[1])); v=d.get(sys.argv[2]); print(type(v).__name__)' "$AGY_HOME_DIR/cache/last_conversations.json" "$REPO")"
    case "$kind" in
      str | dict) pass agy-cache-format "last_conversations.json maps the scratch repo to a $kind" ;;
      *) fail agy-cache-format "no entry for the scratch repo ($kind)" ;;
    esac
  else
    skip agy-cache-format "set AGY_READ_CACHE=1 to read last_conversations.json"
  fi
  skip agy-fleet-spawn "needs a fleet and a trusted directory; see docs/live-checks/harnesses.md"
fi

if ! command -v opencode >/dev/null 2>&1; then
  skip opencode "opencode is not installed"
else
  pass opencode-version "$(opencode --version 2>&1 | head -1)"
  REPO="$SCR/opencode"
  scratch_repo "$REPO"
  export OPENCODE_DISABLE_EXTERNAL_SKILLS=1
  user_turns() {
    (cd "$REPO" && opencode export "$1" 2>/dev/null) | python3 -c 'import json,sys; t=sys.stdin.read(); d=json.loads(t[t.index("{"):]); print(sum(1 for m in d.get("messages",[]) if m.get("info",{}).get("role")=="user"))'
  }
  sessions() {
    (cd "$REPO" && opencode session list --format json 2>/dev/null) | python3 -c 'import json,sys; t=sys.stdin.read().strip() or "[]"; [print(r["id"]) for r in json.loads(t) if r.get("directory")==sys.argv[1]]' "$REPO"
  }
  tui() {
    local s="$1"; shift
    local sp oc=""
    cd "$REPO" || return 0
    clean "$s" script -q /dev/null opencode --pure -m "$OC_MODEL" "$@" </dev/null >/dev/null 2>&1 &
    sp=$!
    cd - >/dev/null || true
    for _ in $(seq 1 50); do
      oc="$(pgrep -P "$sp" 2>/dev/null | head -1)"
      [ -n "$oc" ] && break
      sleep 0.2
    done
    wait "$sp" 2>/dev/null || true
    if [ -n "$oc" ]; then kill "$oc" 2>/dev/null || true; fi
  }

  (cd "$REPO" && clean 120 opencode run --pure -m "$OC_MODEL" "Reply with the single word PONG." </dev/null >"$SCR/opencode-run.log" 2>&1) || true
  SID="$(sessions | head -1)"
  if [ -z "$SID" ]; then
    skip opencode-resume-prompt "opencode run made no session (no network or no free tier)"
  else
    before="$(user_turns "$SID")"
    CTRL=(--prompt "Reply with the single word CHERRY.")
    tui 360 "${CTRL[@]}" &
    tpid=$!
    control=""; seen=""; startup=360; t0=$SECONDS
    while [ $((SECONDS - t0)) -lt 360 ] && [ -z "$control" ]; do
      sleep 10
      for s in $(sessions); do
        [ "$s" = "$SID" ] && continue
        seen=yes
        if (cd "$REPO" && opencode export "$s" 2>/dev/null) | grep -q CHERRY; then control=yes; fi
      done
      [ -n "$control" ] && startup=$((SECONDS - t0))
    done
    tui_stop "${CTRL[@]}"
    wait "$tpid" 2>/dev/null || true
    if [ -z "$seen" ]; then
      skip opencode-resume-prompt "opencode TUI made no session in 360 s (startup stall); $(uptime)"
    elif [ -z "$control" ]; then
      skip opencode-resume-prompt "control failed: a fresh TUI --prompt did not arrive"
    else
      tui $((startup + 45)) --session "$SID" --prompt "Reply with the single word BANANA."
      sleep 2
      after="$(user_turns "$SID")"
      if [ "$after" = "$before" ]; then
        pass opencode-resume-prompt "--prompt beside --session is ignored ($before user turns before and after, after ${startup} s of startup); a fresh --prompt arrives"
      else
        fail opencode-resume-prompt "--prompt beside --session now arrives; type nothing on a resume (resume_prompt_typed)"
      fi
    fi
  fi
fi

if ! command -v prime-agent >/dev/null 2>&1; then
  skip prime-status "prime-agent is not installed"
else
  PV="$(prime-agent --version 2>&1 | head -1)"
  PDIR="$SCR/prime"
  rm -rf "$PDIR"
  mkdir -p "$PDIR/prime-agent-$(id -u)" "$PDIR/agent" "$PDIR/sessions"
  chmod 700 "$PDIR/prime-agent-$(id -u)"
  PSOCK="$PDIR/prime-agent-$(id -u)/d.sock"
  (sleep 60 | PRIME_AGENT_CODING_AGENT_DIR="$PDIR/agent" clean 60 \
    script -q /dev/null prime-agent --no-skills --no-themes \
    --daemon-socket "$PSOCK" --session-dir "$PDIR/sessions" >"$PDIR/tui.log" 2>&1) &
  PTUI=$!
  for _ in $(seq 1 30); do [ -S "$PSOCK" ] && break; sleep 1; done
  PST="$(TMPDIR="$PDIR/" prime-agent status --json 2>&1 || true)"
  PSTOP="$(TMPDIR="$PDIR/" clean 30 prime-agent shutdown --force --json 2>&1 || true)"
  PDPID="$(printf '%s' "$PST" | sed -n 's/.*"pid": *\([0-9][0-9]*\).*/\1/p' | head -1)"
  if [ -n "$PDPID" ]; then kill "$PDPID" 2>/dev/null || true; fi
  kill "$PTUI" 2>/dev/null || true
  wait "$PTUI" 2>/dev/null || true
  if ! [ -S "$PSOCK" ]; then
    skip prime-status "prime-agent $PV started no daemon on $PSOCK within 30 s"
  elif printf '%s' "$PST" | grep -q "\"socketPath\": \"$PSOCK\"" &&
    printf '%s' "$PST" | grep -q '"pid": [0-9]' &&
    ! printf '%s' "$PST" | grep -qE 'startedAt|startTime' &&
    printf '%s' "$PSTOP" | grep -q "\"socketPath\": \"$PSOCK\"" &&
    printf '%s' "$PSTOP" | grep -q '"failed": \[\]'; then
    pass prime-status "prime-agent $PV: TMPDIR-scoped status --json has pid, socketPath, no start time; scoped shutdown --force --json stopped it"
  else
    fail prime-status "prime-agent $PV changed its status or shutdown record; re-check may_stop (U-63) and Daemon::finish. status: $PST shutdown: $PSTOP"
  fi
fi

if ! command -v pi >/dev/null 2>&1; then
  skip pi-version "pi is not installed"
elif out="$(within 30 pi --version 2>&1)"; then
  pass pi-version "pi $out on node $(node --version 2>&1)"
else
  fail pi-version "pi --version failed: $(head -1 <<<"$out"); add the HORCH_PI_BIN wrapper (U-30 Q1)"
fi

for h in claude codex agy pi; do
  if ! command -v "$h" >/dev/null 2>&1; then
    skip "$h" "not installed"
  elif bash "$ROOT/scripts/live/hooks-$h.sh" --strict; then
    pass "hooks-$h" "each step of scripts/live/hooks-$h.sh passed"
  else
    fail "hooks-$h" "a step of scripts/live/hooks-$h.sh failed; read its lines above"
  fi
done
for h in opencode prime; do
  bin="$h"
  if [ "$h" = prime ]; then bin=prime-agent; fi
  if command -v "$bin" >/dev/null 2>&1; then
    skip "hooks-$h" "no native hooks; only the ledger events run there"
  else
    skip "$h" "not installed"
  fi
done

rm -rf "$SCR/agyhome"
exit $((FAILS > 0))
