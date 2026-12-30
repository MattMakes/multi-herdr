#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

seed_greenfield green-backend wf-backend-service "$1" "$2"
