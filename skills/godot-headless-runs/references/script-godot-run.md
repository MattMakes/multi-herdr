# Script: godot-run.sh

Usage: `sh godot-run.sh <seconds> <log file> <command> [args...]`

The run wrapper runs 1 command under a hard alarm. It uses perl for the alarm, because macOS has no `timeout` command. It writes stdout and stderr to a log file with an absolute path. Then it scans the log for the error lines that a headless Godot run prints but does not turn into an exit code. Set `GODOT_RUN_REQUIRE` to a text that the log must hold, for example the summary line of the tool. The exit code is 124 when the alarm stopped the command, 3 when the log holds an error marker, and 4 when the required text is missing.

A failed command keeps its own exit code. The alarm sits on the command itself, so a wait before the call does not use up its time.

To use it in a project, copy `scripts/godot-run.sh` of this skill. Check the copy: `sh godot-run.sh 5 /tmp/run-smoke.log true` exits 0.
