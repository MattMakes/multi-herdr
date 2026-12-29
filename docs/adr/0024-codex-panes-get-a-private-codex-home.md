# Codex panes get a private CODEX_HOME that holds only their rules

Codex loads execpolicy rules at startup, and the fleet commands must be
allowed to run outside its sandbox, or a worker can neither report back nor
shut itself down. Codex reads rules only from `$CODEX_HOME/rules/*.rules`.
No flag or config key points 1 launch at a different set, so the only lever
is `CODEX_HOME` itself. `Rules::install` in
`crates/horch-core/src/harness/codex.rs` gives each codex pane a private
codex home. It links every entry of the real codex home except `rules/`,
and its `rules/` holds this launch's rules and nothing else. Auth, config,
plugins and `sessions/` resolve through the links to the real files, so a
rollout still lands where horch looks for the session id
([ADR 0040](0040-worker-session-ids-are-minted-by-horch-or-recovered-after-launch.md)).
Appending to the shared `rules/default.rules` instead would grant every
codex session on the machine whatever any fleet ever needed, forever.

Windows has no private codex home. Symlinks there need Developer Mode or an
elevated process, and a fleet that refused to start without one would be
worse than a shared rules file. So on Windows horch appends the missing
fleet rules to the shared `default.rules`, and the pane says so and does
not imply an isolation it does not have.

## Consequences

- `CODEX_HOME` points at the private home on the child process only. horch
  itself keeps the real one, so session discovery still reads the real
  sessions directory.
- The private home is built under the data root, outside every writable
  root of the sandbox. A review found the private homes under the state
  root, which every pane may write: a sandboxed worker could rewrite the
  rules, and drop the `forbidden` blocks, of a pane horch launches later.
- The private home is rebuilt on every launch and not cached, so an entry
  added to the real codex home since the last fleet is linked.
- Cleanup removes the links, never what they point at. This is the
  load-bearing safety property, and a test guards it: a regression would
  delete the operator's real codex home, auth, sessions and all, when a
  codex pane exits.
- After the agent exits the private home is removed, unless codex created
  something at its top level that was not there at launch and is not one of
  the caches codex writes in every home. That would be state in a directory
  nobody will look in again, so the directory is kept and named. A pane
  killed outright leaves its directory behind, and the role in the
  directory name says which pane it came from.
- The launch's skills replace only the private home's `skills` link. horch
  never follows that link, because following it would write into the
  operator's skills directory.
- A codex teammate with `inherit_plugins: false` is refused: codex has no
  CLI switch to disable the operator's other extensions.
- The worker rules narrow ledger access. A codex worker reaches the task
  ledger outside its sandbox only through the subcommands a worker runs.
  `add` and `reopen` take any `--check` command, which would then run
  unsandboxed, so they are `forbidden`. A subcommand no rule names runs in
  the sandbox.
- On Windows only allow rules go in the shared file. Every codex session
  reads it, so a `forbidden` worker rule would also refuse the command to
  the codex orchestrator and to the operator's own sessions. A rule whose
  pattern is already present is left alone, and a shared file that is not
  UTF-8 text is an error: rewriting it from nothing would drop the
  operator's own rules.
