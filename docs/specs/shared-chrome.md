# Spec: Shared Google Chrome

## Problem Statement

Running a horch fleet or its test suite on a development machine can spin up dozens of concurrent Google Chrome instances at once. A live measurement during normal fleet work recorded 64 main Chrome processes and 592 helper processes (396 renderers, 130 utility processes, and 66 GPU processes) on a single host, consuming roughly 13 GB of physical memory footprint (~220 MB per idle Chrome instance) and driving system load above 49. That memory demand is unsustainable on a common laptop and causes unrelated tests and workers to thrash or time out.

The proliferation comes from every browser-driving component starting its own isolated Chrome process with no shared coordination:

- The `ui-prop-tester` browser driver launches a fresh Chrome process and temporary profile directory for every test, CLI `browser test` run, `browser fuzz` parallel worker, and `browser shrink` replay. With Rust's default test thread count on a 32-CPU host, a single test binary launches up to 32 simultaneous Chrome instances, and two concurrent copies launch 64.
- When a parent test binary or skill script is terminated by a signal (`SIGTERM`, `SIGINT`, or `SIGKILL`), its Chrome child survives in its own process group under PID 1 with its random temporary profile directory left behind on disk and no owner tracking it.
- Six fleet personas configure Playwright MCP servers and three also configure Chrome DevTools MCP servers, each configured to launch its own Chrome instance on first tool use rather than attaching to a shared browser.
- Video and design skill scripts launch their own headless Chrome processes (up to 8 parallel workers for multi-scene video rendering, up to 4 in capture self-tests, plus one-shot screenshot and PDF commands) without any machine-wide concurrency bound or signal cleanup.
- Nothing in `horch` detects runaway fleet Chrome counts or alerts the orchestrator when processes accumulate, and worker briefings and ticket rules do not prohibit running duplicate test binaries concurrently or managing browsers manually.

The operator needs multi-herdr to run **one shared headless Chrome instance for each fleet** across the orchestrator, workers, CLI invocations, and tests of that fleet, with strict per-client isolation, automatic idle shutdown, bounded context concurrency, a machine-wide limit for rendering scripts that require dedicated launch flags, and a process-count guard.

## Solution

Move browser lifecycle management into `horch` under a new `horch browser` command group implementing a single shared headless `chrome-headless-shell` instance for each fleet (Design B), backed by a fixed profile directory for each fleet inside the `horch` state root and an ephemeral debugging port (`--remote-debugging-port=0`).

1. **Shared Chrome for Each Fleet (`horch browser`)**:
   - `horch browser endpoint` ensures the headless Chrome of the fleet (the fleet of `HORCH_WORKSPACE_ID`, or the `local` instance when the caller has none) is running, verifies liveness through `DevToolsActivePort` plus a loopback HTTP `/json/version` check, serializes concurrent starts with a cross-process directory lock, spawns or adopts a detached idle-stop supervisor, and prints the browser WebSocket debugger URL.
   - `horch browser status` gives the operator a read-only view of the shared Chrome (running state, PID, debugger URLs, supervisor state, open browser context count, idle duration, and fleet Chrome process count) without starting a browser.
   - `horch browser stop` cleanly shuts down the supervisor and shared Chrome for the operator.
   - When no client is active for a configurable idle period (default 10 minutes), the detached supervisor cleanly stops Chrome and exits. If the supervisor dies while Chrome stays alive, Chrome remains discoverable in its fixed profile folder, and the next `horch browser endpoint` (or task-ledger watchdog pass) adopts it and starts a fresh supervisor.
2. **Per-Client CDP Browser Context Isolation**:
   - Every shared-Chrome client creates its own CDP browser context with `disposeOnDetach: true`, creates targets and configures permissions and downloads strictly within that `browserContextId`, never uses the default browser context, and never calls `Browser.close`. If a client crashes or is killed, Chrome automatically disposes its context and tabs on socket close.
3. **`ui-prop-tester` Shared Mode, Context Concurrency Limit, and Standalone Fallback**:
   - The `ui-prop-tester` browser driver gains full browser-context support (`Target.createBrowserContext`, plus `browserContextId` on `Target.createTarget`, `Browser.grantPermissions`, and `Browser.setDownloadBehavior`).
   - Its test suite and its `browser test`, `browser fuzz`, and `browser shrink` commands attach to the shared Chrome by default, while an explicit `--own-chrome` flag preserves dedicated-process launches when needed.
   - An in-process concurrency limit (default 4 open contexts per process, ~500 MB total footprint on top of the 220 MB baseline instead of ~2.5 GB for 32 contexts) bounds simultaneous browser contexts inside a single test or fuzz process.
   - When `horch` is not installed, `ui-prop-tester` degrades cleanly to Design A: one process launches a single shared headless Chrome and shares it across all drivers in that process via isolated contexts, stopping it cleanly when the process exits.
4. **Teammate MCP Servers Attached and Isolated**:
   - All six Playwright MCP entries and all three Chrome DevTools MCP entries route through a `horch browser mcp <server>` wrapper command that resolves the live dynamic WebSocket endpoint at start, configures isolation (`--cdp-endpoint` with `--isolated` for Playwright; `--wsEndpoint` plus per-call `isolatedContext` guidance for Chrome DevTools), and transparently reconnects to a fresh endpoint if Chrome stops or restarts mid-session.
5. **Bounded Skill Scripts and One-Shot Commands**:
   - Scripts whose rendering flags are compatible with the shared Chrome attach to it in an isolated browser context (`materials.mjs`), while scripts requiring incompatible process-wide pixel/GPU/file-access flags (`capture.mjs`, `render_frames.mjs`, `text_audit.mjs`) and one-shot screenshot/PDF commands (`check_page.py`, `test_starter_page.py`, and video direction / motion-match skill commands) run behind a machine-wide limit of 1 dedicated Chrome at a time via `horch browser run-exclusive`, with signal handlers to prevent orphan processes.
6. **Guard, Briefing, and Ticket Format Rules**:
   - During task-ledger watchdog passes (and in `horch browser status`), `horch` counts Chrome main processes matching fleet profile folder names and sends one deduplicated `NOTE` to the orchestrator when the count exceeds a configurable limit.
   - Worker briefings, ticket-writer guidance, and the ticket format specification forbid running two copies of a test command at the same time and forbid workers from starting or stopping a browser by hand.

## User Stories

