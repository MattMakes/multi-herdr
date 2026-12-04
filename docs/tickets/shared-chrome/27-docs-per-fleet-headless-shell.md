# 27: Document the headless binary and 1 shared Chrome for each fleet

<!-- horch-ticket: 1 -->
**Persona:** primary `sonnet-feature`, fallback `opus` · **Parallel:** yes
**Kind:** docs
**Review:** none
**Check:** `cargo test -p horch-core --test architecture_doc`
**Own:** `docs/specs/shared-chrome.md`, `docs/architecture.md`, `CHANGELOG.md`, `docs/tickets/shared-chrome/`

## Goal

The docs must describe the final design: 1 shared `chrome-headless-shell` for each fleet, never
the operator's Google Chrome.

## Steps

1. Read the done reports of tickets 24, 25 and 26 (`horch ledger show`) and the code.
2. In `docs/specs/shared-chrome.md`, change the decision "1 Chrome for each machine" to "1 Chrome
   for each fleet", and add the decision "the shared and dedicated Chromes use
   `chrome-headless-shell`, never the operator's Google Chrome", with the reason (macOS treats
   Google Chrome as open; the operator's Chrome does not appear from the Dock).
3. In `docs/architecture.md`, show the state layout `browser/fleets/<workspace id>/`,
   `browser/local/`, `browser-bin/`, and the commands `horch browser binary`, `status --all`,
   `stop --all`.
4. In `CHANGELOG.md`, change the `## Unreleased` shared-Chrome entry to match. Keep each other
   line.
5. Run the Check. Commit. Run `horch ledger finish` in the foreground.

## Done when

- The Check passes, and each statement matches the code.
