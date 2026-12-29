- On Linux, horch reads the start time of a process from the boot clock and
  no longer from the whole-second boot time. Before, a start time could be
  up to 1 second too early, so horch could take a Prime daemon that it had
  started for an older one and leave it running.
