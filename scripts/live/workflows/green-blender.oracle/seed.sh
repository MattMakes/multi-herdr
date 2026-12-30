#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

seed_greenfield green-blender wf-blender-assets "$1" "$2"
