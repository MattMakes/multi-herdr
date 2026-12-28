- The check of a worker has no more rights than the pane of the worker. It runs
  only in the recorded worktree, and in a sandboxed Claude pane it cannot write
  the names that Claude Code protects, such as `.claude` and `.mcp.json`.
- A Codex write pane only reads each git config of its repository, with a
  separate git folder and in submodules too.
- A sandboxed Claude pane does not start when git cannot name the git folder of
  its repository. The message gives the error of git.
- A `horch` command of a sandboxed Claude pane ends after 60 minutes, and
  `horch ledger finish` later. The message says what to do next.
- The `rust-format` hook reads the toolchain and the edition from the commit,
  and not from files on the disk.
