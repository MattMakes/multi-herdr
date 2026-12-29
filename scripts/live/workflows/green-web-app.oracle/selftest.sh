#!/usr/bin/env bash
source "$(dirname "$0")/lib/common.sh"
source "$(dirname "$0")/lib/need-chrome.sh"

LIB="$WORKFLOWS/green-web-app.oracle/lib"
JUDGE_A_CLONE=1

answers_once() {
    cp "$WORKFLOWS/green-web-app.oracle/faults/answer-once.mjs" "$1/server.mjs"
    echo 'exit 1' >"$1/scripts/check.sh"
}

chrome_is_no_program() {
    : >"$WORK/no-program"
    export HORCH_BROWSER_CHROME="$WORK/no-program"
}

page_is_late() {
    local page="$1/public/index.html"
    perl -0pi -e 's/^  form\.reset/  await new Promise((done) => setTimeout(done, 300));\n  form.reset/m;
        s/^show\(\);/const add = form.querySelector("button");\nadd.disabled = true;\nform.oninput = () => setTimeout(() => { add.disabled = false; }, 100);\nshow();/m' "$page"
    grep -q "setTimeout(done, 300)" "$page" && grep -q "add.disabled = false" "$page"
}

error_without_text_is_a_fault() (
    found=$(node --input-type=module -e '
        const { check } = await import(process.argv[1]);
        await check("no-text", () => Promise.reject(new Error("")));
        await check("no-promise", () => { throw new Error("thrown") });
        await check("2-lines", async () => "first\nORACLE second: pass");' "$LIB/report.mjs" 2>&1)
    [ "$found" = $'ORACLE no-text: fail Error\nORACLE no-promise: fail thrown\nORACLE 2-lines: fail first ORACLE second: pass' ] ||
        selftest_stop report "$found"
    echo "SELFTEST report: pass"
)

start_a_tree() {
    ORACLE_RUN="$WORK" bounded "$1" node -e '
        const { spawn } = require("node:child_process");
        const wait = ["-e", "setTimeout(() => {}, 60_000)"];
        spawn(process.execPath, wait, { detached: true, stdio: "ignore" });
        spawn(process.execPath, wait, { stdio: "ignore" });
        console.log("started");'
}

wait_for_no_process() {
    local tries
    for tries in 1 2 3 4 5 6 7 8 9 10; do
        [ -n "$(processes_of_run)" ] || return 0
        sleep 0.5
    done
    selftest_stop bounded "$1, try $tries: $(processes_of_run)"
}

bounded_stops_each_process() (
    make_work
    start_a_tree 2 >"$WORK/log"
    [ $? -eq "$LIMIT_PASSED" ] || selftest_stop bounded "the limit gives another exit code"
    wait_for_no_process "these processes stay after the limit"
    bash -c "$(declare -f bounded start_a_tree); WORKFLOWS='$WORKFLOWS' WORK='$WORK'; start_a_tree 60; true" >"$WORK/log" &
    until grep -q started "$WORK/log"; do
        kill -0 $! 2>/dev/null || selftest_stop bounded "the tree did not start"
        sleep 0.1
    done
    kill -KILL $!
    wait $! 2>/dev/null
    wait_for_no_process "these processes stay after the end of the caller"
    [ "$(bounded 10 sh -c 'echo text; exit 7'; echo $?)" = $'text\n7' ] ||
        selftest_stop bounded "the output or the exit code is lost"
    echo "SELFTEST bounded: pass"
)

need_chrome wf-web-app
FAULTS=0
error_without_text_is_a_fault || FAULTS=1
bounded_stops_each_process || FAULTS=1
selftest_fault green-web-app wf-web-app answers_once add tick remove restart check-script || FAULTS=1
selftest_fault green-web-app wf-web-app chrome_is_no_program add tick remove restart || FAULTS=1
selftest_good green-web-app wf-web-app page_is_late || FAULTS=1
[ "$FAULTS" -eq 0 ] || exit 1
selftest green-web-app wf-web-app add tick remove restart check-script
