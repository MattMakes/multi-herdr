#!/bin/bash
set -euo pipefail

usage() {
  cat <<'TXT'
Usage: capture.sh <project> <scene> <seconds> <out.avi|out.png> [options] [-- <game arguments>]

Runs one Godot scene in a real window and records it.
  out.avi   a Movie Maker video of the scene
  out.png   one lossless image of the viewport at <seconds>

  <project>          folder that holds project.godot (imported)
  <scene>            res://path.tscn, or a path inside the project

Options:
  --inputs FILE      JSON list of timed inputs (format: input_driver.gd, SKILL.md)
  --size WxH         window and frame size; default: the project setting
  --fps N            fixed frame rate, default 60
  --limit SECONDS    wall-clock limit, default 4 x <seconds> + 60
  --home DIR         private HOME with a staged save; default: a new temp folder
  --renderer NAME    forward_plus, mobile or gl_compatibility

Writes <out>.log, and <out>.pid while Godot runs. Set GODOT_PATH to select the engine.
During the run it adds settings to override.cfg. It restores the file at the end.

Exit: 0 pass, 1 Godot failed, 2 bad input, 3 script or shader error in the log,
      4 another capture holds the window lock, 5 time limit, 6 output missing or short
TXT
}

die() { printf 'capture: %s\n' "$2" >&2; exit "$1"; }

abspath() {
  local dir
  dir="$(cd "$(dirname "$1")" 2>/dev/null && pwd -P)" || die 2 "no folder for $1"
  printf '%s/%s\n' "$dir" "$(basename "$1")"
}

is_number() { [[ "$1" =~ ^[0-9]+([.][0-9]+)?$ ]] && awk -v n="$1" 'BEGIN { exit !(n > 0) }'; }

find_engine() {
  local engine="${GODOT_PATH:-}" app=/Applications/Godot.app/Contents/MacOS/Godot
  if [ -z "$engine" ]; then engine="$(command -v godot || true)"; fi
  if [ -z "$engine" ]; then engine="$app"; fi
  [ -x "$engine" ] || die 2 "no Godot engine (GODOT_PATH, godot on PATH, $app)"
  printf '%s\n' "$engine"
}

case "${1:-}" in -h|--help) usage; exit 0 ;; esac
[ $# -ge 4 ] || { usage >&2; exit 2; }
HERE="$(cd "$(dirname "$0")" && pwd -P)"
PROJECT="$(cd "$1" 2>/dev/null && pwd -P)" || die 2 "no project folder $1"
SCENE=$2 SECS=$3
OUT="$(abspath "$4")"
shift 4

INPUTS="" SIZE="" FPS=60 LIMIT="" RUN_HOME="" RENDERER=""
while [ $# -gt 0 ]; do
  if [ "$1" = -- ]; then shift; break; fi
  [ $# -ge 2 ] || die 2 "$1 needs a value"
  case "$1" in
    --inputs) INPUTS="$(abspath "$2")" ;;
    --size) SIZE=$2 ;;
    --fps) FPS=$2 ;;
    --limit) LIMIT=$2 ;;
    --home) mkdir -p "$2"; RUN_HOME="$(cd "$2" && pwd -P)" ;;
    --renderer) RENDERER=$2 ;;
    *) die 2 "unknown option $1" ;;
  esac
  shift 2
done

[ -f "$PROJECT/project.godot" ] || die 2 "no project.godot in $PROJECT"
[ -d "$PROJECT/.godot/imported" ] || die 2 "not imported; import the project first (skill godot-build-verify)"
case "$SCENE" in res://*) ;; *) SCENE="res://$SCENE" ;; esac
[ -f "$PROJECT/${SCENE#res://}" ] || die 2 "no scene $SCENE"
is_number "$SECS" || die 2 "<seconds> must be a number above 0"
[[ "$FPS" =~ ^[1-9][0-9]*$ ]] || die 2 "--fps must be a whole number above 0"
LIMIT="${LIMIT:-$(awk -v s="$SECS" 'BEGIN { print int(4 * s + 60) }')}"
[[ "$LIMIT" =~ ^[1-9][0-9]*$ ]] || die 2 "--limit must be a whole number above 0"
[ -z "$SIZE" ] || [[ "$SIZE" =~ ^[1-9][0-9]*x[1-9][0-9]*$ ]] || die 2 "--size must be WxH"
[ -z "$INPUTS" ] || [ -f "$INPUTS" ] || die 2 "no input file $INPUTS"
case "$OUT" in *.avi|*.png) ;; *) die 2 "the output must end in .avi or .png" ;; esac
ENGINE="$(find_engine)"

FRAMES="$(awk -v s="$SECS" -v f="$FPS" 'BEGIN { n = int(s * f + 0.5); print (n < 1 ? 1 : n) }')"
ARGS=(--path "$PROJECT" --scene "$SCENE" --fixed-fps "$FPS" --windowed)
if [ -n "$RENDERER" ]; then ARGS+=(--rendering-method "$RENDERER"); fi
case "$OUT" in
  *.avi) ARGS+=(--write-movie "$OUT" --quit-after "$FRAMES") ;;
  *.png)
    export CAPTURE_SHOT="$OUT" CAPTURE_SHOT_FRAME="$FRAMES"
    ARGS+=(--disable-vsync --quit-after "$((FRAMES + 120))")
    ;;
