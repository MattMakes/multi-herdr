# 17: Live check of `horch browser` with 1 real Chrome

<!-- horch-ticket: 1 -->
**Persona:** primary `qa-engineer`, fallback `opus` · **Parallel:** yes
**Kind:** quality
**Review:** none
**Check:** `bash scripts/live/shared-chrome.sh`
**Own:** `scripts/live/shared-chrome.sh`, `docs/live-checks/shared-chrome.md`

## Goal

No test of `horch browser` starts a real Chrome. This ticket proves the commands against 1 real
Google Chrome with 1 script, and records the result. Spec: `docs/specs/shared-chrome.md`.

## Steps

1. Read `scripts/live/linux.sh` and `docs/live-checks/README.md` for the form of a live check.
2. Write `scripts/live/shared-chrome.sh`. It builds `horch` with `cargo build --bin horch` and runs
   that binary. It sets `HORCH_STATE_DIR` to a new temporary folder, so it never touches the shared
   Chrome of the operator. It removes that folder and each process it started when it exits, also
   on a failure.
3. The script checks each line below and prints `PASS <name>` or `FAIL <name>` with the evidence.
   Count Chrome main processes by the profile folder of the temporary state folder, and exclude
   command lines with `--type=`.
   - `endpoint` prints a WebSocket address, and 1 Chrome main process runs.
   - A second `endpoint` prints the same address. Still 1 Chrome main process.
   - 2 `endpoint` calls that start at the same time on a stopped browser give 1 Chrome and the same
     address. This is the only step that runs 2 commands at the same time.
   - `status --json` reports the Chrome PID, the supervisor PID and 0 client contexts.
   - After `SIGKILL` of the supervisor, the next `endpoint` starts a new supervisor for the same
     Chrome. The Chrome PID does not change.
   - After `SIGKILL` of Chrome, the next `endpoint` starts a new Chrome. `status` shows no stale
     PID.
   - With `--idle-timeout 5` and `HORCH_BROWSER_POLL_MS=500`, Chrome and the supervisor are gone
     within the 5-second idle timeout, 60-second activity grace plus the poll interval when no client is attached.
   - `ui-prop-tester browser test` with a small spec file works in shared mode against this Chrome
     with `HORCH_BROWSER_ENDPOINT` set. During the run `status --json` reports 1 client context.
     After it, 0 contexts and still 1 Chrome. Use a spec from `crates/ui-prop-tester/tests` or
     write a minimal one in the temporary folder.
   - `stop` ends Chrome and the supervisor. 0 Chrome main processes with that profile remain.
4. Run the script 3 times in sequence. Each run must pass each line.
5. Write `docs/live-checks/shared-chrome.md`: the command, the date, the Chrome version, the output
   of 1 run, and each defect you found.
6. Commit. Run `horch ledger finish`.

## Out of scope

- Do not fix product code. For each `FAIL` that is a product defect, send 1 QUESTION line with the
  command, the output and the file you suspect. Then end your turn.
- Never start more than 2 Chrome instances at the same time.
- Never use the default state folder. Never stop a Chrome that the script did not start.
- Add no code comments.

## Done when

- `bash scripts/live/shared-chrome.sh` exits 0 3 times in sequence and leaves no process.
- `docs/live-checks/shared-chrome.md` holds the evidence.
