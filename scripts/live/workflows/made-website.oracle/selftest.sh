#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"
source "$(dirname "$0")/../green-web-app.oracle/lib/need-chrome.sh"

need_chrome wf-improve-website
export HORCH_FIRE_SNAPSHOTS="$WORKFLOWS/green-website.oracle/solution"
selftest made-website wf-improve-website contrast title-and-description image-weight
