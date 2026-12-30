- `horch workflow plan --out` stops when an output of a planned phase exists
  already, because a phase could pass its Check with the report of an earlier
  run. The message names each file and prints the commands that move it away.
  `--skip` leaves out a complete phase, and `--keep-report <path>` keeps an old
  file on purpose.
