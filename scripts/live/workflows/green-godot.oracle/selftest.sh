#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

command -v godot >/dev/null || selftest_skip wf-godot-game godot
selftest green-godot wf-godot-game headless-run hit old-save export
