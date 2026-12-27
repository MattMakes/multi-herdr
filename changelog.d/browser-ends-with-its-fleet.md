- `horch browser run-exclusive` now lets the command that came first run
  first. Before, a command could wait for many minutes while later ones ran.
  A command that waits prints its place in line and the process that holds
  the lock, 1 line each minute on stderr.
- When a `horch browser run-exclusive` process is killed and its command still
  runs, the next command now waits for the end of that command.
