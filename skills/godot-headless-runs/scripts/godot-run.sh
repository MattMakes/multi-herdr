#!/bin/sh
set -u
if [ $# -lt 3 ]; then
	echo "Usage: godot-run.sh <seconds> <log file> <command> [args...]" >&2
	echo "Example: godot-run.sh 300 /tmp/probe.log godot --headless --path game -s /abs/tools/probe.gd" >&2
	exit 64
fi
limit=$1
log=$2
shift 2
case $log in
	/*) ;;
	*) log="$(pwd)/$log" ;;
esac
perl -e 'alarm shift; exec @ARGV or die "exec failed: $!\n"' "$limit" "$@" >"$log" 2>&1
rc=$?
markers='SCRIPT ERROR|Parse Error|Identifier not found|Could not find type|Failed to load script|No loader found'
if [ $rc -eq 142 ]; then
	echo "godot-run.sh: ALARM after ${limit}s. Log: $log" >&2
	rc=124
fi
if grep -E -q "$markers" "$log"; then
	echo "godot-run.sh: error markers in $log:" >&2
	grep -E -n "$markers" "$log" | head -n 5 >&2
	[ $rc -eq 0 ] && rc=3
fi
if [ $rc -eq 0 ] && [ -n "${GODOT_RUN_REQUIRE:-}" ] && ! grep -F -q "$GODOT_RUN_REQUIRE" "$log"; then
	echo "godot-run.sh: required text not found in $log: $GODOT_RUN_REQUIRE" >&2
	rc=4
fi
if grep -F -q "leaked at exit" "$log"; then
	echo "godot-run.sh: note: the log reports objects leaked at exit" >&2
fi
exit $rc
