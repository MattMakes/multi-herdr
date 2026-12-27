- The hooks of a teammate now run at the 5 ledger events: `post_claim`,
  `pre_finish`, `post_check`, `post_finish` and `pre_done`. A `pre_finish` hook
  that blocks stops `horch ledger finish` before the first step, and the output
  names the command that turns the hook off. After 3 blocks of 1 hook on 1 task,
  horch tells the orchestrator.
- 3 built-in hooks work now. `keep-landed-work` stops a branch that reverts the
  landed work of another task. `rust-format` stops changed Rust files that are
  not formatted. `check-ran-tests` warns when a test command of the check ran 0
  tests.
