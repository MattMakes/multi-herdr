- `horch browser run-exclusive` now lets the command that came first run
  first. Before, a command could wait for many minutes while later ones ran.
  A command that waits prints its place in line and the process that holds
  the lock, 1 line each minute on stderr.
- When a `horch browser run-exclusive` process is killed and its command still
  runs, the next command now waits for the end of that command.
- The shared Chrome of a fleet now stops 10 minutes after its last client. A
  client that was killed left pages open, and the Chrome then ran for days.
- A shared Chrome whose supervisor was killed gets a new one when any fleet
  starts a shared Chrome. `horch browser status` names such an old Chrome.
