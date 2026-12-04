# 03: Audit every place where multi-herdr starts Google Chrome

<!-- horch-ticket: 1 -->
**Persona:** primary `researcher`, fallback `opus` · **Parallel:** yes
**Kind:** report
**Review:** none
**Check:** `test -s docs/research/chrome-launch-sites.md`
**Own:** `docs/research/chrome-launch-sites.md`

## Goal

The operator sees 20 or more Chrome instances on 1 laptop. The memory use is too high. The target
is 1 shared Chrome instance for each machine. This ticket collects the facts for that design. It
changes no code. Its result is the file `docs/research/chrome-launch-sites.md`.

## Known facts (verified 2026-12-01)

- `cargo test -p ui-prop-tester --test browser_driver` has 46 tests. Each test starts its own Chrome
  through `ChromeProcess::launch` in `crates/ui-prop-tester/src/browser/process.rs`. Each Chrome has
  its own temporary profile `ui-prop-tester-profile-*`.
- 1 run of that test binary held 21 Chrome instances at the same time, about 160 MB each before
  helper processes. Those instances had no `--headless` flag.
- `crates/ui-prop-tester/tests/support/mod.rs` has `ExternalChrome::launch` (line 218), a second
  launcher, with `--headless`.
- The check of most runs is `cargo test --workspace`, so each fleet task starts these instances.
- 6 teammate files start the Playwright MCP server with `npx -y @playwright/mcp@latest`:
  `design-critic`, `frontend-developer`, `design-system-engineer`, `landing-page-builder`,
  `motion-engineer`, `qa-engineer`. `landing-page-builder` also names `chrome-devtools`.
- Scripts that can start a browser include `skills/video-capture/scripts/capture.mjs`,
  `skills/video-capture/scripts/materials.mjs`, `skills/video-render/scripts/render_frames.mjs`,
  `skills/video-qa/scripts/text_audit.mjs`, `skills/one-page-design/scripts/check_page.py` and
  `skills/incremental-game-design/scripts/pw_bench.py`.

## Steps

1. Search `crates`, `skills`, `scripts`, `teammates` and `docs/recipes` for each browser start:
   `Command::new` with a Chrome path, `chromium.launch`, `puppeteer.launch`, `playwright`,
   `chrome-devtools`, `--remote-debugging-port`, `--headless`, `chrome-headless-shell`. Do not
   search `target`, `.worktrees`, `node_modules` or `docs/tickets`.
2. Write 1 table row for each launch site: file and line, who calls it (test, CLI command, skill
   script, MCP server of a teammate), headless or headed, profile folder, how many instances 1 call
   can hold at the same time, and what stops the instance (include the case of a killed parent).
3. For `ui-prop-tester`, answer these questions with file and line:
   - Can `BrowserDriver` attach to a Chrome that already runs, from a WebSocket URL? Name the
     config field and the tests that use it.
   - Does a driver use `Target.createBrowserContext`, or does it assume it owns the whole browser
     (cookies, storage, permissions, window size, coverage, `Browser.close`)?
   - Which tests need a headed browser, a fresh profile, or a browser-level setting? List them.
   - Why do the 21 instances have no `--headless`, when `support::config` sets `headless: true`?
   - Does a killed test binary leave Chrome instances? Process 49092 had parent PID 1 while its
     instances lived. Explain from the code; do not kill processes.
4. For the Playwright MCP server and the Chrome DevTools MCP server, read their current
   documentation. Report the flags that attach to a running browser (for example a CDP endpoint),
   the isolation between 2 clients of 1 browser, and the default profile and lifetime.
5. For each script of the known facts, report if it can take a CDP endpoint or a WebSocket
   endpoint in place of its own launch, and which library call does that.
6. Report how Chrome behaves when a second process starts it with the same `--user-data-dir`, and
   where it writes `DevToolsActivePort`. Give the source of each claim. Mark a claim you did not
   test as not tested.
7. Compare 3 designs in at most 1 page. Give facts for each, not a preference:
   - A: 1 Chrome for each process, shared by its tests through browser contexts.
   - B: 1 Chrome for each machine, started on demand from a fixed profile in the horch state
     folder, found through `DevToolsActivePort`, with a rule that stops it when no client is left.
   - C: a machine-wide limit on the count of instances, with no sharing.
   For each: memory of 1 context against 1 instance if you can measure it, isolation risks,
   lifetime and leak risks, and the launch sites it covers.
8. Commit the report. Add no attribution line. Run `horch ledger finish`.

## Out of scope

- Change no code, no test, no teammate file and no skill.
- Do not stop or start processes of other workers. A read-only `ps` is permitted.
- Run `telemetry-ui` task T-29 edits `crates/ui-prop-tester/tests/browser_driver.rs` and
  `crates/ui-prop-tester/tests/support/mod.rs` now. Read them; do not edit them.

## Done when

- `docs/research/chrome-launch-sites.md` has the table of step 2 and the answers of steps 3 to 7.
- Each claim has a file and line, a command with its output, or a URL.
- The check passes.
