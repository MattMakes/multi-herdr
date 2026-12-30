#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

seed_greenfield tiny-domain wf-ddd-design "$1" "$2"
