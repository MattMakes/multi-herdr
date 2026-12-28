# A record about a pane is checked before horch uses it

The state root is the shared work area of the fleet (ADR 0027), and it holds
the brief of each worker and the file that says which pane a role has. The task
ledger holds the session record of the same worker. So the ledger decides, and
a file in the state root is used only when the ledger confirms it.

`horch spawn` already puts the digest of the brief on the command line of the
pane (ADR 0268). It now also writes this digest to the field `brief` of the
session record. A command that reads the brief again compares it with that
field (`Mailbox::recorded_brief`).

A file outside the state root was not enough. A sandboxed worker could then not
remove its registration, and each older pane would lose its pane file.

The state root also holds folders that horch or a harness loads code and
settings from. A check at launch does not cover a change after it, so these
folders are closed to the pane and not only checked. A sandboxed Claude pane
with `horch_access: full` gets the same list as a Codex pane
(`READ_ONLY_STATE_DIRS`).

## Consequences

- `horch spawn` finds the worker of its pane in the session records first, and
  takes the limits of the worker only from the brief of its spawn. A brief that
  does not match is refused, and the message says to ask the orchestrator. A
  worker that ended keeps its limits while its pane is open.
- `horch done` takes its report target, session discovery takes the folder, and
  the archive takes the text only from the brief of the spawn. `horch done`
  reports to the orchestrator when the brief does not match.
- The pane of a role is the pane in its live session record. The `<role>.id`
  file says that the role is registered, and it gives the pane only for a role
  without a record, as after `horch register <name>`. The registration of the
  orchestrator also writes its pane to its live session record.
- A pane that herdr restored gets its identity from the session record.
- horch makes the closed folders before a pane starts, because the pane cannot
  make them. It refuses a folder of the state root that is a link.
- The field is optional. An older horch reads a record with it, and this horch
  reads a record without it. A worker that an older horch started has no
  digest: its `horch spawn` is refused, and its `horch done` reports to the
  orchestrator.
- A roster file outside `~/.config/horch/teammates` follows the rule of ADR 0267
  for each field that can start a program or load code: `args`, `env`,
  `settings`, `plugin_dirs`, `inherit_plugins` and `operator_skills`, the same
  fields and `config` and `agent_settings` of a harness default, and the
  `rules` of a base. The value is empty, or it is the value that horch ships for
  that harness or that base. The empty value of `inherit_plugins` is `false`.
  A file for opencode, pi or prime therefore says `inherit_plugins: false`,
  because the default is `true`.
- The warning names the file, the field and the way out. It does not show a
  value of `env` or `settings`, because that can be a secret.
