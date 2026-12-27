#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

seed_greenfield green-create-app wf-create-app "$1" "$2"
