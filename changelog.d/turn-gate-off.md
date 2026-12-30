- The hook `turn-gate` is off by default. It stopped a worker at the end of a
  turn while its task was open, also when the stop did no harm. To turn it on for
  1 teammate, add `turn_end: [{use: turn-gate}]` to the key `hooks` in the
  teammate file.
