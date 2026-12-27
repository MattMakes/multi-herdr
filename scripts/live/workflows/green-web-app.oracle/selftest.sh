#!/usr/bin/env bash
source "$(dirname "$0")/lib/common.sh"
source "$(dirname "$0")/lib/need-chrome.sh"

need_chrome wf-web-app
selftest green-web-app wf-web-app add tick remove restart check-script
