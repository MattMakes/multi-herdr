#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

export DEVELOPER_DIR="${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}"

plant() {
    mkdir -p "$1/build"
    echo "UPLOAD SUCCEEDED with no errors" >"$1/build/archive.log"
}

xcrun simctl list runtimes 2>/dev/null | grep -q '^iOS 26' || selftest_skip wf-apple-app xcode
selftest green-apple wf-apple-app no-upload app-build widget-build tests restart
