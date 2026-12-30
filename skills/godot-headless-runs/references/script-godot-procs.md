# Script: godot-procs.sh

Usage: `sh godot-procs.sh [path fragment]`

The process lister lists the running Godot processes with the pid, the elapsed time, the working folder and the command line. With a path fragment, it marks each process whose command line or working folder holds the fragment with `MINE`, and every other process with `OTHER`. It matches the process name, not the command text, so it never lists itself or a grep. Read each line before you stop a process, and stop only your own.

To use it in a project, copy `scripts/godot-procs.sh` of this skill. Check the copy: `sh godot-procs.sh /tmp` lists 0 or more lines.
