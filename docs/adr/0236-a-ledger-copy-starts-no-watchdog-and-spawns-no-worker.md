# A ledger copy starts no watchdog and spawns no worker

A task ledger is foreign when `HORCH_LEDGER_DB` moves it and the state folder
is still the default one (`Paths::foreign_ledger`). A copy of the real ledger
read with only `HORCH_LEDGER_DB` set is such a ledger. Its active runs name
real workspaces, panes and PIDs, and the state folder holds their real mail and
role numbers. No horch command starts a watchdog for a foreign ledger, and
automatic spawning refuses each task with the reason `foreign_ledger`.

The guard compares the 2 paths and not whether the variables are set. A worker
pane has `HORCH_LEDGER_DB` set to the default ledger, and a courier has
`HORCH_STATE_DIR` set to the default folder. A record of the ledger path in the
ledger itself was not chosen: a copy carries that record too, so a ledger that
the operator moves on purpose would look like a copy.

A ledger command that only reads starts no watchdog, also for the real ledger
(`LedgerCommand::starts_a_quiet_watchdog`).

## Consequences

- An operator who moves the ledger permanently also sets `HORCH_STATE_DIR`.
  Until then each command that would start the watchdog prints a warning with
  the reason.
- A dead watchdog of the real ledger is started again by the next command that
  is not a ledger read, or by a courier that ends.
- `horch ledger watch` typed by hand on a foreign ledger still runs its checks.
  Only its automatic spawning is refused.
- A moved state folder with the default ledger is not foreign. It keeps the
  warning of `ledger_isolation_warning`
  ([ADR 0066](0066-the-task-ledger-path-is-independent-of-the-state-root.md)).
