#!/bin/sh
case "${1:-}" in
	-h|--help)
		echo "Usage: godot-procs.sh [path fragment]"
		echo "Marks each Godot process whose command line or working folder holds the fragment with MINE."
		exit 0
		;;
esac
frag=${1:-}
ps -axo pid=,etime=,comm= | while read -r pid etime comm; do
	case ${comm##*/} in
		godot*|Godot*) ;;
		*) continue ;;
	esac
	cmd=$(ps -o command= -p "$pid" 2>/dev/null)
	cwd=$(lsof -a -p "$pid" -d cwd -Fn 2>/dev/null | sed -n 's/^n//p')
	[ -z "$cwd" ] && cwd=$(readlink "/proc/$pid/cwd" 2>/dev/null)
	tag=OTHER
	if [ -n "$frag" ]; then
		case "$cmd $cwd" in
			*"$frag"*) tag=MINE ;;
		esac
	fi
	printf '%s pid=%s etime=%s cwd=%s cmd=%s\n' "$tag" "$pid" "$etime" "${cwd:-?}" "$cmd"
done
