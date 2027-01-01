- A fleet that runs keeps working when a newer horch is installed. Before,
  its workers printed `checkin failed ... this horch knows only up to`
  without end, because the new horch had changed the task ledger. An older
  horch now keeps using a ledger that a newer one changed, unless the change
  is one that it cannot work with.
- `horch install` keeps each build in its own folder under
  `~/.local/share/horch/versions/`, and a fleet runs every horch command from
  the build that started it, so 2 fleets can run 2 versions side by side.
- A release that changes the task ledger in a way that older workers cannot
  use is kept but not put in use while a worker, a finish run or a watchdog of
  any fleet runs. The install names the processes and exits with 3, and the next fleet start with no fleet running
  puts the release in use. `HORCH_ALLOW_LEDGER_MIGRATE=1` installs it at
  once.
