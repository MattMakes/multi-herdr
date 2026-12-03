# 24: The shared Chrome uses `chrome-headless-shell`, never the operator's Google Chrome

<!-- horch-ticket: 1 -->
**Persona:** primary `opus-hardening`, fallback `rust-developer` · **Parallel:** yes
**Kind:** fix
**Review:** light
**Check:** `cargo test -p horch-core --test browser_endpoint --test browser_guard && cargo test -p horch --test browser_cli --test browser_exclusive --test browser_mcp && cargo fmt --all --check`
**Own:** `crates/horch-core/src/runtime/bins.rs`, `crates/horch-core/src/runtime/context.rs`, `crates/horch-core/src/browser/endpoint.rs`, `crates/horch-core/src/browser/install.rs`, `crates/horch-core/src/browser/mod.rs`, `crates/horch/src/cmd/browser.rs`, `crates/horch-core/tests/`, `crates/horch/tests/`, `scripts/live/shared-chrome.sh`, `docs/live-checks/shared-chrome.md`

## Goal

The operator's own Google Chrome must always start. Today `horch browser endpoint` starts
`/Applications/Google Chrome.app/Contents/MacOS/Google Chrome --headless`. macOS then treats
Google Chrome as open: a click on the Dock icon goes to the headless instance, which has no
window, and the operator's Chrome does not appear. The shared Chrome must use a separate
headless-only binary, `chrome-headless-shell`, which is not an app bundle.

## Facts

- `runtime/bins.rs` has `chrome_installs` and `chrome_bin`. They find Google Chrome, Chromium or
  a `chrome` name on `PATH`. `endpoint.rs` starts the shared Chrome with that binary.
- `npx -y @puppeteer/browsers install chrome-headless-shell@stable --path <dir>` downloads the
  binary and prints 1 line: `chrome-headless-shell@<version> <binary path>`. `npx` is already
  required by `horch browser mcp`.
- The installed horch state folder is `<state root>`. Put the binary under
  `<state root>/browser-bin/`.

## Steps

1. Add `horch browser binary`. It prints the path of the headless binary. Resolution order:
   1. `HORCH_BROWSER_CHROME` (read in `runtime/context.rs` only), when set.
   2. A `chrome-headless-shell` that is already under `<state root>/browser-bin/`.
   3. Else install it with the `npx` command above into `<state root>/browser-bin/`, under the
      lock `<state root>/browser-bin/install.lock`, with a time limit of 300 s. Print 1 line on
      stderr while it installs.
   Never use Google Chrome, Chromium or a `chrome` name on `PATH` for the shared Chrome. When
   each step fails, exit 1 with 1 line that names `HORCH_BROWSER_CHROME` and the `npx` command.
2. `horch browser endpoint` starts the binary of step 1. Keep the profile, port and lock
   behaviour. Remove a flag that the headless shell does not accept; keep each flag that it does.
3. Write the tests first, with a fake `npx` and a fake binary, and start no real Chrome:
   resolution order, a single install for 2 callers at once, an install failure, and that
   `endpoint` never starts a path that contains `Google Chrome.app`.
4. Run the live check `scripts/live/shared-chrome.sh` with the real headless shell 1 time. Update
   the script and its result file where the binary changes a step. Record in the result file
   that the operator's Google Chrome opens from the Dock while the shared Chrome runs: check
   with `lsappinfo list | grep -c "Google Chrome"` before and after `horch browser endpoint`
   (the count must not change).
5. Run the Check, `cargo clippy --workspace --bins --release -- -D warnings`, and
   `horch ledger complexity`. Copy this ticket file from
   `/Users/matthewscott/repo/multi-herdr/docs/tickets/shared-chrome/24-headless-shell-binary.md`
   into the same folder of your worktree and commit it unchanged.
6. Commit. Run `horch ledger finish` in the foreground.

## Out of scope

- `ui-prop-tester` and the skill scripts (ticket 26). One shared Chrome per fleet (ticket 25).
- Do not change `chrome_installs` for other callers. Add no code comments.

## Done when

- The Check passes. The live check passes with the headless shell, and the `lsappinfo` count
  does not change.
