- A worker whose progress text has `waiting: <what>` at the start of any
  sentence or line is no longer stopped as idle. Before, `waiting:` had to be
  the first word. When a text only says that the worker waits,
  `horch ledger progress` prints the right form.
