# The ledger can go 1 schema back

All fleets of a computer share 1 ledger, and an older horch refuses a newer
schema. The backup of an upgrade brings the old schema back, but it loses every
later record. So `horch ledger step-back` sets the schema version from 16 to 15
and keeps the tables of version 16. The migration to version 16 creates its
tables with `IF NOT EXISTS`, so a second upgrade finds the rows again.

A step back holds only when no process of the new horch upgrades the ledger
again. The table `schema_moves` serves 2 checks:

- An upgrade records the PID and the start time of each worker, finish run and
  watchdog that lives at that moment. These belong to the old horch. The step
  back refuses while any other recorded process lives. A version or a start
  time alone does not tell them apart: 2 builds can have 1 version, and a clock
  can be set back.
- A step back records its time. A process that started before that time does not
  upgrade the ledger. This covers a process that records no PID, such as a mail
  courier.

The new `horch install` refuses to change the schema while a recorded process
lives, because an older updater runs exactly that command and then continues
with the old horch. The check cannot be in the updater, which is already
installed.

## Consequences

- The next schema version can go back only when the migration from version 15
  can run again on its own tables. `step_back::TO_VERSION` names the target, and
  a second upgrade is tested.
- The step back prints each task with a default gate or a review loop, because
  the old horch ignores both. It finds a loop also in the ticket text: the row in
  `task_loops` exists only after the first verdict that asks for changes.
- `HORCH_ALLOW_LEDGER_MIGRATE=1` skips the check of the install and the check of
  the start time.
- A refusal of a newer schema takes no write lock, because it checks a backup
  that can have hundreds of megabytes.
- The order of the commands is in
  [ledger-schema-change.md](../ledger-schema-change.md).
