# A record about a pane is checked before horch uses it

The state root is the shared work area of the fleet, and it holds the brief of
each worker and the file that says which pane a role has. The brief names the
programs, the teammate and the folders of a worker. So a file in the state root
is used only when something that a pane cannot write confirms it.

`horch spawn` puts the SHA-256 of the brief on the command line of the pane
(`horch worker <role> --brief sha256:<hex>`) and in the session record. The
worker reads the brief 1 time and starts only with the bytes that match. Each
later reader compares the brief with the session record. The digest covers every
field, because the teammate and its roster folder also choose programs,
arguments and hooks.

The state root also holds folders that horch or a harness loads code and
settings from. A check at the launch does not cover a change after it, so these
folders are closed to a sandboxed pane.

Rejected: a brief in the data root, which would need a writer outside the
sandbox for each `horch spawn` of a sandboxed pane. A pane file outside the
state root, because a sandboxed worker could then not remove its registration.

## Consequences

- A worker command without a digest starts no agent. Only a horch that was
  replaced between the spawn and the start of its pane gives such a command. A
  script or a test that starts `horch worker` itself gives the digest.
- `horch spawn` takes the limits of a worker only from the brief of its spawn,
  and refuses a brief that does not match. `horch done` then reports to the
  orchestrator. A worker that ended keeps its limits while its pane is open.
- The pane of a role is the pane in its live session record. The `<role>.id`
  file gives the pane only for a role without a record.
- The digest is optional in the session record, so an older and this horch read
  the records of each other. A worker that an older horch started has no digest,
  so its `horch spawn` is refused.
- A roster file outside `~/.config/horch/teammates` follows the rule of
  [ADR 0290](0290-programs-that-horch-installs-live-in-the-data-root.md) for
  each field that can start a program or load code: the value is empty, or the
  one that horch ships. A file for opencode, pi or prime therefore says
  `inherit_plugins: false`, because the default is `true`.
- The warning about such a file shows no value of `env` or `settings`, because
  that can be a secret.
