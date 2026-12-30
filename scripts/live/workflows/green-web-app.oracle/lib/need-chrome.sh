#!/usr/bin/env bash

need_chrome() {
    command -v node >/dev/null || selftest_skip "$1" node
    node --input-type=module -e 'const { chromePath } = await import(process.argv[1]); process.exit(chromePath() ? 0 : 1)' \
        "$WORKFLOWS/green-web-app.oracle/lib/chrome.mjs" || selftest_skip "$1" chrome
}
