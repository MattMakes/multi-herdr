- `horch ledger add-map`, also with `--dry-run`, refuses a workflow plan with
  the answer `private=yes` in a run that pushes, when git does not ignore a file
  that the plan writes. Make the run with `horch ledger run new <slug> --no-push`,
  or plan again with `--answer private=no`. Until now only the first worker
  checked this, and a wrong line in its plan let the files reach the remote.
- `horch workflow plan` prints `--no-push` in its `horch ledger run new` command
  when the answer to `private` is yes.
