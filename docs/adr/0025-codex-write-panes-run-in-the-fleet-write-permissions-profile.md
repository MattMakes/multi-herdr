# Codex write panes run in the fleet_write permissions profile

A codex write pane launches in `fleet_write`, a permissions profile that
`crates/horch-core/src/harness/codex.rs` defines with `-c` pairs. It
extends codex's `:workspace`. The pane's folder is writable throughout,
`.git`, `.agents` and `.aws` too, which `:workspace` keeps read-only, so a
codex worker can commit and make worktrees. `.codex` stays read-only, because
a later pane loads it, and so does each git config of the repository, because
git and horch read it outside the sandbox
([ADR 0271](0271-each-git-call-uses-the-strict-options.md)). Everything else
stays read-only, `/tmp` and the system temp dir as well. The network is on
through the proxy of Codex
([ADR 0142](0142-a-codex-pane-leaves-its-sandbox-by-an-exact-execpolicy-prefix-and-changes-mode-through-its-tui.md)).
The sandbox itself keeps processes apart: a sandboxed command can signal
only processes in its own sandbox.

The state root is the pane's extra writable root, for its temp dir and its
handoff file. Not all of it is open. The task ledger is closed
([ADR 0270](0270-the-ledger-folder-is-outside-the-write-roots-of-a-codex-pane.md)),
and so are the folders with content for a later pane
([ADR 0267](0267-programs-that-horch-installs-live-in-the-data-root.md)) and
the mail, the messages and the telemetry: horch acts on these files, and a
file does not prove who wrote it. A fleet command in a pipe or a script runs
sandboxed, so it is refused with the plain command to run.

## Consequences

- Each pane gets a private temp dir under the state root, because `/tmp`
  and the system temp dir are read-only in the profile. The folder of these
  temp dirs is a root of its own, so that no command can move or replace it.
- With the read-only git config, commit, rebase, fetch and worktrees work
  (codex-cli 0.177.3). `git config`, `git remote add` and `git branch -m` fail,
  and `git push -u` pushes but sets no upstream. A merge or a checkout that
  changes a tracked file of `.codex` fails in the pane, so the operator or a
  pane of another harness does it.
- The read-only entries are made at the launch. A submodule or a worktree that
  is added later has none until the next launch. A folder with no repository
  gets none, because an entry for a missing file makes `git init` fail.
- A plan pane defines the profile too, and selects read-only in the profile
  form (`default_permissions=":read-only"`, not `-s read-only`). Codex
  lists a profile in its `/permissions` menu only if it was defined at
  launch, and `horch mode <role> write` and `horch mode <role> plan` switch
  there.
- A write pane selects the profile and never also passes `-s` or
  `--sandbox`: Codex refuses `sandbox_mode` and `default_permissions`
  together. A teammate whose own args choose a sandbox gets the plain flags
  and no profile, and its own args, later in the argv, win.
- Outside the profile the state root is passed by the launch sandbox. A
  `workspace-write` launch gets it as `--add-dir`. Codex 0.160.0 exits 1
  when `--add-dir` meets a read-only sandbox, so a `read-only` launch gets
  it as a `sandbox_workspace_write.writable_roots` pair, which codex reads
  only after a switch to workspace-write. Full access needs no extra root.
- A check command of a codex write pane runs through `codex sandbox` with
  the profile, its folder as the project root and the same extra roots as the
  pane. `codex sandbox` keeps the command in its own
  process group, so killing the group of `codex` kills the command too.
- `/status` does not list a profile's roots, so horch can confirm a mode
  switch only by the profile name. Codex wraps the `Permissions:` value at
  narrow pane widths, even mid-word, so the comparison ignores whitespace.
- Whether a codex launch can have the network is judged from the teammate
  file and the harness defaults only. The operator's `config.toml` can turn
  the network on and is not read, so the answer fails closed: only a
  read-only sandbox, or a workspace-write sandbox whose args or forced
  defaults turn network access off, counts as having none.
