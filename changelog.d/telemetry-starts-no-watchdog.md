- `horch telemetry` and the other commands that only read no longer start a
  watchdog. Before, the telemetry server started 1 for each active run when it
  ended, and on a copy of the ledger those watchdogs tried to spawn workers.
- A moved ledger also counts as a copy when the folder of `HORCH_STATE_DIR` has
  no pane of the workspace of the run. horch then starts no watchdog, spawns no
  worker and prints the reason.
