# 26: `ui-prop-tester` and the skill scripts use the headless binary of horch

<!-- horch-ticket: 1 -->
**Persona:** primary `backend-developer`, fallback `opus` · **Parallel:** yes
**Kind:** fix
**Review:** light
**Check:** `cargo test -p ui-prop-tester --test browser_context --test browser_endpoint --test browser_semaphore --test browser_settle && cargo test -p horch-core --test skills_catalog && node skills/video-capture/scripts/capture.mjs --self-test && node skills/video-capture/scripts/materials.mjs --self-test && node skills/video-qa/scripts/text_audit.mjs --self-test && python3 -m pytest -q skills/one-page-design/scripts/tests/test_starter_page.py`
**Own:** `crates/ui-prop-tester/src/browser/process.rs`, `crates/ui-prop-tester/tests/browser_endpoint.rs`, `skills/video-capture/scripts/`, `skills/video-qa/scripts/text_audit.mjs`, `skills/video-render/scripts/`, `skills/one-page-design/scripts/`, `skills/video-direction/SKILL.md`, `skills/video-motion-match/SKILL.md`
**Do not touch:** `crates/ui-prop-tester/tests/support/mod.rs`, `crates/ui-prop-tester/tests/browser_driver.rs`

## Goal

A dedicated Chrome that `ui-prop-tester` or a skill script starts must not be the operator's
Google Chrome, for the same reason as ticket 24: macOS then treats Google Chrome as open and the
operator's Chrome does not appear from the Dock.

## Facts

- Ticket 24 adds `horch browser binary`, which prints the path of `chrome-headless-shell` and
  installs it when it is missing.
- `find_chrome` in `crates/ui-prop-tester/src/browser/process.rs` and the Chrome lookup of each
  skill script find Google Chrome first. `CHROME_PATH` overrides it in the scripts.
- `skills/video-qa/` is near its size limit (test `skills_bundled_size_budget`). Keep the change
  there small.

## Steps

1. When `horch` is on `PATH` and no explicit path is set (`CHROME_PATH`, `--chrome`), each caller
   uses the path that `horch browser binary` prints. An explicit path still wins.
2. Without `horch`, keep the lookup that exists today.
3. Check that each Chrome flag that a script passes works with `chrome-headless-shell`
   (`--screenshot`, `--print-to-pdf`, `--window-size`, `--hide-scrollbars`, `--headless=new`).
   Remove or change a flag that does not. Run 1 real screenshot with the headless shell for each
   script that takes one.
4. Write the tests first with a fake `horch` and a fake binary. Start no real Chrome in them.
5. Run the Check, then `horch ledger complexity`. Copy this ticket file from
   `/Users/matthewscott/repo/multi-herdr/docs/tickets/shared-chrome/26-dedicated-chrome-binary.md`
   into the same folder of your worktree and commit it unchanged.
6. Commit. Run `horch ledger finish` in the foreground.

## Out of scope

- `crates/horch-core` and `crates/horch` (tickets 24 and 25). Add no code comments.

## Done when

- The Check passes. The done report lists each flag change and each real screenshot run.