esac
export CAPTURE_INPUTS="$INPUTS" CAPTURE_FPS="$FPS"
if [ $# -gt 0 ]; then ARGS+=(-- "$@"); fi

LOCK="${TMPDIR:-/tmp}/horch-godot-capture.lock"
OVERRIDE="$PROJECT/override.cfg" BACKUP="$PROJECT/override.cfg.capture-backup"
MARK='; capture.sh temporary settings'
PID="" TEMP_HOME="" LOCKED=0

restore_override() {
  if [ -f "$BACKUP" ]; then
    mv -f "$BACKUP" "$OVERRIDE"
  elif [ -f "$OVERRIDE" ] && grep -qxF "$MARK" "$OVERRIDE"; then
    rm -f "$OVERRIDE"
  fi
}

stop_godot() {
  [ -n "$PID" ] && kill -0 "$PID" 2>/dev/null || return 0
  kill "$PID" 2>/dev/null || true
  local i
  for i in 1 2 3 4 5 6 7 8 9 10; do
    kill -0 "$PID" 2>/dev/null || return 0
    sleep 0.3
  done
  kill -9 "$PID" 2>/dev/null || true
}

cleanup() {
  stop_godot
  if [ "$LOCKED" -eq 1 ]; then
    restore_override
    rm -f "$OUT.pid" "$LOCK/pid"
    rmdir "$LOCK" 2>/dev/null || true
  fi
  if [ -n "$TEMP_HOME" ]; then rm -rf "$TEMP_HOME"; fi
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

take_lock() {
  if mkdir "$LOCK" 2>/dev/null; then return 0; fi
  local owner
  owner="$(cat "$LOCK/pid" 2>/dev/null || true)"
  [ -n "$owner" ] || return 1
  if kill -0 "$owner" 2>/dev/null; then return 1; fi
  mv "$LOCK" "$LOCK.stale.$$" 2>/dev/null || return 1
  rm -f "$LOCK.stale.$$/pid"
  rmdir "$LOCK.stale.$$"
  mkdir "$LOCK" 2>/dev/null
}
take_lock || die 4 "window lock $LOCK is held by PID $(cat "$LOCK/pid" 2>/dev/null || echo unknown)"
LOCKED=1
printf '%s\n' "$$" > "$LOCK/pid"

restore_override
if [ -f "$OVERRIDE" ]; then cp -p "$OVERRIDE" "$BACKUP"; fi
{
  printf '\n%s\n[autoload]\n' "$MARK"
  printf 'CaptureInputDriver="*%s"\n[display]\n' "$HERE/input_driver.gd"
  printf 'window/size/mode=0\nwindow/size/always_on_top=true\nwindow/size/no_focus=true\n'
  if [ -n "$SIZE" ]; then
    printf 'window/size/window_width_override=%s\n' "${SIZE%x*}"
    printf 'window/size/window_height_override=%s\n' "${SIZE#*x}"
  fi
} >> "$OVERRIDE"

if [ -z "$RUN_HOME" ]; then
  TEMP_HOME="$(mktemp -d "${TMPDIR:-/tmp}/horch-capture-home.XXXXXX")"
  RUN_HOME="$TEMP_HOME"
fi
rm -f "$OUT"
HOME="$RUN_HOME" XDG_DATA_HOME="$RUN_HOME/xdg/data" XDG_CONFIG_HOME="$RUN_HOME/xdg/config" \
  XDG_CACHE_HOME="$RUN_HOME/xdg/cache" "$ENGINE" "${ARGS[@]}" > "$OUT.log" 2>&1 &
PID=$!
printf '%s\n' "$PID" > "$OUT.pid"
printf 'capture: PID %s, %s frames at %s fps, log %s\n' "$PID" "$FRAMES" "$FPS" "$OUT.log"

deadline=$((SECONDS + LIMIT))
while kill -0 "$PID" 2>/dev/null; do
  if [ "$SECONDS" -ge "$deadline" ]; then die 5 "time limit of $LIMIT s; log: $OUT.log"; fi
  sleep 0.2
done
code=0
wait "$PID" || code=$?
PID=""

if grep -m 10 -nE 'SCRIPT ERROR|Parse Error|SHADER ERROR|CAPTURE ERROR' "$OUT.log" >&2; then
  die 3 "the log has an error; log: $OUT.log"
fi
[ "$code" -eq 0 ] || die 1 "Godot exited $code; log: $OUT.log"
[ -s "$OUT" ] || die 6 "no output $OUT; log: $OUT.log"
if [ "${OUT##*.}" = avi ] && command -v ffprobe >/dev/null; then
  got="$(ffprobe -v error -select_streams v:0 -show_entries stream=nb_frames -of csv=p=0 "$OUT" | tr -d ',')"
  [ "$got" = "$FRAMES" ] || die 6 "$OUT has $got of $FRAMES frames; log: $OUT.log"
fi
printf 'capture: wrote %s\n' "$OUT"
