#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"
source "$(dirname "$0")/../green-web-app.oracle/lib/need-chrome.sh"

need_chrome wf-create-website
page_has_a_wrong_address() {
    echo '<img src="100%.png" alt="">' >>"$1/site/index.html"
    rm "$1/site/robots.txt"
}

selftest_fault green-website wf-create-website page_has_a_wrong_address robots.txt || exit 1
selftest green-website wf-create-website \
    claims no-other-number main-action no-horizontal-scroll robots.txt sitemap.xml llms.txt
