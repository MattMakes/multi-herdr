# Map: shared Chrome

Spec: `docs/specs/shared-chrome.md`

| # | Title | Blocked by | Wave |
|---|---|---|---|
| 01 | [Add `horch browser endpoint` and `status` with `BrowserRuntime`, `start.lock`, and sweep protection](01-horch-browser-endpoint-and-status.md) | | 1 |
| 02 | [Add CDP browser-context isolation to `ui-prop-tester` `BrowserDriver`](02-ui-prop-tester-browser-context.md) | | 1 |
| 03 | [Add `horch browser stop`, loopback CDP client, and detached idle-stop `supervise`](03-horch-browser-stop-and-supervisor.md) | 01 | 2 |
| 04 | [Add `ui-prop-tester` shared mode, `--own-chrome`, and Design A standalone fallback](04-ui-prop-tester-shared-mode-and-fallback.md) | 01, 02 | 2 |
| 05 | [Bound `ui-prop-tester` open browser contexts per process to 4](05-ui-prop-tester-context-semaphore.md) | 04 | 3 |
| 06 | [Add `horch browser run-exclusive` command and `--hold` lock mode](06-horch-browser-run-exclusive.md) | 03 | 3 |
| 07 | [Attach `materials.mjs` to shared Chrome with isolated context and exclusive fallback](07-materials-shared-chrome.md) | 06 | 4 |
| 08 | [Serialize dedicated Chrome and add signal cleanup in `capture.mjs` and `text_audit.mjs`](08-capture-and-text-audit-exclusive.md) | 06 | 4 |
| 09 | [Serialize dedicated Chrome, cap scene workers, and add signal cleanup in `render_frames.mjs`](09-render-frames-exclusive.md) | 06 | 4 |
| 10 | [Wrap one-shot Chrome commands in `check_page.py`, `test_starter_page.py`, and video skills](10-one-shot-chrome-exclusive.md) | 06 | 4 |
| 11 | [Add Chrome process-count guard and supervisor self-healing to `status` and watchdog](11-browser-guard-and-watchdog.md) | 06 | 4 |
| 12 | [Add `horch browser mcp` startup wrapper and Claude harness `horch_exe` resolution](12-horch-browser-mcp-wrapper.md) | 11 | 5 |
| 13 | [Add `horch browser mcp` restart detection and `initialize` handshake replay](13-horch-browser-mcp-restart.md) | 12 | 6 |
| 14 | [Route the 9 teammate browser MCP entries through `horch browser mcp`](14-teammate-browser-mcp-entries.md) | 12 | 6 |
| 15 | [Update UI redesign and landing-page reference snippets to use shared Chrome](15-reference-playwright-snippets.md) | 12 | 6 |
| 16 | [Document shared Chrome state in `docs/architecture.md` and add `CHANGELOG.md` entry](16-architecture-and-changelog.md) | 05, 07, 08, 09, 10, 13, 14, 15 | 7 |

## Waves

- Wave 1: 01, 02
- Wave 2: 03, 04
- Wave 3: 05, 06
- Wave 4: 07, 08, 09, 10, 11
- Wave 5: 12
- Wave 6: 13, 14, 15
- Wave 7: 16

## Critical path

01 -> 03 -> 06 -> 11 -> 12 -> 13 -> 16

## Open questions

None.
