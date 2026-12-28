# A Codex worker's check runs in the sandbox of its pane

`horch ledger finish` runs outside a Codex worker's sandbox, and the check
runs code the worker wrote. So for a Codex worker, `finish::CodexSandbox`
runs the check `command` in a shell inside the `codex sandbox` of its pane,
writable only in the worktree and the state dir, not with the operator's
full rights (#181). A check that writes outside fails, and the file is never
made. The complexity sweep reads and builds the same code, so
`complexity::Place` starts each of its tools through the same sandbox. The
same check of a Claude worker runs unsandboxed and writes the file, because
its host already allows it.

## Consequences

- A sandboxed check still has the task's timeout (#181 with #160).
  `finish` fails the check with the timeout, and neither the check's
  processes nor the `codex sandbox` parent outlive it.
- `/tmp` is read-only inside the Codex sandbox, so the inner shell gets the
  pane's TMPDIR. Only the shell gets it: `codex sandbox` reads its own
  `TMPDIR` for the profile's `":tmpdir"="read"` entry, so a pane TMPDIR on
  `codex` makes that dir read-only for the check. A `finish` run from a
  Codex pane inherits the pane TMPDIR, so `codex` runs without one.
- The sandbox comes from the arguments of horch only. Each command gets its own
  empty `CODEX_HOME` in the folder of the broker sockets, which no pane can
  write, so Codex reads no settings of the operator, of the project or of the
  branch. `CheckCommand` removes the folder when the command ends. A horch
  process that is killed leaves its folder there.
- The operator's setting for inherited variables does not apply either. horch
  passes `shell_environment_policy.inherit="core"`, because all variables of
  horch would include tokens. A check that needs another variable sets it in its
  command. To read only this value from the operator was not chosen: the same
  check would then pass on 1 host and fail on another. The check of a sandboxed
  Claude pane has the same rule.
- So the inner program gets few variables, and `-C` sets the current folder.
  `CodexSandbox::command` gives the inner program
  its `TMPDIR`, a `uv` cache in it, `CARGO_HOME` when the state dir has the
  `cargo` folder of the Codex panes, and its own current folder. Without that
  folder, cargo reads the crates that `~/.cargo` already has.
- The check and the sweep have the network of the pane: only through the proxy
  of Codex, with no Unix socket of the host
  ([ADR 0142](0142-codex-panes-escape-the-sandbox-only-by-an-exact-execpolicy-prefix.md)).
  On Linux this also stops a test that opens its own Unix socket. When the
  log of a failed check has a refused operation there, the message of the
  check names this cause.
- A sweep tool that the sandbox stops fails the step. The note names the
  sandbox and gives the error of the tool.
- `horch ledger complexity` adds no sandbox: it runs inside the one of the
  pane, and reads the closed ledger there
  ([ADR 0270](0270-the-ledger-folder-is-outside-the-write-roots-of-a-codex-pane.md)).
- Reviewers write into `codesweep::review_root`, `<project>/.horch/reviews`,
  which ignores itself in git. A Codex sandbox may write its working tree,
  not the ledger's evidence folder.
