- Automatic spawning no longer starts a burst of workers that overloads the
  machine. Each worker that is younger than 120 s, of any run, counts as load
  4 on top of the 1-minute load average, because that average rises late.
- `auto_spawn_max_workers` in `policy.json` now has a default: half the number
  of CPUs, and at least 2 workers for each run. A value that you set still
  wins. Set a higher value to start more workers.
