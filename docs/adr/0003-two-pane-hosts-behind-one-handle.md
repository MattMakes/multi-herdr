# Two pane hosts behind one `PaneHost` handle

`horch` drives one of two pane hosts per fleet - the `herdr` TUI server
(`herdr`) or `herdr-core` plus the Herdr desktop app (`hc`) - through a single
`PaneHost` handle (`crates/horch-core/src/workspace/host.rs`). The backend is
resolved once when `RuntimeContext` is built, travels to panes in the brief,
and is recorded on every execution record and task-ledger worker row. A
verdict that a workspace or pane is gone comes only from the backend recorded
for it; when that host does not answer, state is kept untouched. Both hosts
can run side by side on one machine without colliding.

## Consequences

- **A different layout engine on `hc`.** The Herdr desktop app owns pane
  geometry. It exposes no rects, and its `pane.resize` works only on the shown
  tab. `horch` places workers in tabs of their own
  ([0245](0245-workers-never-share-the-orchestrators-tab.md)) and evens out a
  tab through the layout document of the core
  ([0246](0246-worker-tabs-keep-an-even-grid-in-the-herdr-app.md)).
- **An ambiguous backend is refused.** When both pane identities
  (`HERDR_PANE_ID` and `HC_TERMINAL_ID`) are set and no flag or `HORCH_BACKEND`
  names the backend, horch does not guess.
- **`pane_send_text` is refused on `hc`.** `hc send` pastes and submits with
  Enter only; there is no type-without-Enter primitive, so delivery uses only
  the `agent_prompt` path on `hc`.
- **Harness gate on `hc`.** `horch` relies on OSC 7501 status transitions to
  know when a pane is at its prompt. `horch spawn` on `hc` refuses any real
  harness not in `HC_STATUS_HARNESSES` before creating a pane.
- **A fleet stays on one host.** The two hosts have no bridge, so a running
  fleet cannot move between `herdr` and `hc`.
- **Weakened Bash sandbox on `hc`.** A sandboxed Claude agent on `hc` gets the
  `herdr-core` and `herdr-app` sockets in `allowUnixSockets` so `horch spawn`,
  `horch tell`, and `horch done` work from the pane. Because the `herdr-core`
  socket can run programs and write files outside the sandbox (`machine.exec`,
  `file.write`), Claude's Bash sandbox is no longer an isolation boundary on
  `hc`. `horch doctor` prints a note stating this trade-off.
