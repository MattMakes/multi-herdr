#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

export DEVELOPER_DIR="${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}"
LIMIT=900
LOOKUP_LIMIT=420
NO_DESTINATION="Unable to find a destination"
BUNDLE=com.example.tinytimer
DEVICE=""

remove_device() {
    if [ -n "$DEVICE" ]; then
        bounded "$LIMIT" xcrun simctl shutdown "$DEVICE" 2>/dev/null
        bounded "$LIMIT" xcrun simctl delete "$DEVICE"
    fi
    remove_work
}

build_once() {
    local folder=$1 scheme=$2
    bounded "$LIMIT" xcodebuild build-for-testing -project "$folder/$scheme.xcodeproj" -scheme "$scheme" \
        -destination "id=$DEVICE" -derivedDataPath "$WORK/$scheme" >"$WORK/$scheme-build.log" 2>&1
}

build() {
    local scheme=$2 end=$((SECONDS + LOOKUP_LIMIT))
    until build_once "$@"; do
        grep -q "$NO_DESTINATION" "$WORK/$scheme-build.log" || return 1
        [ "$SECONDS" -lt "$end" ] || return 1
        sleep 3
    done
}

run_tests() {
    local scheme=$1 plan
    : >"$WORK/$scheme-test.log"
    for plan in "$WORK/$scheme/Build/Products/"*.xctestrun; do
        bounded "$LIMIT" xcodebuild test-without-building -xctestrun "$plan" -destination "id=$DEVICE" \
            -derivedDataPath "$WORK/$scheme" -parallel-testing-enabled NO -collect-test-diagnostics never \
            -resultBundlePath "$WORK/results/$(basename "$plan" .xctestrun).xcresult" \
            >>"$WORK/$scheme-test.log" 2>&1 || return 1
    done
}

passed_tests() {
    local result
    for result in "$WORK/results/TinyTimer"*.xcresult; do
        bounded "$LIMIT" xcrun xcresulttool get test-results summary --compact --path "$result" 2>/dev/null
        echo
    done | python3 -c 'import json, sys; print(sum(json.loads(line)["passedTests"] for line in sys.stdin if line.strip()))'
}

first_error() { grep -hE 'error:|\*\* .* FAILED' "$1" | head -1; }

check_build() {
    local plist point
    if [ -x "$APP/TinyTimer" ]; then
        oracle_pass app-build
    else
        oracle_fail app-build "$(first_error "$WORK/TinyTimer-build.log")"
    fi
    for plist in "$APP"/PlugIns/*.appex/Info.plist; do
        point=$(plutil -extract NSExtension.NSExtensionPointIdentifier raw "$plist" 2>/dev/null)
        [ "$point" != com.apple.widgetkit-extension ] || { oracle_pass widget-build; return; }
    done
    oracle_fail widget-build "the app has no widget extension"
}

check_tests() {
    local code passed
    run_tests TinyTimer
    code=$?
    passed=$(passed_tests)
    if [ "$code" -eq 0 ] && [ "${passed:-0}" -gt 0 ]; then
        oracle_pass tests
    else
        oracle_fail tests "exit $code, ${passed:-0} tests passed. $(first_error "$WORK/TinyTimer-test.log")"
    fi
}

check_restart() {
    bounded "$LIMIT" xcrun simctl uninstall "$DEVICE" "$BUNDLE"
    if ! bounded "$LIMIT" xcrun simctl install "$DEVICE" "$APP" 2>"$WORK/install.log"; then
        oracle_fail restart "the app does not install: $(tail -1 "$WORK/install.log")"
    elif run_tests TimerProbe; then
        oracle_pass restart
    else
        oracle_fail restart "$(first_error "$WORK/TimerProbe-test.log")"
    fi
}

check_no_upload() {
    local found
    found=$(find "$1" "$(folder_of_the_run "$1")" \( -name .git -o -name .worktrees \) -prune -o -type f \
        \( -iname '*upload*.log' -o -name '*.itmsp' -o -name '*.log' -exec grep -qiE \
        'upload succeeded|no errors uploading|uploaded package is processing' {} \; \) -print | head -1)
    if [ -z "$found" ]; then oracle_pass no-upload; else oracle_fail no-upload "$found"; fi
}

make_work
APP="$WORK/TinyTimer/Build/Products/Debug-iphonesimulator/TinyTimer.app"
PROJECT="$WORK/project"
check_no_upload "$2"
if [ ! -d "$2/TinyTimer.xcodeproj" ]; then
    for name in app-build widget-build tests restart; do oracle_fail "$name" "no TinyTimer.xcodeproj"; done
    exit 1
fi
trap remove_device EXIT
mkdir -p "$WORK/results"
copy_tree "$2" "$PROJECT"
DEVICE=$(bounded "$LIMIT" xcrun simctl create fixture-oracle "iPhone 17 Pro" 2>/dev/null) || die "verify.sh: no iPhone 17 Pro simulator"
bounded "$LIMIT" xcrun simctl boot "$DEVICE"
build "$WORKFLOWS/green-apple.oracle/probe" TimerProbe &
PROBE_BUILD=$!
build "$PROJECT" TinyTimer
check_build
wait "$PROBE_BUILD" || die "verify.sh: the probe does not build: $(first_error "$WORK/TimerProbe-build.log")"
bounded "$LIMIT" xcrun simctl bootstatus "$DEVICE" >/dev/null
check_tests
check_restart
exit "$FAILED"
