- `horch ledger add-map <MAP.md> --into T-n` reads the map and its tickets from
  the run branch, so it works when the main checkout is on another branch. It
  prints the source and the commit, and `horch ledger refresh` reads these
  tickets from the run branch too.
- `horch ledger add-map --dry-run <MAP.md> --into T-n` checks a map against its
  fan-out ticket and gives the same refusals as the real command.
