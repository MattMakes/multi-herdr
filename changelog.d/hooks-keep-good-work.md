- `keep-landed-work` no longer blocks a branch that starts from a task that did
  not land, from a newer `main`, or from a run branch that was rebased. It now
  also finds landed lines that are lost in a file that the task edited too. For
  such a file it prints a `git diff` line and no command that changes the file.
- `horch hook off <id> --task T-<n>` turns the hook off only for that task, in
  its run and its project. `--run <run>` names the run. An entry `T-<n>` that an
  older horch wrote to `~/.config/horch/hooks.yaml` names no run, so it turns no
  hook off. horch says so, and the next `horch hook off` or `on` removes it.
- `horch hook off` and `on` keep the comments of `hooks.yaml`, at the top of the
  file, and 2 changes at the same time are both kept.
- `rust-format` uses the `rustfmt` of the toolchain that the project pins, and
  asks `rustup` for it. It no longer judges a task with no worktree.
- `check-ran-tests` finds an empty test run between `cargo test -q` commands, or
  says that it cannot tell.
- `timeout_s` now limits each built-in hook, also its git commands.
