- The files of the `agy` teammates no longer say that commands stay in the
  sandbox. An `agy` worker in `auto` mode can write outside its worktree,
  because `--dangerously-skip-permissions` opens most of the home folder. The
  launch arguments did not change. `docs/live-checks/harnesses.md` has the
  measurements.
