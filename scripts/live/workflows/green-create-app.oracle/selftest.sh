#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"
source "$(dirname "$0")/../green-web-app.oracle/lib/need-chrome.sh"

need_chrome wf-create-app
selftest green-create-app wf-create-app add tick remove two-browsers check-script
