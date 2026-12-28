- `horch ledger step-back` takes the task ledger from schema 16 to 15, so that
  horch 0.7.16 can use it again. Every record stays. The command refuses while a
  process of the new horch runs, and it names each task with a default gate or a
  review loop. `docs/ledger-schema-change.md` has the order of the commands.
- An update that changes the ledger schema waits while a worker or a watchdog of
  any fleet runs. It installs nothing, names the processes, and `horch fleet`
  starts with the installed horch.
- The advice to restore a ledger backup is 1 command that also removes the `-wal`
  and `-shm` files, and a forgotten horch process cannot damage the restored
  ledger. A horch that refuses a newer ledger no longer blocks the other
  processes.
