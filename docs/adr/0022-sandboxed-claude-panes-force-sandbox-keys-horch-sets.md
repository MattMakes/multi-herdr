# Sandboxed Claude panes force the sandbox keys horch sets

A teammate's `sandbox:` block turns on Claude Code's sandbox for its pane.
`SANDBOX_FORCED` in `crates/horch-core/src/harness/claude.rs` lists 4
`sandbox` keys that horch sets on every sandboxed launch whatever the
teammate file says, and `Roster::check` rejects a file that sets one to
anything else. Each closes a way out of the sandbox:

- `enabled: true`: the field means "sandbox this pane".
- `failIfUnavailable: true`: Claude Code exits at startup and does not run
  commands unsandboxed.
- `allowUnsandboxedCommands: false`: no retry outside the sandbox. Given
  through `--settings`, it also makes the sandbox admin-required, so a
  repository's `.claude/settings.json` cannot widen it.
- `network.strictAllowlist: true`: a host outside `allowedDomains` is
  denied in every permission mode, auto mode's per-command domains
  included.

Claude Code's sandbox wraps Bash only. A sandboxed pane must keep the Read,
Grep, Glob, Edit and Write tools inside the same bounds as its shell, so
each path horch opens or closes is stated twice: in `sandbox.filesystem`
for Bash and in `permissions` for the file tools. horch also sets
`permissions.blockReadsOutsideWorkingDirectories`, without which Read, Grep
and Glob read what the sandbox denies to a shell command. The rules of what
a sandboxed pane may reach are in
`docs/security/sandboxed-pane-horch-access.md`.

## Consequences

- `Roster::check` also refuses `excludedCommands` (Claude Code runs those
  commands outside the sandbox) and `filesystem.disabled`.
- A sandboxed launch is refused on a host that cannot run the sandbox:
  macOS needs `/usr/bin/sandbox-exec`, Linux needs `bwrap` and `socat`,
  and no other OS runs it.
- A sandboxed teammate whose `settings` is a file path is refused: the file
  would replace horch's overlay
  ([ADR 0016](0016-claude-panes-get-one-settings-overlay-that-sheds-ambient-state.md))
  and drop the sandbox.
- `blockReadsOutsideWorkingDirectories` also closes the home directory to
  sandboxed commands. The block's `allowRead` re-opens what the teammate
  needs.
- Each `allowRead` and `allowWrite` path of the block becomes a working
  directory. Otherwise Claude Code asks before any Bash command that names
  such a path (live probe, Claude Code 2.1.318). A `Read(...)` allow rule
  does not pass `blockReadsOutsideWorkingDirectories`, so a working
  directory is the only way to open a path to the Read tool.
- A working directory is open to Edit and Write too, so a read-only path
  gets an `Edit(...)` deny rule. In Claude Code an `Edit(...)` deny closes
  a path to both Edit and Write, and a `Write(...)` deny has no effect. A
  rule path that starts with `//` is absolute; a single `/` is relative to
  the settings file.
- For Bash `sandbox.filesystem.denyWrite` wins over `allowWrite`. That
  closes a directory even inside a writable state root.
- The launch's own skills bundle and each roster folder that `horch spawn`
  reads are open to read and closed to write, for every tool. A pane that
  could edit the roster could re-brief the roles it spawns.
- Claude Code denies `.git` writes inside the working directory by
  default. A sandboxed pane with a git broker (a ledger worker with full
  horch access) keeps the git common dir and the project's `.worktrees`
  folder closed to writes: it writes only the worktree root that horch
  gives it outside the project, and its commits go through the broker. A
  sandboxed pane with full horch access and no broker gets the git common
  dir (for commits) and `.worktrees` (for `git worktree add`) in
  `allowWrite`.
