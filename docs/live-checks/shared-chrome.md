# Live check: shared Chrome

This family proves `horch browser` against 1 real `chrome-headless-shell`: `binary`, `endpoint`, `status`, `stop`, the idle-stop supervisor, self-healing after `SIGKILL`, and attaching `ui-prop-tester browser test` in shared mode. It also proves that the shared Chrome does not register as the Google Chrome app of the operator. Decision: [ADR 0256](../adr/0256-horch-runs-1-shared-chrome-headless-shell-per-fleet-and-never-the-operators-chrome.md).

Run it:

```bash
bash scripts/live/shared-chrome.sh
```

It needs `npx` (or `HORCH_BROWSER_CHROME`), `jq` and `cargo`. A missing `npx` and `HORCH_BROWSER_CHROME`, or a missing `jq`, is `SKIP`. Without `HORCH_BROWSER_CHROME`, the `binary` step downloads `chrome-headless-shell` into the temporary data folder with `npx`. The `operator-chrome` step counts `lsappinfo list | grep -c "Google Chrome"` before and after the first `endpoint`. It builds `horch` and `ui-prop-tester` with `cargo build`, sets `HORCH_STATE_DIR` and `HORCH_DATA_DIR` to new folders under `.worktrees/_scratch/live-shared-chrome/`, and counts Chrome main processes by the `--user-data-dir` of that folder (command lines with `--type=` are excluded). It never touches the default state folder or the shared Chrome of the operator. On exit, also on a failure, it stops its Chrome, kills each process it started and removes the folder. It starts at most 1 Chrome at a time. The run takes about 2 minutes, because the `idle-stop` step waits 65 s.

## 2026-12-27: pinned binary in the data root

Command: `bash scripts/live/shared-chrome.sh`, with `HORCH_BROWSER_CHROME` unset. macOS (aarch64), npm 11.12.1. Load average at the start: about 42. The script had no `FAIL`.

| step | claim it proves | tool version | result | evidence |
|---|---|---|---|---|
| binary | `horch browser binary` installs the pinned `chrome-headless-shell` under `<data root>/browser-bin/` | chrome-headless-shell 159.0.8154.112 | PASS | the path ends in `data/browser-bin/chrome-headless-shell-159.0.8154.112/chrome-headless-shell` |
| endpoint to stop | the steps of 2026-12-02 | chrome-headless-shell 159.0.8154.112 | PASS | each step printed `PASS` |
| MCP servers, by hand | `horch browser mcp` starts the pinned server: `npx` runs in `<data root>/npx`, and the server runs in the folder of the pane | Playwright MCP 0.0.88, chrome-devtools-mcp 1.17.0 | PASS | both answered `initialize`; `lsof` showed the 2 folders |

Not run: Linux and Windows.

## 2026-12-02: chrome-headless-shell

Command: `bash scripts/live/shared-chrome.sh`, with `HORCH_BROWSER_CHROME` unset. Binary: `chrome-headless-shell` 158.0.8127.91 (Google Chrome for Testing), installed by `horch browser binary` with `npx`. macOS (aarch64). Load average at the start: about 70.

The script ran 1 time. It exited 0 with 12 `PASS` and 0 `FAIL`. The shared Chrome started with the same flags as before, `--headless` included.

Output:

```text
     profile: <repo>/.worktrees/_scratch/live-shared-chrome/run.Nrijny/state/browser/profile
PASS binary: <repo>/.worktrees/_scratch/live-shared-chrome/run.Nrijny/state/browser-bin/chrome-headless-shell/mac_arm-158.0.8127.91/chrome-headless-shell-mac-arm64/chrome-headless-shell (Google Chrome for Testing 158.0.8127.91)
PASS endpoint: ws://127.0.0.1:49532/devtools/browser/98842350-0662-4b2a-8b6c-7cfc1adf03b0; 1 chrome-headless-shell main process (87754 )
PASS operator-chrome: lsappinfo counts 0 Google Chrome entries before and after endpoint
PASS endpoint-repeat: same address; 1 Chrome main process
PASS endpoint-concurrent: both calls printed ws://127.0.0.1:49548/devtools/browser/5bd44a2f-554e-41d8-9573-02d5862377d2; 1 Chrome main process
PASS status: chrome pid 87928, supervisor pid 87948, contexts 0
PASS supervisor-kill: new supervisor 88067 replaced 87948; Chrome pid 87928 unchanged
PASS chrome-kill: new Chrome pid 88128 replaced 87928; status pid 88128; ws://127.0.0.1:49576/devtools/browser/37ff9ce7-5f47-4b65-9fb0-4c37e48139d5
PASS idle-stop: Chrome 88276 and supervisor 88292 gone after 65 s (the 60 s activity grace applies)
PASS ui-prop-tester: exit 0; peak contexts 1; after: contexts 0, 1 Chrome, pid 6860 unchanged
PASS stop: Chrome 6860 and supervisor 6870 gone; 0 processes with the profile
```

