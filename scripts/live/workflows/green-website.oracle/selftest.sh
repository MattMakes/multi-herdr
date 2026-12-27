#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"
source "$(dirname "$0")/../green-web-app.oracle/lib/need-chrome.sh"

need_chrome wf-create-website
selftest green-website wf-create-website \
    claims no-other-number main-action no-horizontal-scroll robots.txt sitemap.xml llms.txt
