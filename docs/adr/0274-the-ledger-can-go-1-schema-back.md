# The ledger can go back to the previous released schema

All fleets of a computer share 1 ledger, and an older horch refuses a newer
schema. The backup of an upgrade brings the old schema back, but it loses every
later record. So `horch ledger step-back` sets the schema version to the
previous released schema and keeps the newer tables. The migration can run
again on its own tables, so a second upgrade finds the rows again.

A step back holds only when no process of the new horch upgrades the ledger
again. So it refuses while a recorded process lives that is not from before the
upgrade, and a process that started before the step back does not upgrade the
ledger. The upgrade records the PID and the start time of the old processes. A
version or a start time alone does not tell them apart: 2 builds can have 1
version, and a clock can be set back.

## Consequences

- `horch install` refuses to raise the floor of the ledger
  ([ADR 0297](0297-an-older-horch-keeps-its-ledger-and-a-fleet-runs-from-the-folder-of-its-build.md))
  while a recorded process lives, because an older updater runs exactly that command and then continues with the
  old horch. The check cannot be in the updater, which is already installed.
  `HORCH_ALLOW_LEDGER_MIGRATE=1` skips it.
- A step back removes the floor from the file. The horch that uses the file next
  can be one that refuses every newer schema, so the next upgrade must ask for
  the live processes again.
- The next schema version can go back only when the migration from version 15
  can run again on its own tables.
- The step back prints each task with a default gate or a review loop, because
  the old horch ignores both.
- A refusal of a newer schema takes no write lock, because it checks a backup
  that can have hundreds of megabytes.
- The order of the commands is in
  [ledger-schema-change.md](../ledger-schema-change.md).
