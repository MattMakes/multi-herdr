# A sandboxed Claude pane writes the ledger through its parent

[ADR 0270](0270-the-ledger-folder-is-outside-the-write-roots-of-a-codex-pane.md)
closes the ledger folder to a sandboxed pane. A Codex pane leaves its sandbox
through an execpolicy rule. Claude Code has no such rule for 1 exact command,
and [ADR 0022](0022-sandboxed-claude-panes-force-sandbox-keys-horch-sets.md) refuses
`excludedCommands`. A sandboxed Claude pane with `horch_access: full` already
has 1 private socket, which its unsandboxed `horch worker` parent serves for the
git writes. So the parent also runs the `horch` commands of the pane, and the
pane has no write access to the ledger, the mail and the session records, and
no socket of a pane host.

The socket says which pane asks. The parent takes the role, the worker and the
environment from the brief, and accepts only a closed list of commands and
options. It also runs `horch ledger finish`. So the parent itself sees which
commit passed the check, and a land does not depend on a statement of the pane.
The check runs code of the worker, so it runs in `codex sandbox` with a profile
that is never wider than the pane.

Rejected: a sandbox profile of horch itself, because it would be a second
sandbox to maintain. A finish that stays in the pane and sends only its ledger
writes, because the land would still trust the pane.

## Consequences

- A test pins the closed list to the execpolicy rules of Codex, so the 2 ways
  out allow the same commands.
- The client sends the text of a file and not its path. The parent never reads a
  file for the pane.
- `horch ledger complexity` starts tools on the code of the worker, so it stays
  in the sandbox.
- `horch ledger finish` needs the program `codex` to run a check, and no login
  of it. Without `codex`, or with a setting that the profile cannot express, the
  finish stops before the check. It never runs a check without a sandbox.
- horch resolves the folder of a check just before the start and refuses it when
  the pane can change a link in its path. The folder can still change after
  that, and the check then has only the rights of the pane in the new place.
- A check outside the project folder only reads the project. A check in it can
  neither write nor, in a subfolder, read the names that Claude Code protects,
  such as `.claude` and `.mcp.json`: Codex takes a pattern only with `none`. The
  list of names is from Claude Code 2.1.355, and the patterns are tested on
  macOS and not on Linux.
- A built-in hook of the finish reads the settings of the project from the
  commit and not from the disk.
- When the pane ends, the parent leaves a running command alone, because a stop
  could cut a land. A finish whose pane ended mails its result and lands
  nothing, because its task is queued again. When only the socket is lost, the
  finish goes on and its result comes by mail. A second request starts no second
  finish.
- When the parent does not answer, a command fails and says so. It never writes
  the ledger directly.
- A pane does not start when git cannot name the git folder of its repository,
  because horch could not close that folder.
- A pane with no ledger task gets the socket too, and its `.git` is closed. Its
  worker leaves the changed files in place and names them in `horch done`.
- The state root stays readable, and the pane writes only its handoff folder in
  it. The Edit and Write tools are outside the OS sandbox, so deny rules close
  the mail and the messaging folder to them.
