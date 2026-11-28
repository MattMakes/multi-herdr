#!/bin/bash
set -euo pipefail

usage() {
  cat <<'USAGE'
Record 1 take of a Godot game with Movie Maker, in a real window.

  capture.sh --project DIR --out FILE.avi --seconds N [options] [-- GAME ARGS]

  --project DIR     folder that holds project.godot (import it first)
  --out FILE.avi    absolute path of the take, outside the project
  --seconds N       whole seconds to record; Godot stops with --quit-after N*fps
  --fps N           fixed frame rate (default 60)
  --size WxH        window size, written to a temporary override.cfg (default 1920x1080)
  --scene RES       scene to run (default: the main scene)
  --home DIR        private HOME of the game (default: FILE.avi.home)
  --max-wall N      stop Godot after N wall-clock seconds (default: 20 times --seconds, at least 120)
  --lock DIR        window lock folder (default: /tmp/game-reel-window.lock)
  --lock-wait N     wall-clock seconds to wait for the lock (default 600)
  --dry-run         check the inputs and print the Godot command; open no window
  --help            this text

Engine: GODOT_PATH, then godot on PATH, then /Applications/Godot.app.
Files while it runs: FILE.avi.pid (the Godot PID), <project>/override.cfg.
Log: FILE.avi.log. The script removes the lock, the PID file and override.cfg at exit.

Exit 0: the take is recorded at the requested size. Exit 1: Godot failed, hit the
wall limit, printed SCRIPT ERROR or wrote no frames, or the take has a wrong size
or length. Exit 2: bad input. Exit 3: the lock stayed busy.
USAGE
}

die() { printf 'capture: %s\n' "$1" >&2; exit "${2:-2}"; }

PROJECT="" OUT="" SECONDS_ARG="" FPS=60 SIZE=1920x1080 SCENE="" GAME_HOME="" MAX_WALL=""
LOCK=/tmp/game-reel-window.lock LOCK_WAIT=600 DRY=0
GAME_ARGS=()

need_number() { case "$2" in ''|*[!0-9]*|0*) die "$1 needs a whole number above 0, not '$2'" ;; esac; }

while [ $# -gt 0 ]; do
  case "$1" in
    --help|-h) usage; exit 0 ;;
    --dry-run) DRY=1; shift; continue ;;
    --) shift; GAME_ARGS=("$@"); break ;;
  esac
  [ $# -ge 2 ] || die "$1 is unknown or needs a value; see --help"
  case "$1" in
    --project) PROJECT="$2" ;;
    --out) OUT="$2" ;;
    --seconds) SECONDS_ARG="$2" ;;
    --fps) FPS="$2" ;;
    --size) SIZE="$2" ;;
    --scene) SCENE="$2" ;;
    --home) GAME_HOME="$2" ;;
    --max-wall) MAX_WALL="$2" ;;
    --lock) LOCK="$2" ;;
    --lock-wait) LOCK_WAIT="$2" ;;
    *) die "unknown option $1; see --help" ;;
  esac
  shift 2
done

need_number --seconds "$SECONDS_ARG"
need_number --fps "$FPS"
need_number --lock-wait "$LOCK_WAIT"
W="${SIZE%x*}" H="${SIZE#*x}"
need_number "--size width" "$W"
need_number "--size height" "$H"
if [ -z "$MAX_WALL" ]; then
  MAX_WALL=$((SECONDS_ARG * 20))
  if [ "$MAX_WALL" -lt 120 ]; then MAX_WALL=120; fi
fi
need_number --max-wall "$MAX_WALL"

