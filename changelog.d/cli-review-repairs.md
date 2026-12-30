- `horch hook run` exits 0 also when it does not know an argument or cannot
  start, so it never blocks a tool of a pane. The finish of the task still says
  that a hook did not run.
- The line for the exclusive browser lock hides the value of an option that
  names a secret, such as `--token abc` or `--api-key=abc`.
- The telemetry reads a project folder again when it could not read it before.
  Its sessions no longer stay at `no transcript found`.
- `horch ledger add-map <MAP.md> --into T-n` accepts an absolute `Spec:` path.
- `horch ledger add-map <MAP.md> --into T-n` refuses a map of the run branch that
  links a ticket outside that branch. The dry run gives the same refusal.
- `horch ledger add-map --into` and `horch ledger refresh` refuse a file of the
  run branch that is a symbolic link to a file outside the branch.
- A worker whose landing waits for the fix of a debugger gets a note when the
  orchestrator cancels that fix.
