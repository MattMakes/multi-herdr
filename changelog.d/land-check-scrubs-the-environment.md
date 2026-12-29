- The check of `horch worktree land --check` runs without the forbidden
  environment keys and without an inherited `GIT_DIR`, like the check of
  `horch ledger finish`. Before, it inherited them from the shell that
  started horch.
