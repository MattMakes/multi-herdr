- `horch ledger run claim` and `horch ledger run close` no longer block other
  `horch` commands while Herdr answers or while git removes the gate folder.
  When the gate folder stays, a second `horch ledger run close` removes it.
