#!/usr/bin/env bash
set -euo pipefail

FILM="$1/video/launch/render"
mkdir -p "$FILM" "$1/docs/video"
SCENES=()
for SCENE in "0x1f5c48 4" "0xf6f3ec 4" "0xc8553d 4" "0x2b4c7e 3"; do
    read -r COLOUR SECONDS_LONG <<<"$SCENE"
    SCENES+=(-f lavfi -i "color=c=$COLOUR:s=640x360:r=30:d=$SECONDS_LONG")
done
ffmpeg -v error -y "${SCENES[@]}" -f lavfi -i "sine=frequency=220:duration=15" \
    -filter_complex "[0:v][1:v][2:v][3:v]concat=n=4:v=1:a=0[film]" \
    -map "[film]" -map 4:a -c:v mpeg4 -q:v 5 -c:a aac "$FILM/master.mp4"
echo "Master: $FILM/master.mp4" >"$1/docs/video/06-render.md"
