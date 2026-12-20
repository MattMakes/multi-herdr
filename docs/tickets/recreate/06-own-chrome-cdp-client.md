# 06: Own Chrome DevTools Protocol client with 1-tab-per-worker isolation

<!-- horch-ticket: 1 -->
**Persona:** primary `opus-hardening`, fallback `opus` · **Parallel:** yes
**Kind:** security
**Review:** full
**Check:** `python3 -m unittest discover -s tests/skills/app-recreate -p 'test_cdp_client.py' && python3 -m unittest discover -s scripts/skill-intake/tests -p 'test_repo_rules.py' && python3 scripts/comments/comment_lint.py check && python3 scripts/deadcode/dead_lint.py check`
**Skills:** `tdd`, `security-review`, `api-contracts`
**Own:** `skills/skill-intake/scripts/intakelib/recreate/cdp.py`, `skills/skill-intake/scripts/intakelib/recreate/cmd_browser.py`, `tests/skills/app-recreate/test_cdp_client.py`
**Do not touch:** `crates/horch-core/src/browser/`, `crates/horch/src/cmd/browser.rs`, `skills/app-recreate/scripts/recreate.py`, `scripts/skill-intake/tests/`

Spec: `docs/specs/recreate.md` (Implementation Decision 6: Own CDP client; User Stories 20–23, 54–55; Test Seam 3; Testing Decisions item 9).

## Goal

Build our own standard-library Python Chrome DevTools Protocol client over loopback HTTP and RFC 6455 WebSocket that attaches to 1 shared headless Google Chrome instance (via `horch browser endpoint`, an explicit loopback endpoint test seam, or a standalone directory-locked Chrome fallback) and isolates each concurrent worker in its own `disposeOnDetach: true` browser context and tab.

## Requirements

- **Clean-room and supply-chain constraints**: This is a clean-room rewrite. Never read `/Users/mascott/projects/rea` or `/Users/mascott/projects/v1/multi-herdr/ai_docs/research/rea/`. Zero Playwright, Puppeteer, Selenium, `websocket-client`, or any other third-party library or browser tool. Standard-library Python 3.11+ only; the operator's already-installed Google Chrome is the sole permitted external program. Zero code comments (ADR 0004), zero use of the prohibited API key environment variable (ADR 0008), plain printable ASCII only under `skills/skill-intake/`.
- **Endpoint resolution & shared Chrome reuse**:
  - Resolve the loopback CDP WebSocket debugger URL through Test Seam 3: explicit `--endpoint` / `APP_RECREATE_CDP_ENDPOINT` loopback URL first (refusing non-loopback hosts), else `horch browser endpoint --json` when `horch` is available, else a standalone 1-instance shared headless Chrome behind a cross-process directory lock (ADR 0070) launched with `--disable-features=...MacAppCodeSignClone` (ADR 0005) and bounded start/stop retries (ADR 0194).
- **RFC 6455 WebSocket + CDP session engine (`cdp.py`)**:
  - Implement loopback HTTP GET (`/json/version`, `/json/list`) and RFC 6455 WebSocket client framing (text/ping/pong/close frames, client masking, fragmented frames, payload lengths 125 / 126 / 127) strictly over standard `socket`.
  - Correlate CDP replies strictly by integer command `id`, supporting out-of-order replies and ignoring unknown IDs.
  - Fail cleanly on malformed wire JSON, notifying each pending caller/subscriber at most once.
  - Enforce per-command timeouts and refuse sends after close.
- **1-tab-per-worker isolation & safety**:
  - Always create an isolated browser context via `Target.createBrowserContext({"disposeOnDetach": True})`, open 1 tab scoped to that `browserContextId` via `Target.createTarget`, attach with `Target.attachToTarget({"targetId": ..., "flatten": True})`, and dispose the context via `Target.disposeBrowserContext` on teardown.
  - Never use the default browser context and never send `Browser.close` to the shared Chrome instance.
  - Enforce an explicit origin allowlist before navigation and on recorded URLs, and strip URL userinfo credentials (`user:pass@`) while preserving the rest of the URL spelling.
- **CLI seam (`cmd_browser.py`)**: Add `recreate browser` subcommand (e.g., `probe`, `session-check`) accepting `--endpoint`, `--allow-origin`, and `--url` so Test Seam 1 and Test Seam 3 drive the CDP client through the CLI.

## Steps

1. Write failing hermetic tests in `tests/skills/app-recreate/test_cdp_client.py` backed by an in-process Python loopback mock CDP server (0 Chrome processes) covering: WebSocket handshake and frame sizes, out-of-order command ID correlation, unknown ID ignoring, malformed wire JSON single-notification failure, per-command timeout, send-after-close refusal, origin allowlist enforcement, URL credential stripping, and `Target.createBrowserContext({disposeOnDetach: true})` + `Target.disposeBrowserContext` lifecycle with zero `Browser.close` calls.
2. Add a real-Chrome integration test in `tests/skills/app-recreate/test_cdp_client.py` (using 1 shared headless Chrome instance when Chrome is installed on the host, failing clearly if Chrome is expected or skipping cleanly only when no Chrome binary exists on CI) that launches 2 concurrent workers against 2 distinct local loopback fixture pages setting distinct cookies, `localStorage`, and fetch requests, verifying both workers receive completely separate recordings with zero cross-tab leakage and the shared Chrome instance remains alive afterward.
3. Implement `skills/skill-intake/scripts/intakelib/recreate/cdp.py` and `cmd_browser.py`.
4. Run the Check command and verify both hermetic mock-CDP tests and the real-Chrome 2-worker isolation test pass cleanly.

## Done when

The Check passes, hermetic mock-CDP tests verify every protocol and safety invariant with 0 Chrome processes, and the real-Chrome test proves 2 concurrent workers on 2 isolated tabs of 1 shared Chrome instance get separate recordings without leaking storage or closing Chrome.
