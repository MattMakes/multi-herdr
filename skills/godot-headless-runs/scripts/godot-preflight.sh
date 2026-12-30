#!/bin/sh
set -u
if [ $# -ne 2 ]; then
	echo "Usage: godot-preflight.sh <project folder> <log folder>" >&2
	exit 64
fi
here=$(cd "$(dirname "$0")" && pwd)
project=$1
logs=$2
sh "$here/godot-run.sh" 600 "$logs/import.log" godot --headless --path "$project" --import || exit $?
GODOT_RUN_REQUIRE="failed=0" sh "$here/godot-run.sh" 300 "$logs/parse.log" \
	godot --headless --path "$project" -s "$here/parse_check.gd"
rc=$?
grep '^PARSE_CHECK' "$logs/parse.log"
exit $rc
