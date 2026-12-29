# A sandboxed Claude pane writes the ledger through its parent

ADR 0270 closes the ledger folder to a Codex pane, and an execpolicy rule runs
each allowed `horch` command outside the sandbox. Claude Code has no such rule
for 1 exact command, and ADR 0022 refuses `excludedCommands`. A sandboxed
Claude pane with `horch_access: full` already has 1 private socket, which its
unsandboxed `horch worker` parent serves for the git writes. So the parent now
also runs the `horch` commands of the pane, and the pane has no write access to
the ledger folder, the mail and the session records, and no socket of a pane
host.

The socket says which pane asks. The parent takes the role, the worker, the
workspace and the environment from the brief, and accepts only a closed list of
commands and options. It also runs `horch ledger finish`. So the parent itself
sees which commit passed the check, and a land does not depend on a statement of
the pane. The check runs code of the worker, so it runs in `codex sandbox` with
a profile that horch makes from the sandbox settings of the pane.

A sandbox profile of horch itself was not chosen: it would be a second sandbox
to maintain. A finish that stays in the pane and sends only its ledger writes
was not chosen either, because the land would still trust the pane.

## Consequences

- `COMMANDS` in `crates/horch-core/src/messaging/broker/commands.rs` is the
  closed list. A test pins it to `teammates/_base/codex-execpolicy.md`, so the 2
  ways out allow the same commands. `horch spawn --exact` is on the list only
  for a teammate with a `spawn_only` list.
- The client sends the text of a file and not its path, at most 1 MiB for each
  file. The parent never reads a file for the pane.
- `horch ledger complexity` starts tools on the code of the worker, so it stays
  in the sandbox and reads the ledger there.
- `horch ledger finish` needs the program `codex` when it runs a check or a
  sweep. It needs no login: the check has its own empty `CODEX_HOME`. Without
  `codex`, or with a setting that the profile cannot express, the finish stops
  before the check and gives the reason. It never runs a check without a
  sandbox. The check gets the same few variables as the check of a Codex pane
  ([ADR 0085](0085-codex-worker-checks-run-in-the-pane-sandbox.md)).
- The profile is never wider than the pane. `<state root>-broker/<record
  id>.sandbox.json` records the settings of the launch, and the pane cannot
  write that folder. The only additions are a temp folder of the check and a
  folder that horch made for it, such as a clean copy.
- A check runs in the folder that the ledger records. horch resolves it 1 time,
  just before the start, and refuses it when the pane can change a link in its
  path or when it is closed to the pane (`PaneSandbox::check_rules`). No write
  rule names a folder that the pane can replace: the rule of the worktree root
  already opens the worktree. Between the resolve and the start of Codex the
  folder can still change, and the check then has only the rights that the pane
  has in the new place.
- A check outside the project folder only reads the project. A check in the
  project folder cannot write the names that Claude Code protects from its own
  sandbox, such as `.claude`, `.mcp.json`, `.vscode` and the shell start files
  (`KEPT_IN_THE_PROJECT`, `CLOSED_IN_EACH_SUBFOLDER`). Codex takes a pattern only
  with `none`, so such a check also does not read these names in a subfolder of
  the project. The list is from the documentation and the program text of Claude
  Code 2.1.355 and the source of its sandbox. The patterns are tested on macOS
  and not on Linux.
- A built-in hook of the finish starts the sandbox of its programs in the
  recorded worktree too. It reads the settings of the project from the commit
  and not from the disk. `rust-format` runs `rustfmt` in `/`, where no toolchain
  file of the worktree applies. It passes `rustfmt` the settings file on the
  disk only when that file equals the one of the commit, and else it is broken.
- A command of the pane ends after 60 min, and `horch ledger finish` after 3
  times the longest check limit and 60 min. The message says how to go on. When
  the pane ends, the parent waits 30 s for a running command and then leaves it.
  It does not stop the command, because that could cut a land.
- A command that closes its own pane can leave the files that the pane sent. The
  next sandboxed pane removes them when they are over 2 h old and their pane has
  no parent.
- A pane does not start when git cannot name the git folder of its repository,
  because horch could not close that folder. In a worktree of a bare repository
  the repository is closed. When the worktree is inside it, only the entries of
  git are closed (`GIT_ENTRIES` in `claude.rs`).
- A finish goes on when its pane waits, compacts or loses its socket, and its
  result comes by mail. A second request starts no second finish. When the pane
  has ended, the finish mails its result and lands nothing, because its task is
  queued again. `--wait` and `--json` are refused in these panes.
- When the parent does not answer, a command fails and says so. It never writes
  the ledger directly.
- A pane with no ledger task gets the socket too. `horch tell`, `note`, `inbox`,
  `done` and `spawn` work there. `.git` is closed in it, so its worker leaves the
  changed files in place and names them in `horch done`.
- The state root stays readable. The pane writes 1 folder in it, the handoff
  folder of its workspace. The Edit and Write tools are outside the OS sandbox,
  so deny rules close the mail and the messaging folder of the workspace to
  them.
- A launch opens no pane host socket and no pane host program. A sandboxed pane
  cannot run `hc`, `herdr-app` or `herdr`.
- A pane that an older horch started keeps its old grants until it ends.