[ -f "$PROJECT/project.godot" ] || die "no project.godot in '$PROJECT'"
PROJECT="$(cd "$PROJECT" && pwd -P)"
[ -d "$PROJECT/.godot" ] || die "the project is not imported; run godot --headless --path '$PROJECT' --import"
case "$OUT" in /*.avi) ;; *) die "--out must be an absolute path that ends in .avi" ;; esac
case "$OUT" in "$PROJECT"/*) die "--out must be outside the project" ;; esac
[ -n "$GAME_HOME" ] || GAME_HOME="$OUT.home"
case "$GAME_HOME" in /*) ;; *) die "--home must be an absolute path" ;; esac
[ "$GAME_HOME" != "$HOME" ] || die "--home must not be your real HOME: the take could change the player's save"
[ ! -e "$PROJECT/override.cfg" ] || die "$PROJECT/override.cfg exists; move it away first"
command -v ffprobe > /dev/null || die "ffprobe is not on PATH"

ENGINE="${GODOT_PATH:-$(command -v godot || true)}"
[ -n "$ENGINE" ] || ENGINE=/Applications/Godot.app/Contents/MacOS/Godot
[ -x "$ENGINE" ] || die "no Godot engine (GODOT_PATH, godot on PATH, /Applications/Godot.app)"

CMD=("$ENGINE" --path "$PROJECT" --write-movie "$OUT" --fixed-fps "$FPS"
  --quit-after "$((SECONDS_ARG * FPS))" --disable-vsync --resolution "$SIZE")
[ -z "$SCENE" ] || CMD+=("$SCENE")
[ ${#GAME_ARGS[@]} -eq 0 ] || CMD+=(-- "${GAME_ARGS[@]}")

if [ "$DRY" -eq 1 ]; then
  printf 'HOME=%s' "$GAME_HOME"
  printf ' %q' "${CMD[@]}"
  printf '\nlock: %s (wait %s s), wall limit: %s s\n' "$LOCK" "$LOCK_WAIT" "$MAX_WALL"
  exit 0
fi

PID="" LOCKED=0 OVERRIDE=0
cleanup() {
  if [ -n "$PID" ] && kill -0 "$PID" 2> /dev/null; then
    kill "$PID" 2> /dev/null || true
    sleep 2
    kill -9 "$PID" 2> /dev/null || true
  fi
  rm -f "$OUT.pid"
  if [ "$OVERRIDE" -eq 1 ]; then rm -f "$PROJECT/override.cfg"; fi
  if [ "$LOCKED" -eq 1 ]; then rm -f "$LOCK/owner"; rmdir "$LOCK" 2> /dev/null || true; fi
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM HUP

mkdir -p "$(dirname "$OUT")" "$GAME_HOME"
deadline=$(($(date +%s) + LOCK_WAIT))
until mkdir "$LOCK" 2> /dev/null; do
  [ "$(date +%s)" -lt "$deadline" ] || die "lock $LOCK is busy: $(cat "$LOCK/owner" 2> /dev/null || echo 'no owner file')" 3
  sleep 5
done
LOCKED=1
printf 'pid %s project %s\n' "$$" "$PROJECT" > "$LOCK/owner"

OVERRIDE=1
cat > "$PROJECT/override.cfg" <<CFG
[display]

window/size/mode=0
window/size/window_width_override=$W
window/size/window_height_override=$H
window/size/always_on_top=true
window/size/borderless=true
CFG

export HOME="$GAME_HOME"
export XDG_DATA_HOME="$GAME_HOME/xdg/data" XDG_CONFIG_HOME="$GAME_HOME/xdg/config" XDG_CACHE_HOME="$GAME_HOME/xdg/cache"
mkdir -p "$XDG_DATA_HOME" "$XDG_CONFIG_HOME" "$XDG_CACHE_HOME"
rm -f "$OUT"
"${CMD[@]}" > "$OUT.log" 2>&1 &
PID=$!
printf '%s\n' "$PID" > "$OUT.pid"

end=$(($(date +%s) + MAX_WALL))
while kill -0 "$PID" 2> /dev/null; do
  [ "$(date +%s)" -lt "$end" ] || die "Godot passed the wall limit of $MAX_WALL s; see $OUT.log" 1
  sleep 1
done
code=0
wait "$PID" || code=$?
PID=""
[ "$code" -eq 0 ] || die "Godot exit $code; see $OUT.log" 1
if grep -q 'SCRIPT ERROR' "$OUT.log"; then die "SCRIPT ERROR in $OUT.log" 1; fi
[ -s "$OUT" ] || die "Godot wrote no take; see $OUT.log" 1

got="$(ffprobe -v error -select_streams v:0 -count_packets -show_entries stream=width,height,nb_read_packets -of csv=p=0 "$OUT")"
want_frames=$((SECONDS_ARG * FPS))
IFS=, read -r gw gh frames <<< "$got"
printf 'take: %s\nsize: %sx%s, frames: %s of %s\nsave data: %s\n' "$OUT" "$gw" "$gh" "$frames" "$want_frames" "$GAME_HOME"
[ "$gw" = "$W" ] && [ "$gh" = "$H" ] || die "the take is ${gw}x${gh}, not $SIZE" 1
diff=$((want_frames - frames))
[ "${diff#-}" -le 2 ] || die "the take has $frames frames, not $want_frames" 1