| step | claim it proves | tool version | result | evidence |
|---|---|---|---|---|
| binary | `horch browser binary` installs `chrome-headless-shell` under `<state root>/browser-bin/` and prints only its path | chrome-headless-shell 158.0.8127.91 | PASS | 1 line on stdout; an executable path that is not in `Google Chrome.app` |
| endpoint | `endpoint` starts the binary of `horch browser binary`, not Google Chrome | chrome-headless-shell 158.0.8127.91 | PASS | the main process command contains `chrome-headless-shell` |
| operator-chrome | the shared Chrome does not register as the Google Chrome app, so the Dock icon of the operator's Google Chrome opens the operator's Chrome | chrome-headless-shell 158.0.8127.91 | PASS | `lsappinfo list \| grep -c "Google Chrome"` is 0 before and 0 after `endpoint` |
| endpoint-repeat to stop | the 9 steps of 2026-12-01 | chrome-headless-shell 158.0.8127.91 | PASS | as in the output above |

The operator's Google Chrome did not run during the check, so the count was 0 before and after. The check did not start the operator's Google Chrome.

## 2026-12-01

Command: `bash scripts/live/shared-chrome.sh`. Chrome: Google Chrome 158.0.8127.38 on macOS (aarch64). Load average at the start: about 35.

The script ran 3 times in sequence after its last edit. Each run exited 0 with 9 `PASS` and 0 `FAIL`. After each run, 0 processes and 0 folders were left.

Output of run 3:

```text
     chrome: Google Chrome 158.0.8127.38
     profile: <repo>/.worktrees/_scratch/live-shared-chrome/run.BzUCtf/state/browser/profile
PASS endpoint: ws://127.0.0.1:53373/devtools/browser/2a3ab1a0-4765-421b-a4a4-8e638cc97a60; 1 Chrome main process (21141 )
PASS endpoint-repeat: same address; 1 Chrome main process
PASS endpoint-concurrent: both calls printed ws://127.0.0.1:53389/devtools/browser/3a3b5ac2-6365-4f07-b404-9ceac6e81c0f; 1 Chrome main process
PASS status: chrome pid 21271, supervisor pid 21286, contexts 0
PASS supervisor-kill: new supervisor 21320 replaced 21286; Chrome pid 21271 unchanged
PASS chrome-kill: new Chrome pid 21341 replaced 21271; status pid 21341; ws://127.0.0.1:53417/devtools/browser/36d676b3-9203-4de0-8fd6-db7252c39fc0
PASS idle-stop: Chrome 21406 and supervisor 21423 gone after 65 s (the 60 s activity grace applies)
PASS ui-prop-tester: exit 0; peak contexts 1; after: contexts 0, 1 Chrome, pid 29107 unchanged
PASS stop: Chrome 29107 and supervisor 29128 gone; 0 processes with the profile
```

| step | claim it proves | tool version | result | evidence |
|---|---|---|---|---|
| endpoint | `horch browser endpoint` starts 1 Chrome and prints its WebSocket address (`crates/horch-core/src/browser/endpoint.rs`) | Chrome 158.0.8127.38 | PASS | `ws://127.0.0.1:<port>/devtools/browser/<id>`; 1 main process |
| endpoint-repeat | a second `endpoint` prints the same address and starts no second Chrome | Chrome 158.0.8127.38 | PASS | same address; 1 main process |
| endpoint-concurrent | 2 `endpoint` calls at the same time on a stopped browser give 1 Chrome and 1 address (`start.lock`) | Chrome 158.0.8127.38 | PASS | both calls exit 0 and print the same address; 1 main process |
| status | `status --json` reports the Chrome PID, the supervisor PID and 0 contexts | Chrome 158.0.8127.38 | PASS | `pid` equals the PID from `ps`; supervisor alive; `contexts` 0 |
| supervisor-kill | after `SIGKILL` of the supervisor, the next `endpoint` starts a new supervisor for the same Chrome (`supervisor.rs`) | Chrome 158.0.8127.38 | PASS | new supervisor PID differs and is alive; Chrome PID and address unchanged |
| chrome-kill | after `SIGKILL` of Chrome, the next `endpoint` starts a new Chrome and `status` has no stale PID | Chrome 158.0.8127.38 | PASS | new Chrome PID; `status` `pid` equals it and `pid_alive` is `true`; 1 main process |
| idle-stop | with `--idle-timeout 5` and `HORCH_BROWSER_POLL_MS=500`, Chrome and the supervisor stop without a client | Chrome 158.0.8127.38 | PASS | both gone after 65 s in 3 of 3 runs (see defects) |
| ui-prop-tester | `ui-prop-tester browser test` attaches in shared mode with `HORCH_BROWSER_ENDPOINT` and disposes its context | Chrome 158.0.8127.38 | PASS | exit 0; 20 s walk of a local page; peak `contexts` 1; after it 0 contexts, 1 Chrome, same PID |
| stop | `horch browser stop` ends Chrome and the supervisor | Chrome 158.0.8127.38 | PASS | 0 processes with the profile; supervisor PID gone |

## Defects

Product defects found: 0.

Differences between the ticket and the product:

- The ticket asks for the idle stop within 30 s. The measured time is 65 s: 1 manual timing and each of 6 script runs. The supervisor never stops Chrome in the 60 s after an `endpoint` call, because `ACTIVITY_GRACE_SECS` is 60 in `crates/horch-core/src/browser/supervisor.rs`. Spec D3 names this startup grace, so the product matches the spec and the ticket limit is wrong. The script waits up to 90 s. The orchestrator confirmed this on 2026-12-01. No product code changed.

Defects of the check itself, fixed before the 3 runs:

- The first run failed `supervisor-kill` because the script compared against an address from before the `endpoint-concurrent` restart. The script now takes the address from that step.
- The first version of `idle-stop` checked Chrome only. It now also waits for the supervisor PID to exit.
