- `horch spawn` no longer removes the address of a worker that runs. On a
  loaded computer the ledger can miss the start of a worker. The next spawn
  then closed its session record, and `horch tell` to it failed with "role is
  not registered".
