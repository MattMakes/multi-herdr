# Codex write panes run in the fleet_write permissions profile

A codex write pane launches in `fleet_write`, a permissions profile that
`crates/horch-core/src/harness/codex.rs` defines with `-c` pairs. It
extends codex's `:workspace`. The pane's folder is writable throughout,
`.git`, `.codex`, `.agents` and `.aws` too, which `:workspace` keeps
read-only, so a codex worker can commit and make worktrees. Everything else
stays read-only, `/tmp` and the system temp dir as well. The network is on.
The sandbox itself keeps processes apart: a sandboxed command can signal
only processes in its own sandbox.

The state root is the pane's extra writable root, with the ledger's folder
when that lies outside it. `horch note` and `horch done` lock and replace
the ledger directly there, and `horch tell` spools long messages there. An
execpolicy `allow` lifts the sandbox only for a command that matches its
prefix, so `horch note x 2>&1; echo $?` ran sandboxed and failed on the
lock (live check B2). Opening the root makes the fleet commands work in any
shell form.

## Consequences

- Each pane gets a private temp dir under the state root, because `/tmp`
  and the system temp dir are read-only in the profile.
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
  the profile, its folder as the project root and the state root as the
  extra writable root. `codex sandbox` keeps the command in its own
  process group, so killing the group of `codex` kills the command too.
- `/status` does not list a profile's roots, so horch can confirm a mode
  switch only by the profile name. Codex wraps the `Permissions:` value at
  narrow pane widths, even mid-word, so the comparison ignores whitespace.
- Whether a codex launch can have the network is judged from the teammate
  file and the harness defaults only. The operator's `config.toml` can turn
  the network on and is not read, so the answer fails closed: only a
  read-only sandbox, or a workspace-write sandbox whose args or forced
  defaults turn network access off, counts as having none.
