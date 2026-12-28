# A worker starts only with the brief of its spawn

The brief names the programs, the teammate and the folders of a worker, and it
lies in the state root, which is the shared work area of the fleet (ADR 0027).
So `horch spawn` puts the SHA-256 of the brief on the command line of the pane:
`horch worker <role> --brief sha256:<hex>`. The worker reads the file 1 time,
compares the digest, and parses the same bytes. Another brief starts nothing.

The digest covers every field. A brief without program paths would not be
enough, because the resolved teammate and its roster folder also choose
programs, arguments and hooks. A brief in the data root (ADR 0267) would need a
writer outside the sandbox for each `horch spawn` that runs in a sandboxed pane.

## Consequences

- A worker command without a digest starts no agent. Only a horch that was
  replaced between the spawn and the start of its pane gives such a command.
  The message says how to start the worker again. A worker that already runs is
  not affected, because it reads its brief for the launch only at its start.
- `Mailbox::write_brief` returns the digest, and `Mailbox::read_spawned_brief`
  is the only reader for a launch. The other readers use
  `Mailbox::recorded_brief`, which compares the brief with the digest in the
  session record (ADR 0273).
- A script or a test that starts `horch worker` itself gives the digest of the
  brief file. The end-to-end tests run the command that `horch spawn` typed
  (`Harness::spawned_worker`).
