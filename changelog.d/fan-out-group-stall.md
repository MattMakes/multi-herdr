- `horch ledger add-map` keeps a ticket with `Fan-out` out of every shared
  worktree. Before, a finished task could wait for ever in a group with such a
  ticket, and no ticket of the fan-out could start. In a run queued before this
  version, `add-map --into` prints the `horch ledger group land` command that
  lands the waiting group.