1. As an operator, I want all runs, workers, MCP browser tools, and tests of 1 fleet to share one headless Chrome instance, so that memory usage stays within laptop limits instead of spawning 20 or more separate Chrome processes.
2. As an operator, I want `horch browser endpoint` to start the shared Chrome if none is answering and print its WebSocket debugger URL, so that any tool or script can discover the live shared browser with one command.
3. As an operator, I want the shared Chrome to use a fixed non-default profile directory inside the `horch` state root and an ephemeral debugging port (`--remote-debugging-port=0`), so that it never collides with fixed ports or my personal Chrome profile.
4. As an operator, I want `horch browser endpoint` to verify the address read from `DevToolsActivePort` with a live `/json/version` request before returning it, so that a stale port file left behind by a crashed or closed Chrome is never handed to clients.
5. As an operator, I want concurrent calls to `horch browser endpoint` to coordinate behind a cross-process lock, so that two simultaneous starts produce exactly one Chrome instance rather than a race or duplicate browser.
6. As an operator, I want the shared Chrome to launch headless with `MacAppCodeSignClone` disabled and mock keychain flags enabled, so that Chrome never opens stray windows, never clones its macOS app bundle into privacy lists, and never triggers keychain prompts.
7. As an operator, I want `horch browser status` to show whether the shared Chrome is running, its PID, its debugger URLs, its supervisor status, its active context count, its idle time, and the machine's fleet Chrome process count without starting Chrome, so that I can inspect browser health safely.
8. As an operator, I want `horch browser status --json` and `horch browser endpoint --json` to emit machine-readable JSON, so that scripts and diagnostics can parse browser state reliably.
9. As an operator, I want `horch browser stop` to cleanly stop the idle-stop supervisor and the shared Chrome and clear stale endpoint files, so that I can shut down the shared browser on demand.
10. As an operator, I want `horch browser stop` to succeed idempotently when no shared Chrome is running, so that cleanup commands never fail spuriously.
11. As an operator, I want the shared Chrome to stop automatically when it has had no active clients for 10 minutes (configurable), so that an idle browser does not stay resident indefinitely after fleet work ends.
12. As an operator, I want a detached `horch` supervisor process to enforce the idle stop rule and exit cleanly once Chrome is stopped, so that the lifecycle does not depend on any single worker pane staying open.
13. As an operator, I want the supervisor to detect active clients via attached CDP targets and recent endpoint leases, so that long-running tests or active MCP sessions are never killed mid-work.
14. As an operator, I want the supervisor to re-verify that zero clients are active under the start lock before stopping Chrome, so that a brand-new `horch browser endpoint` request cannot race with an idle shutdown.
15. As an operator, I want the next `horch browser endpoint` call (and the task-ledger watchdog) to discover an existing Chrome through the fixed profile folder and launch a replacement supervisor if the previous supervisor died, so that no Chrome is ever left unmanaged and unfindable.
16. As an operator, I want the shared Chrome state directory under the `horch` state root to be preserved by `horch` state sweeps and isolated when `HORCH_STATE_DIR` is overridden, so that tests never interfere with the machine's live shared browser and routine sweeps never corrupt a running profile.
17. As a `ui-prop-tester` client, I want every shared-Chrome driver session to create its own CDP browser context with `disposeOnDetach: true`, so that cookies, local storage, and pages never leak between concurrent runs or tests.
18. As a `ui-prop-tester` client, I want `Target.createTarget`, `Browser.grantPermissions`, and `Browser.setDownloadBehavior` to scope to my session's `browserContextId`, so that permission grants and temporary download directories never collide or fail across parallel sessions.
19. As a `ui-prop-tester` client, I want a shared-Chrome driver to dispose only its own browser context on shutdown and never call `Browser.close` or reset default-context download behavior, so that closing one test or run never disrupts other clients sharing Chrome.
20. As a `ui-prop-tester` client, I want Chrome to dispose my browser context automatically when my process is killed (`SIGKILL`), so that abruptly terminated runs leave zero leaked tabs or contexts behind.
21. As a developer running `ui-prop-tester` tests or CLI `browser test`, `browser fuzz`, and `browser shrink`, I want the tool to attach to the shared Chrome by default, so that parallel fuzzing, shrinking, and test suites do not multiply Chrome processes.
22. As a developer, I want an explicit `--own-chrome` flag (and environment variable equivalent) on `ui-prop-tester` browser commands, so that I can opt into a dedicated Chrome process when debugging browser-level behavior or testing external-process attachment.
23. As a developer running `ui-prop-tester` on a machine where `horch` is not installed, I want `ui-prop-tester` to launch a single process-local headless Chrome and share it across all drivers in that process via isolated contexts (Design A), and shut it down cleanly when the process exits, so that `ui-prop-tester` stays usable standalone without spawning 32 Chromes.
24. As a developer running `ui-prop-tester browser test-external --remote-debugger <URL>`, I want explicit external debugger attachment (with or without `--create-target`) to continue working without invoking `horch browser endpoint`, so that attaching to an already running Chromium or Electron app remains intact.
25. As a developer running the `ui-prop-tester` browser test suite on a 32-CPU machine, I want an in-process limit on concurrent open browser contexts (default 4, configurable via `UI_PROP_TESTER_MAX_CONTEXTS`), so that 32 test threads do not open 32 contexts (~2.5 GB) at once.
26. As a developer, I want time spent waiting for a browser-context permit not to count against Chrome launch or CDP connection timeouts, so that queued test threads never fail with false timeouts.
27. As a developer, I want a browser-context permit to be released only after the context is disposed, so that concurrent memory usage remains strictly bounded by the configured context limit.
28. As a fleet worker with Playwright MCP (`design-critic`, `design-system-engineer`, `frontend-developer`, `landing-page-builder`, `motion-engineer`, `qa-engineer`), I want my Playwright MCP server to launch through `horch browser mcp playwright` attaching to the shared Chrome with `--cdp-endpoint` and `--isolated`, so that my browser interactions run in an isolated context without launching another Chrome process.
29. As a fleet worker with Chrome DevTools MCP (`frontend-developer`, `landing-page-builder`, `motion-engineer`), I want my Chrome DevTools MCP server to launch through `horch browser mcp chrome-devtools` attaching to the shared Chrome with `--wsEndpoint`, and I want my briefing to require passing `isolatedContext`, so that my DevTools pages stay isolated from other workers.
30. As a fleet worker using a browser MCP server, I want `horch browser mcp` to detect when the shared Chrome has stopped or restarted on a new ephemeral port, acquire the new endpoint, restart the underlying MCP child with a replayed MCP initialization handshake, and forward my next tool call, so that a Chrome idle-stop or restart never permanently breaks my pane's browser tools.
31. As a fleet worker running the video materials script (`materials.mjs`), I want it to attach to the shared Chrome in an isolated browser context with scrollbars hidden via CDP by default (falling back to a dedicated Chrome behind the exclusive limit only when `horch` is unavailable or `CHROME_PATH` is explicitly overridden), so that brand extraction reuses the shared browser.
32. As a fleet worker running pixel-exact video scripts that need incompatible process-wide launch flags (`capture.mjs`, `render_frames.mjs`, `text_audit.mjs`), I want each script to keep its required rendering flags in its own Chrome behind a machine-wide limit of 1 dedicated Chrome at a time via `horch browser run-exclusive --hold`, so that multi-scene rendering and concurrent video tasks never spawn multiple dedicated Chromes at once.
33. As a fleet worker running video scripts, I want waiting for the dedicated-Chrome lock to finish before the script's Chrome startup timeout begins, so that serialized rendering tasks never fail with spurious start-timeout errors.
34. As a fleet worker running video scripts (`capture.mjs`, `render_frames.mjs`, `text_audit.mjs`), I want the scripts to handle `SIGTERM` and `SIGINT` by stopping their Chrome process group and releasing the exclusive lock, so that terminating a script never leaves an orphaned Chrome running under PID 1.
35. As a fleet worker running one-shot Chrome screenshot or PDF commands (`check_page.py`, `test_starter_page.py`, and the video-direction and video-motion-match skill commands), I want those invocations wrapped in `horch browser run-exclusive -- <command...>` when `horch` is available, so that one-shot launches share the same machine-wide limit of 1 dedicated Chrome at a time.
36. As a fleet worker following UI redesign or landing-page review reference snippets, I want the documented Playwright example to connect to `horch browser endpoint` with an isolated context instead of calling `chromium.launch()` unconditionally, so that ad-hoc evidence scripts reuse the shared Chrome.
37. As an orchestrator, I want `horch` to count running Chrome main processes matching fleet profile folder names during watchdog passes and send me exactly one `NOTE` when the count exceeds the guard limit, so that I am alerted early if leaked or runaway Chromes appear without being spammed on every pass.
38. As an orchestrator, I want the Chrome process-count guard to ignore Chrome helper processes (`--type=`) and ignore the operator's personal browser, while catching both live and PID-1 orphaned fleet Chromes by profile folder name, so that alerts are accurate and actionable.
39. As an orchestrator, I want the guard to re-arm automatically once the count returns to or below the limit, so that a second independent spike later in the run triggers a fresh alert.
40. As an orchestrator and ticket writer, I want worker briefings, ticket-writer rules, and the ticket format specification to forbid running two copies of a test command at the same time and to forbid workers from starting or stopping a browser by hand, so that test loops and manual kills never recreate the 60-Chrome incident.
41. As a Codex worker, I want my execpolicy to allow `horch browser endpoint` and `horch browser status` while forbidding `horch browser stop`, so that I can use the shared browser cleanly without being able to stop the machine's browser for other runs.

