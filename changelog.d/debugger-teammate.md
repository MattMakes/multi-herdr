- A worker can hand an error outside its task to the new teammate `debugger`
  with `horch ledger debug "<error>" --evidence <file>` and continue its own
  work. horch queues the fix in the same run and tells the worker when it
  lands. With `--blocks-me` the worker's task lands only after the fix ends.
