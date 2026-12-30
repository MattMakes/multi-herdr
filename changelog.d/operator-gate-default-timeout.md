- A gate in `MAP.md` can have a default answer and a time, for example
  `operator (default yes after 30s): Create a video?`. When nobody answers in
  that time, horch applies the default. `horch ledger gate ask T-n` prints the
  question and restarts the time 1 time. `horch ledger gate answer T-n yes|no`
  records the answer, also after the default applied.