## Test Seams

Every requirement is tested through high-level public seams that never require spawning 20 Chrome instances (fast unit and contract tests use 0 real Chromes; targeted integration tests use at most 1 shared Chrome, plus 1 dedicated Chrome where explicitly testing `ExternalChrome` or exclusive rendering):

1. **Existing seam — `horch` CLI and `RuntimeContext` (`MapEnv` + `HORCH_STATE_DIR` + `clock::install`)**:
   - All `horch browser` subcommands (`endpoint`, `status`, `stop`, `supervise`, `mcp`, `run-exclusive`) execute through the CLI/core service layer against an isolated temporary `state_root`, pinned clock (`HORCH_NOW` / injected clock), and fake process liveness/listing seams.
2. **Primary new seam in `horch-core` — `BrowserRuntime` trait (narrow OS & CDP boundary for browser lifecycle and guard)**:
   - A single narrow boundary separates all shared-Chrome orchestration (double-checked `DirLock` start, stale `DevToolsActivePort` detection, `/json/version` verification, supervisor idle state machine, supervisor adoption/self-healing, graceful-then-forced stop, exclusive-lock coordination, and Chrome process-count guard) from real OS process spawning and real Chrome loopback sockets.
   - **Why this seam**: One fake implementation (backed by an in-process loopback HTTP/WebSocket mock or fake state) exercises concurrent start races, stale `DevToolsActivePort` files, exit-code-21 collisions, dead supervisors, 10-minute idle countdowns (in milliseconds), mid-countdown client arrival, `Browser.close` vs forced kill fallback, and guard threshold/deduplication logic deterministically with 0 Chrome processes.
   - One lightweight fake child MCP server script exercises `horch browser mcp` end-to-end over real stdio pipes (verifying initial endpoint injection, `--isolated` / `--wsEndpoint` flags, normal tool forwarding, Chrome port change detection, child restart, and `initialize` handshake replay) with 0 Chrome processes and 0 network calls.
