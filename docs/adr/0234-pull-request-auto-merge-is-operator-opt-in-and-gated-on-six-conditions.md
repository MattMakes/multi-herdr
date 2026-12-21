# Pull-request auto-merge is operator opt-in and gated on 6 conditions

Automatic merge of the run pull request is off by default. Only the operator
turns it on, with `horch fleet --auto-merge` or `HORCH_AUTO_MERGE=1`; the
help text warns that a merge to `main` with a `CHANGELOG.md` line publishes a
release. `--merge-method squash|merge|rebase` picks the method. When a run is
created, `runs.auto_merge` is 1 only if the fleet launched with the switch and
the run has a remote. A local-only run ([ADR 0222](0222-a-run-with-no-remote-never-pushes.md))
has no pull request and always has `auto_merge` 0. No flag that an
orchestrator or a worker passes turns it on.

`horch ledger run merge` is the only code that merges. It checks 6
conditions itself, and it never trusts a statement of its caller:

1. `run_gate_green`: the pull request tip equals the run branch tip, and
   `run_gates` has a passing row for that tip.
2. `ci_green`: at least 1 check exists, and none fails, is pending or is
   cancelled.
3. `pr_mergeable`: the pull request is open, not a draft, mergeable, and not
   dirty, blocked or behind.
4. `no_open_question`: no question or blocked report of the run waits for an
   answer.
5. `no_held_task`: no task has a `held_reason`, and the run is settled.
6. `no_unanswered_important_finding`: no Critical or Important finding of the
   latest code-sweep round is left unfixed, unaccepted and unwaived.

Each attempt is a row in `run_merges` with the verdict of every condition,
and an event. A false condition makes the command exit non-zero and print each
failing condition. `gh pr merge` runs only when all 6 are true. `--dry-run`
checks and merges nothing.

A merge to `main` is the 1 step that cannot be taken back, and it can publish
a release. The operator owns that step unless the operator hands it over
before the run starts, and a handover must rest on facts that horch reads, not
on an agent saying that it is ready.

## Consequences

- With the default, the orchestrator briefing says that the operator merges
  the pull request. With `--auto-merge` it says that the orchestrator runs
  `horch ledger run merge` after the run gate, then `horch ledger run close`.
- A refused merge leaves the pull request open for the operator.
- A new condition is a new field in `conditions_json` and a new check in
  `run_merge.rs`, never a change in the briefing alone.
