- The hook `turn-gate` ends at its time limit when another process locks the
  task ledger. Before, it could wait 32 s, which is longer than the 15 s limit
  of the pane. The hook lets the turn end and records an `error`. It also no
  longer upgrades a ledger of an older schema: it names the command that does.