3. **Existing seam in `horch-core` — Watchdog `Observer` and Roster / Harness Launch Oracles**:
   - The D9 process-count guard plugs into the task-ledger watchdog pass behind an injectable process-list source (reusing the watchdog's existing test harness and outbox/wake assertions) to verify one-shot `NOTE` emission above the limit, deduplication across consecutive passes, and re-arming when the count drops.
   - Existing `horch-core` roster validation, `declared_mcp_servers_are_strict_and_complete`, Codex execpolicy tests, `skills_catalog`, and baseline launch/briefing oracles verify the 6 Playwright MCP entries, 3 Chrome DevTools MCP entries, `fleet-worker` briefing rules, and Codex execpolicy rules.
4. **Primary new seam in `ui-prop-tester` — `EndpointProvider` and In-Process Context Semaphore around `BrowserDriver`**:
   - A narrow `EndpointProvider` boundary resolves the browser target (`Shared(ws_url)` from `horch`, `ProcessLocal` Design A fallback when `horch` is absent or `UI_PROP_TESTER_NO_HORCH=1`, `External(url)`, or `OwnChrome`) and works alongside a mock loopback CDP server for unit tests.
   - **Why this seam**: Mock CDP server tests verify the exact CDP sequence (`Target.createBrowserContext({ disposeOnDetach: true })`, `browserContextId` on `Target.createTarget`, `Browser.grantPermissions`, `Browser.setDownloadBehavior`, `Target.disposeBrowserContext` on close, absence of `Browser.close` in shared mode), context-semaphore blocking/release ordering (including verifying 32 concurrent test threads peak at `<= 4` open contexts without launching Chrome), and Design A fallback when `horch` is missing.
   - Targeted real-Chrome integration tests (gated by the existing Chrome availability / `UI_PROP_TESTER_BROWSER_TESTS` check) run the `browser_driver` suite against 1 real shared Chrome (verifying real cookie isolation, per-context permissions, per-context downloads, `disposeOnDetach` cleanup, virtual time, and `bfcache`, while asserting peak fleet Chrome main-process count stays `<= 3` across the whole run).
5. **Existing seam — Skill Script Self-Tests and Python Unit Tests**:
   - The existing `--self-test` modes of `capture.mjs`, `materials.mjs`, `render_frames.mjs`, and `text_audit.mjs`, plus `test_starter_page.py`, verify shared-Chrome attachment (`materials.mjs`) and serialized exclusive-lock acquisition (`horch browser run-exclusive --hold` / `horch browser run-exclusive -- <cmd>`) using fake `horch` stubs and single-Chrome runs.

## Implementation Decisions

- **No Code Comments, No `ANTHROPIC_API_KEY`, and Zero New Dependencies in `horch-core` / `horch`**:
  - All new and modified Rust, JavaScript, and Python code follows the repository's zero-comments ratchet lint (ADR 0004).
  - Nothing reads, passes, or depends on `ANTHROPIC_API_KEY`.
  - All `horch-core` and `horch` browser functionality uses only existing workspace dependencies (`std::net::TcpStream`, `serde_json`, `uuid`, `sha2`, `libc` / `windows-sys`, `chrono`, `clap`, `anyhow`). Loopback HTTP requests (`/json/version`, `/json/list`) and the minimal two-command loopback CDP client (`Target.getBrowserContexts`, `Browser.close`) are implemented directly over `TcpStream` so the strict dependency allowlist stays unchanged.

- **Shared Chrome State Layout and Launch Contract (D1, D2)**:
  - All shared-Chrome state lives under a dedicated `browser` subdirectory of the `horch` state root (`state_root`), keeping one shared instance for each fleet (`browser/fleets/<workspace id>/`, or `browser/local/` for a caller with no workspace id) while allowing full test isolation via `HORCH_STATE_DIR`. `exclusive.lock` stays machine-wide at `browser/exclusive.lock`. The binary lives in `browser-bin/` of the data root (ADR 0267).
  - Contents of the `browser` directory:
    - Fixed Chrome profile directory (`profile`), passed via `--user-data-dir` (non-default, satisfying Chrome 136+ remote debugging requirements).
    - Cross-process `DirLock` directories (per ADR 0070): `start.lock` (serializes starts and stops), `supervisor.lock` (single idle-stop supervisor), and `exclusive.lock` (serializes dedicated-Chrome scripts under D8).
    - Atomic JSON metadata file (`state.json`) recording Chrome PID, OS process start time (for `procid::is_same` verification), debugging port, WebSocket debugger URL, profile directory path, launch timestamp, and supervisor PID/start time.
    - Activity timestamp marker (`activity`) updated atomically whenever `horch browser endpoint` succeeds, providing a startup grace signal to the supervisor.
    - Detached process logs (`chrome.log`, `supervisor.log`).
  - State sweep explicitly leaves the `browser` subdirectory untouched.
  - Shared Chrome launch arguments: `--headless`, `--remote-debugging-port=0`, `--user-data-dir=<profile>`, `--window-size=1024,768`, `--no-first-run`, `--no-default-browser-check`, `--disable-background-networking`, `--disable-background-timer-throttling`, `--disable-backgrounding-occluded-windows`, `--disable-renderer-backgrounding`, `--disable-component-update`, `--disable-default-apps`, `--disable-sync`, `--disable-extensions`, `--disable-smooth-scrolling`, `--force-color-profile=srgb`, `--disable-features=Translate,MediaRouter,OptimizationHints,AutofillServerCommunication,DialMediaRouteProvider,MacAppCodeSignClone` (ADR 0005), `--metrics-recording-only`, `--password-store=basic`, `--use-mock-keychain`, `--mute-audio`, and `about:blank`.
  - Binary resolution (`horch browser binary`): `--chrome` on `horch browser endpoint` wins. Else `HORCH_BROWSER_CHROME`. Else the pinned `chrome-headless-shell` under `<data root>/browser-bin/`. Else 1 `npx -y @puppeteer/browsers@<version> install` into `browser-bin/staging/` under `install.lock`, with a 300 s limit. horch keeps the download only when the SHA-256 of its files is a pinned one. A failure exits 1 with 1 line that names `HORCH_BROWSER_CHROME` and `horch browser binary`. The old `HORCH_CHROME_BIN` is ignored.

- **Endpoint Discovery, Verification, and Concurrent Start Serialization (D2)**:
  - `horch browser endpoint [--json] [--idle-timeout <SECS>]`:
    1. Fast path (lock-free): read `DevToolsActivePort` from the fixed profile directory (line 1: port, line 2: path), send a bounded loopback HTTP GET to `http://127.0.0.1:<port>/json/version`, and verify that the JSON response's `webSocketDebuggerUrl` matches that port and path. If valid, ensure a live supervisor is running (spawning one if `supervisor.lock` is missing or its holder is dead), touch `activity`, and return the WebSocket URL.
    2. Slow path: acquire `start.lock` (`DirLock`), then repeat the `DevToolsActivePort` + `/json/version` check (double-checked locking so two simultaneous callers yield one Chrome).
    3. If no live Chrome answers: delete any stale `DevToolsActivePort` file before spawning so the readiness loop cannot read a leftover file, spawn Chrome detached in its own session/process group with stderr redirected to `chrome.log`, and poll (bounded at 15 seconds per attempt, up to 3 attempts on startup hang per ADR 0194) until `DevToolsActivePort` appears and passes `/json/version` verification. If a spawn exits with code 21 (profile already locked by a Chrome started concurrently), re-read and verify `DevToolsActivePort` once before failing.
    4. Write `state.json` atomically, ensure the detached supervisor is running, touch `activity`, release `start.lock`, and print the WebSocket URL (or JSON with `--json`).
  - `horch browser status [--json]`: read-only inspection; never acquires `start.lock` for launching and never spawns Chrome or a supervisor. Reports running state, Chrome PID and liveness, HTTP/WebSocket URLs, profile path, supervisor PID and liveness, active browser context count, open page count, idle duration vs configured idle timeout, and current fleet Chrome main-process count broken down by profile family. Names each Chrome of another fleet that runs without a current supervisor (`left_behind` in the JSON output).
  - `horch browser stop [--force]`: acquires `start.lock`, signals the verified supervisor PID (`SIGTERM`, verified via `procid::is_same`), closes Chrome via loopback CDP `Browser.close` (or `SIGTERM` on `--force`), waits up to 5 seconds for process-group exit before escalating to process-group `SIGKILL` on the verified Chrome PID/group, removes `DevToolsActivePort` and `state.json`, releases `start.lock`, and exits 0 even if Chrome was already stopped. When Chrome does not answer and `state.json` exists but cannot be read, `stop` and `endpoint` fail, the supervisor keeps the files, and the message names the profile and the file to remove.

- **Idle-Stop Supervisor and Self-Healing (D3)**:
  - `horch browser supervise` (hidden subcommand) runs detached in its own session, following ADR 0159 (`SIGTERM` sets an atomic stop flag checked between polls) and holding `supervisor.lock` (`DirLock`, with binary-replacement semantics matching ADR 0083).
  - Default idle timeout is 600 seconds (10 minutes), overridable via `HORCH_BROWSER_IDLE_TIMEOUT_SECS` or `--idle-timeout`. Poll interval defaults to 15 seconds (overridable via `HORCH_BROWSER_POLL_MS` for tests).
  - On each poll tick:
    1. Verify Chrome via `DevToolsActivePort` + `/json/version`. If Chrome is gone, acquire `start.lock`, clean up stale `DevToolsActivePort` and `state.json` (only if still dead), and exit 0.
    2. Determine whether any client is active by checking two signals: (a) loopback CDP `Target.getTargets` shows a target that is attached, or gives no readable answer; (b) the `activity` file was updated within the startup grace window (60 seconds). `horch browser endpoint` and each tool call through `horch browser mcp` update it. A page or a browser context that no client is attached to is not a client: a client that is killed leaves both behind.
    3. If active, clear `idle_since`. If idle, record `idle_since` (using the pinnable/injectable clock) and, once `now - idle_since >= idle_timeout`, acquire `start.lock`, re-check both activity signals, and if still idle stop Chrome cleanly (`Browser.close`, 5-second grace, then verified process-group `SIGKILL`), remove `DevToolsActivePort` and `state.json`, and exit 0.
  - Self-healing: if the supervisor is killed (`SIGKILL`) or crashes, Chrome remains findable in the fixed profile folder. The next `horch browser endpoint` call detects the absent or stale `supervisor.lock` and starts a new detached supervisor for the existing Chrome. As defense-in-depth, each task-ledger watchdog pass also checks whether a live shared Chrome has no live supervisor and spawns a replacement supervisor. A `horch browser endpoint` call that starts a Chrome does the same for each other fleet, because a fleet that ended makes no more calls. The new supervisor stops the old Chrome by the same idle rule, so a Chrome with a client keeps running.

- **Per-Client CDP Browser Context Isolation Contract (D4)**:
  - Every client attaching to the shared Chrome executes:
    1. `Target.createBrowserContext` with `{ "disposeOnDetach": true }`.
    2. `Target.createTarget` with `{ "url": "about:blank", "browserContextId": <id> }`.
    3. Context-scoped `Browser.grantPermissions` and `Browser.setDownloadBehavior` including `"browserContextId": <id>`.
    4. Clean teardown via `Target.disposeBrowserContext` with `{ "browserContextId": <id> }` followed by closing the WebSocket.
  - Shared-Chrome clients never attach to or mutate Chrome's default context, never call `Browser.setDownloadBehavior` without `browserContextId`, and never call `Browser.close`.

- **`ui-prop-tester` Driver, CLI Modes, Context Cap, and Design A Fallback (D5, D6)**:
  - **Driver Context Support**: Add `browser_context_id: Option<String>` to `BrowserDriver`. When opening in shared mode (or `test-external --create-target`), create a browser context with `disposeOnDetach: true` and pass `browserContextId` to `Target.createTarget`, `Browser.grantPermissions` (both default local-network permissions and `--chrome-grant-permissions`), and `Browser.setDownloadBehavior`. On `release` / `Drop`, dispose the context with `Target.disposeBrowserContext` and close the socket without calling `Browser.close` or global `Browser.setDownloadBehavior({ behavior: "default" })`. Preserve in-place attachment semantics for `test-external` without `--create-target`.
  - **Default Shared Mode and `--own-chrome` Flag**: `browser test`, `browser fuzz`, `browser shrink`, and the browser integration test suite use the shared Chrome by default. Add `--own-chrome` (and `UI_PROP_TESTER_OWN_CHROME=1`) to `ChromeArgs` and `ShrinkArgs` to preserve launching a dedicated Chrome process per driver. Traces shrunk with `browser shrink` default to shared Chrome unless `--own-chrome` is passed. If the operator explicitly passes `--chrome <FILE>` (not automatic discovery) without `--own-chrome`, use the process-local shared Chrome launched with that binary so the explicit binary override is respected.
  - **Endpoint Resolution and Standalone Fallback (Design A)**:
    1. If `remote_debugger` is set (`test-external`), connect directly to that URL.
    2. Else if `--own-chrome` is set, launch a dedicated `ChromeProcess` owned by that driver.
    3. Else if `HORCH_BROWSER_ENDPOINT` is set, verify and connect to that WebSocket URL in shared mode.
    4. Else invoke `horch browser endpoint` (unless `UI_PROP_TESTER_NO_HORCH=1`). If `horch` runs and succeeds, connect in shared mode. If `horch` is installed and returns a non-zero error (for example Chrome is missing), surface that error rather than hiding it.
    5. If `horch` is not installed (`NotFound`) or `UI_PROP_TESTER_NO_HORCH=1`, fall back to a process-wide shared Chrome singleton (Design A): launch one headless `ChromeProcess` for the whole `ui-prop-tester` process, share its WebSocket URL across all drivers in that process (relaunching if it dies), and guarantee cleanup on exit via an explicit command-level RAII guard in `test`/`fuzz`/`shrink` plus a registered process-exit (`atexit`) cleanup handler for test binaries where Rust `static` values are not dropped.
  - **Per-Process Concurrency Limit (D6)**:
    - Enforce an in-process counting semaphore inside `ui-prop-tester`'s browser module bounding simultaneous open browser contexts per process to **4** by default (overridable via `UI_PROP_TESTER_MAX_CONTEXTS`).
    - Rationale from measured memory footprint: at ~220 MB baseline plus ~70 MB per trivial context (and ~100–140 MB for real app pages), 4 concurrent contexts hold one test binary to ~500 MB (~22 Chrome processes) and even 3 concurrent fleet workers to ~1.0 GB, fitting comfortably on a 16 GB laptop while keeping the 46-test suite fast (~12–20 s on a warm shared Chrome).
    - Acquire the semaphore permit before starting launch/connect timers and before `Target.createBrowserContext`; release the permit in `release` / `Drop` only after `Target.disposeBrowserContext` finishes.
    - Keep the 2 `ExternalChrome` tests (`test-external`) serialized behind a separate limit of 1 dedicated test Chrome at a time so they never add concurrent Chrome bursts.

- **Teammate MCP Server Integration and Restart Behavior (D7)**:
  - Add `horch browser mcp <server>` supporting `<server>` values `playwright` and `chrome-devtools` (rejecting unknown server names with exit 2).
  - Update the 6 Playwright teammate declarations (`design-critic`, `design-system-engineer`, `frontend-developer`, `landing-page-builder`, `motion-engineer`, `qa-engineer`) to use `horch browser mcp playwright`, and update the 3 Chrome DevTools teammate declarations (`frontend-developer`, `landing-page-builder`, `motion-engineer`) to use `horch browser mcp chrome-devtools`.
  - In the Claude harness MCP config builder, resolve `"command": "horch"` entries to the resolved `horch_exe` path (matching how the `horch` channel server is wired) so test runs and non-`PATH` binaries invoke the exact `horch` executable.
  - Underlying child commands spawned by `horch browser mcp`:
    - `playwright`: `npx -y --prefix=<data root>/npx --package=@playwright/mcp@<version> -c 'cd "$HORCH_MCP_DIR" && exec playwright-mcp --cdp-endpoint <ws_url> --isolated'`. `npx` runs in `<data root>/npx`, and the server runs in the folder of the pane (overridable binary/args in tests via environment hook).
    - `chrome-devtools`: the same form with `--package=chrome-devtools-mcp@<version>` and `chrome-devtools-mcp --wsEndpoint <ws_url>` (overridable in tests). Because Chrome DevTools MCP isolates pages via the per-call `isolatedContext` tool parameter rather than a CLI flag, update the 3 Chrome DevTools teammate prompts to require passing `isolatedContext` set to the worker's role when opening pages.
  - **Behavior When Chrome Restarts**:
    - `horch browser mcp` acts as a lightweight stdio JSON-RPC line supervisor (not a one-way `exec`).
    - At startup it obtains the current `<ws_url>` via `horch browser endpoint`, spawns the underlying MCP server, and records the client's `initialize` request and `notifications/initialized` notification as they pass through.
    - Before forwarding each `tools/call` request, the wrapper checks whether the child's pinned `<ws_url>` still matches the live shared Chrome (`DevToolsActivePort` + `/json/version`) and that the child process is alive.
    - If Chrome stopped (idle timeout or crash) or restarted on a new port: the wrapper calls `horch browser endpoint` to get the fresh `<ws_url>`, terminates the stale child MCP server, spawns a new child pinned to the fresh `<ws_url>`, replays the saved `initialize` request (consuming its response) and `notifications/initialized` notification, and then forwards the incoming `tools/call` request.
    - Observable effect for the worker: fresh navigation calls after a Chrome restart succeed transparently with zero manual intervention; calls that reference an element or page handle from before the restart receive the fresh server's normal "no open page / ref not found" error (prompting the worker to re-navigate) instead of wedging the pane permanently on `ECONNREFUSED` against a dead port.
    - When stdin reaches EOF (worker pane closes), the wrapper terminates its child MCP server cleanly without stopping the shared Chrome.

- **Skill Scripts L6–L9 and One-Shot Commands L10–L12 (D8)**:
  - Add `horch browser run-exclusive` with two modes backed by `DirLock` at `<state_root>/browser/exclusive.lock` (using PID + process start-time liveness checking so live long renders are never broken while crashed holders are broken immediately):
    - Command mode: `horch browser run-exclusive -- <command...>` acquires `exclusive.lock`, runs `<command...>` forwarding stdio and `SIGTERM`/`SIGINT`, releases the lock on exit, and returns the child's exit code.
    - Hold mode: `horch browser run-exclusive --hold` acquires `exclusive.lock`, writes `ACQUIRED\n` to stdout, blocks until stdin closes or `SIGTERM`/`SIGINT` arrives, releases `exclusive.lock`, and exits 0. If the calling script is killed (`SIGKILL`), EOF on stdin triggers immediate lock release.
    - Order: waiting processes take the lock in the order they came. Each one has a file in `browser/exclusive.queue/`. A process that ends or is suspended does not block the next one. While it waits, a process prints 1 line at the start and then each minute on stderr: its place, and the pid, the worker, the time and the command (at most 80 characters, no environment values) of the holder.
    - Limit: `--limit <seconds>` bounds the time that the lock is held, without the time in line. Command mode has a default of 900 s. At the limit it prints what it ends, sends `SIGTERM` to the process group of the command and `SIGKILL` after 5 s, releases the lock and exits 124. Hold mode has no default. At its limit it releases the lock, tells its caller on stderr and exits 124.
  - Per-script decisions for L6–L12 (plus L13 reference docs):
    - **L7 (`materials.mjs`) — Attach to Shared Chrome**: Only needs `--force-color-profile=srgb` (now enabled on the shared Chrome) and hidden scrollbars (applied per page via CDP `Emulation.setScrollbarsHidden`). Attaches to `horch browser endpoint` by default, creates an isolated context with `Target.createBrowserContext({ disposeOnDetach: true })`, opens its page in that context, disposes the context on exit, and never calls `Browser.close`. Falls back to a dedicated Chrome behind `horch browser run-exclusive --hold` only when `CHROME_PATH` is explicitly overridden or `horch` is not installed.
    - **L6 (`capture.mjs`) — Dedicated Chrome Behind Limit of 1**: Requires process-wide `--disable-lcd-text`, `--font-render-hinting=none`, and `--hide-scrollbars` for pixel-exact capture frames, which would alter text/scrollbar rendering for design QA and `ui-prop-tester`. Keeps its own Chrome behind `horch browser run-exclusive --hold` (starting its 15 s Chrome startup timeout only after receiving `ACQUIRED`) and adds `SIGTERM`/`SIGINT` handlers to kill its Chrome process group and close the lock pipe.
    - **L8 (`render_frames.mjs`) — Dedicated Chrome Behind Limit of 1**: Requires `--disable-gpu`, `--force-device-scale-factor=1`, `--disable-lcd-text`, `--font-render-hinting=none`, `--hide-scrollbars`, `--allow-file-access-from-files` (unsafe on the shared browser), and must use the launch foreground tab rather than `Target.createTarget` so `Page.captureScreenshot` does not stall (ADR 0194). Keeps its own Chrome behind `horch browser run-exclusive --hold`, changes multi-scene default worker concurrency so it never spawns 8 simultaneous Chromes (serializing Chrome ownership through the exclusive lock), and adds `SIGTERM`/`SIGINT` handlers for clean Chrome teardown.
    - **L9 (`text_audit.mjs`) — Dedicated Chrome Behind Limit of 1**: Requires `--disable-gpu`, `--force-device-scale-factor=1`, `--font-render-hinting=none`, `--hide-scrollbars`, and `--window-size=1920,1920` for deterministic software-rasterized text auditing. Keeps its own Chrome behind `horch browser run-exclusive --hold` and adds `SIGTERM`/`SIGINT` handlers.
    - **L10 (`check_page.py`), L11 (`test_starter_page.py`), L12 (`video-direction` and `video-motion-match` skill instructions) — One-Shot Commands Behind Limit of 1**: Wrap Chrome `--screenshot` / `--print-to-pdf` invocations with `horch browser run-exclusive --` when `horch` is on `PATH` (falling back to direct invocation when `horch` is absent). Waiting for the lock runs before or within an adjusted command bound so queued previews do not spuriously fail.
    - **L13 (UI redesign and landing-page review reference snippets)**: Update the example Playwright snippet to connect to `horch browser endpoint` with `chromium.connectOverCDP` and an isolated `browser.newContext()` (disposing only the context, never closing the browser) when `horch` is present.

- **Chrome Process-Count Guard (D9)**:
  - Add a read-only process scanner in `horch-core` that lists running processes (via `ps` on Unix, or injected seam in tests), excludes Chrome helpers (command line contains `--type=`), and counts Chrome main processes whose `--user-data-dir` matches any known fleet profile pattern: the shared Chrome profile directory, `ui-prop-tester-profile-`, `cap-chrome-`, `materials-chrome-`, `video-render-chrome-`, `video-qa-text-audit-chrome-`, `ms-playwright/mcp-`, and `chrome-devtools-mcp/chrome-profile`.
  - Default limit is **3** fleet Chrome main processes (1 shared Chrome + 1 dedicated-Chrome script + 1 transient `ExternalChrome` test), overridable via `HORCH_BROWSER_GUARD_LIMIT`.
  - Evaluated on every task-ledger watchdog pass (and displayed in `horch browser status`).
  - When `count > limit` and the guard is armed: emit exactly **1** `NOTE` to the active run's orchestrator summarizing the total count, limit, breakdown by profile family, and directing attention to `horch browser status`; mark the guard disarmed until a subsequent pass observes `count <= limit`, at which point it re-arms.
  - The guard never kills any process.

- **Worker Briefing, Ticket Format, and Codex Execpolicy (D10)**:
  - Update the base worker briefing (`fleet-worker`) with explicit browser and test-concurrency rules: workers never start, kill, or stop a browser by hand (`horch browser stop` is operator-only); workers never run two copies of a test command at the same time; workers using `chrome-devtools` MCP pass `isolatedContext` set to their role.
  - Update the `ticket-writer` persona and the ticket format specification to state that no ticket step or `Check` command may instruct a worker to run two copies of a test command concurrently or start/stop a browser by hand.
  - Update the worker Codex execpolicy to allow `"horch", "browser", "endpoint"` and `"horch", "browser", "status"`, and explicitly mark `"horch", "browser", "stop"` as `forbidden`. Do not add `horch browser run-exclusive` to execpolicy `allow` because it executes an arbitrary child command; inside Codex sandboxes, the `horch` state root is already a writable root (ADR 0027), so `exclusive.lock` operates safely inside the sandbox.

## Testing Decisions

- **Test External Behavior Only**: Tests assert CLI stdout/stderr, JSON payloads, exit codes, filesystem lock/state transitions, CDP protocol messages sent over loopback, MCP stdio JSON-RPC frames, watchdog outbox `NOTE` lines, and real single-Chrome isolation outcomes. Neither implementation code nor test code may contain comments (ADR 0004). No test may launch 20 Chrome instances.
- **Modules to Test**:
  - **`horch-core` Browser Manager and Supervisor**:
    - `DevToolsActivePort` parsing and `/json/version` verification (fresh file, stale file with dead port, stale port reused by non-Chrome HTTP server, mismatched WebSocket path).
    - Concurrent start serialization under `DirLock` (two concurrent `endpoint` calls produce exactly one launch; exit-code-21 recovery).
    - Supervisor idle state machine under pinned/fake clock (active contexts reset idle timer, active/attached `/json/list` targets reset timer, recent `activity` lease prevents premature stop, idle exceeding timeout re-checks under `start.lock` and stops Chrome cleanly, `SIGTERM` exits cleanly between polls, dead supervisor is replaced on next `endpoint` call and on watchdog pass).
    - `horch browser stop` (graceful `Browser.close`, forced `SIGKILL` fallback when Chrome ignores close, `procid::is_same` guard against recycled PIDs, idempotent stop when already stopped).
    - `horch browser run-exclusive` (command mode serialization and exit-code forwarding; `--hold` mode printing `ACQUIRED`, blocking a second caller until stdin EOF, releasing immediately when holder exits or dies).
    - State sweep regression test proving `sweep` never removes the `browser` directory under `state_root`.
  - **`horch-core` Guard and Watchdog**:
    - Process-line parser distinguishing Chrome main processes from `--type=` helpers, matching all fleet profile families, catching PID-1 orphans, and ignoring personal Chrome profiles.
    - Watchdog guard integration: count `<= limit` sends no `NOTE`; count `> limit` sends exactly 1 `NOTE` on the first pass and 0 on repeated passes while still above limit; dropping to `<= limit` re-arms so a later excursion sends a new `NOTE`.
  - **`horch` MCP Wrapper, Roster, and Harness Launch**:
    - Stdio JSON-RPC integration test with a fake MCP child script verifying initial endpoint flag (`--cdp-endpoint` + `--isolated` for `playwright`; `--wsEndpoint` for `chrome-devtools`), normal `initialize` / `tools/list` / `tools/call` forwarding, transparent child restart with replayed `initialize` when the shared Chrome endpoint changes between calls, and clean child termination on stdin EOF without stopping Chrome.
    - Roster, harness launch, Codex execpolicy, and baseline oracle tests verifying all 6 Playwright entries, all 3 Chrome DevTools entries, `horch_exe` path resolution, updated `fleet-worker` briefing rules, and `horch browser stop` forbidden in Codex worker execpolicy.
  - **`ui-prop-tester` Browser Driver, Semaphore, and Fallbacks**:
    - Mock loopback CDP server tests verifying `Target.createBrowserContext({ disposeOnDetach: true })`, `browserContextId` passed on `Target.createTarget`, `Browser.grantPermissions`, and `Browser.setDownloadBehavior`, `Target.disposeBrowserContext` on shutdown, zero `Browser.close` calls in shared mode, and intact `test-external` in-place behavior.
    - Concurrency semaphore tests verifying 32 concurrent worker threads peak at `<= 4` (or `UI_PROP_TESTER_MAX_CONTEXTS`) simultaneous open contexts, wait time does not trigger connect timeout, and permits are released only after context disposal.
    - Endpoint resolution tests verifying `--own-chrome`, `HORCH_BROWSER_ENDPOINT`, `horch browser endpoint` invocation, error surfacing when `horch` fails, and Design A process-local single-Chrome fallback + clean exit when `horch` is absent (`UI_PROP_TESTER_NO_HORCH=1`).
    - Real single-Chrome integration suite (blocked until run `telemetry-ui` task T-29 lands on `main`) running all 46 `browser_driver` tests (including cookies, permissions, downloads, virtual time, `bfcache`, device scale, coverage, headers, and the 2 `ExternalChrome` tests) against 1 shared Chrome while asserting bounded concurrent Chrome count.
  - **Skill Scripts (L6–L12)**:
    - Self-tests and unit tests verifying `materials.mjs` attaches to a mock/shared endpoint with isolated context + `Emulation.setScrollbarsHidden` and retains its `CHROME_PATH` refusal check; verifying `capture.mjs`, `render_frames.mjs`, `text_audit.mjs`, `check_page.py`, and `test_starter_page.py` acquire the exclusive lock before starting Chrome timeouts and clean up on `SIGTERM`/`SIGINT`.
- **Prior Art in the Codebase**:
  - `DirLock` and its cross-process race/stale-lock tests in `horch-core` (`fsx` module, ADR 0070).
  - Detached watchdog lifecycle, binary-replacement checks, and outbox `NOTE` delivery tests in `horch-core` (`taskledger::watchdog`) and `horch` (`taskledger_watch`, ADR 0083, ADR 0159).
  - Pinnable clock testing via `HORCH_NOW` and `clock::install` (ADR 0073).
  - `declared_mcp_servers_are_strict_and_complete`, `baseline_oracles`, and Codex execpolicy tests in `horch-core`.
  - Existing `ui-prop-tester` browser integration harness and HTTP/WebSocket fixture server.

## Out of Scope

- **Headed shared browser mode**: The shared Chrome is always headless. Operators needing a headed browser for local inspection can use `ui-prop-tester --own-chrome` or `ui-prop-tester browser inspect`.
- **Cross-machine or remote Chrome sharing**: The shared Chrome binds strictly to `127.0.0.1` on the local machine.
- **Sharing or modifying the operator's personal Chrome profile**: The shared Chrome always uses its own fixed profile folder inside the `horch` state root and never touches the operator's default browser profile.
- **Automatic process killing by the D9 guard**: The guard only counts and notifies the orchestrator; it never kills Chrome processes.
- **Adding new runtime crate dependencies to `horch-core` or `horch`**: All loopback HTTP and minimal CDP calls use standard library sockets and existing crates.

### Later

- **Machine-wide concurrency limit for the `check` step of `horch ledger finish` (proposal P2)**: Serializing or capping concurrent heavy `check` steps (such as multiple workers running `cargo test --workspace`) via a state-root semaphore is deferred to a separate spec.

## Open Questions

1. **Scope of the shared Chrome: 1 per machine or 1 per run?**
   - **Options**:
     - **Option 1**: 1 shared headless Chrome per machine (keyed by the `horch` state root), shared across all runs, orchestrators, workers, and tests (D1).
     - **Option 2**: 1 shared headless Chrome per fleet run (keyed by run ID).
   - **Recommendation**: **Option 1 (1 per machine, D1)**. A machine running 2 or 3 concurrent fleet runs (such as `telemetry-ui` and `readable-branch-names`) would pay ~220 MB per run under Option 2 and would require every external CLI invocation and `cargo test` run to know which run ID it belongs to. Option 1 keeps baseline memory to a single ~220 MB instance for the whole laptop and keeps `DevToolsActivePort` discovery uniform across runs and standalone CLI calls, while `HORCH_STATE_DIR` still isolates test runs cleanly.
   - Decision: 1 shared Chrome for each fleet, keyed by the workspace id (`HORCH_WORKSPACE_ID`). This replaces the earlier decision "1 Chrome for each machine". A caller with no workspace id uses `browser/local/`. Reason: a fleet that stops or crashes its Chrome must not affect another fleet.
   - Decision: the shared and dedicated Chromes use `chrome-headless-shell`, never the operator's Google Chrome. Reason: macOS treats Google Chrome as an open app, so the operator's Chrome does not appear from the Dock when a fleet runs. `chrome-headless-shell` is also smaller (about 47 MB baseline and 18 MB for each context, against about 220 MB and 70 MB).

2. **Is a headed browser ever necessary?**
   - **Options**:
     - **Option 1**: Headless only for the shared Chrome; keep `--own-chrome` for any operator who explicitly wants a headed `ui-prop-tester` session locally.
     - **Option 2**: Support switching or running the shared Chrome in headed mode.
   - **Recommendation**: **Option 1 (Headless only)**. Zero `ui-prop-tester` tests require a headed browser, MCP teammates inspect rendered pages through screenshots and DOM/network snapshots, and a headed shared browser would steal window focus and pop up windows on the operator's desktop during background fleet work.
   - Decision: Option 1, headless only (orchestrator; the operator can change it)

3. **Should the shared Chrome use a fixed debugging port?**
   - **Options**:
     - **Option 1**: Ephemeral port (`--remote-debugging-port=0`) discovered through `DevToolsActivePort` and verified with `/json/version` (D2).
     - **Option 2**: Fixed port (such as `127.0.0.1:9333`).
   - **Recommendation**: **Option 1 (No fixed port, D2)**. A fixed port collides with other developer tools or test harnesses and encourages clients to attach blindly to whatever process owns that port. `--remote-debugging-port=0` with `DevToolsActivePort` plus `/json/version` verification eliminates port conflicts and guarantees clients attach only to `horch`'s verified browser.
   - Decision: Option 1, no fixed port (orchestrator; the operator can change it)

4. **Default per-process open context limit in `ui-prop-tester` (D6)**:
   - **Options**:
     - **Option 1**: Default limit of **4** open contexts per process (~500 MB total for 1 process; ~1.0 GB across 3 concurrent workers), overridable via `UI_PROP_TESTER_MAX_CONTEXTS`.
     - **Option 2**: Default limit of **8** open contexts per process (~780 MB for 1 process; ~1.9 GB across 3 concurrent workers).
   - **Recommendation**: **Option 1 (4 open contexts per process)**. Based on the measured 70 MB per trivial context (and ~100–140 MB for real app pages), 4 contexts keeps a single `browser_driver` run around 0.5 GB and 3 simultaneous fleet workers around 1 GB—safe on a 16 GB laptop—while still finishing the 46-test suite quickly on a warm shared Chrome.
   - Decision: Option 1, a limit of 4 open contexts for each process (orchestrator)

5. **Do these test seams match your expectations?**
   - **Options**:
     - **Option 1**: Use the proposed seams (`BrowserRuntime` in `horch-core` for 0-Chrome lifecycle/supervisor/guard unit tests, stdio fake-child tests for `horch browser mcp`, `EndpointProvider` + mock loopback CDP server in `ui-prop-tester` for context/semaphore/fallback tests, plus targeted single-Chrome integration tests).
     - **Option 2**: Require live Chrome processes across all unit and integration suites.
   - **Recommendation**: **Option 1 (Use the proposed seams)**. It directly satisfies the requirement that every behavior have a deterministic test seam without launching 20 Chrome instances, runs in milliseconds under CI (including environments without Chrome installed), and still validates real Chrome CDP isolation and rendering in the targeted single-Chrome integration suite.
   - Decision: Option 1, the proposed test seams (orchestrator)

## Further Notes

- **T-29 Blocker Constraint (Mandatory Ticket Sequencing)**: Run `telemetry-ui` task `T-29` currently edits `crates/ui-prop-tester/tests/browser_driver.rs` and `crates/ui-prop-tester/tests/support/mod.rs`. All changes to `crates/ui-prop-tester/tests/browser_driver.rs` and `crates/ui-prop-tester/tests/support/mod.rs` MUST be placed in tickets that are explicitly blocked until `T-29` has landed on `main`. All product changes (`horch browser`, `ui-prop-tester` driver context support, CLI `--own-chrome`, Design A fallback, context semaphore, MCP wrapper, teammate configs, skill scripts, guard, and briefings) can proceed independently without touching those two test files until `T-29` is on `main`.
- **Baseline Oracle Updates**: Modifying `mcp_servers` on the 6 browser teammates and adding browser/concurrency rules to `teammates/_base/fleet-worker.md` will change rendered briefings and launch commands; the tickets making those changes must bless the affected baseline oracle files (`HORCH_BLESS=1 cargo test -p horch-core --test baseline_oracles`).
- **Gate Parity**: Every implementation ticket must satisfy the repository's CI gate (`cargo test --workspace --locked && cargo clippy --workspace --bins --release --locked -- -D warnings`), `scripts/check-deps.sh`, and the zero-comments ratchet lint (ADR 0004).
- **ADR Alignment**: This design respects ADR 0004 (no comments in code), ADR 0005 (`--disable-features=MacAppCodeSignClone`), ADR 0027 (state root writable in Codex panes), ADR 0070 (`DirLock` for all cross-process locks), ADR 0073 (pinnable clock), ADR 0083 (supervisor binary replacement), ADR 0142 (Codex execpolicy prefix safety — no arbitrary-command wrapper in `allow`), ADR 0159 (detached supervisor with `SIGTERM` atomic flag), and ADR 0194 (bounded Chrome starts/stops and foreground-tab requirement for `render_frames.mjs`).
