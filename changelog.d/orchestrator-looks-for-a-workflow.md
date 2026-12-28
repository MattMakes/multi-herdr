- The briefing of the orchestrator now says: for a request that needs more
  than 1 ticket, run `horch workflow list` before you write tickets, and name
  in 1 line the workflow that you take, or why none fits.
- `horch workflow plan --out` prints the `horch ledger run new` line for the
  map. When a phase asks for a code review and you chose no profile, the line
  has `--verify full`. Such a run starts reviewers and uses more of your
  usage limits than a `light` run. A profile that you chose with
  `horch fleet --verify` or `HORCH_VERIFY` stays, and the output names the
  phases that get no code review. An orchestrator that an older horch started
  has `HORCH_VERIFY=light` in its pane although you did not choose it. This
  ends when you start a new pane with `horch fleet`. A respawn keeps the
  profile of its run.
- When a worktree with work in it waits for a decision and no
  `worktree-steward` runs, the orchestrator is told to give you its path and
  the command `horch worktree triage`.
