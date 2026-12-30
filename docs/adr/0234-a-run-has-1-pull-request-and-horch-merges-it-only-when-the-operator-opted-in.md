# A run has 1 pull request, and horch merges it only when the operator opted in

The pr step of the finish pipeline keeps the run's 1 pull request, from the
run branch into the main branch, with a section for every landed task. Each
task owns the text between its 2 `horch:task` marker comments. Text outside
every marker is never changed. The creation of the pull request and the body
updates run under a pull request lock of the repository, so 2 workers never
create 2 pull requests or overwrite each other's section. It is not the land
lock, because a land can hold that lock for its full check. The text tells the
final state, the reasons and the gotchas, because GitHub already shows the
commits and the files, and a task id or a worker name means nothing to a
reader of the pull request. The worker that did the task writes the text
(`horch ledger pr-note <file>`). horch generates none of it.

Automatic merge of that pull request is off by default. Only the operator
turns it on, with `horch fleet --auto-merge` or `HORCH_AUTO_MERGE=1`. No flag
that an orchestrator or a worker passes turns it on. A local-only run
([ADR 0222](0222-a-run-with-no-remote-never-pushes.md)) has no pull request
and never merges. A merge to `main` is the 1 step that cannot be taken back,
and it can publish a release. The operator owns that step unless the operator
hands it over before the run starts.

`horch ledger run merge` is the only code that merges. A handover must rest
on facts that horch reads, not on an agent saying that it is ready. So the
command checks its conditions itself, and it never trusts a statement of its
caller: the run gate is green for the tip of the pull request, CI is green
with at least 1 check, the pull request is mergeable, no question or blocked
report is open, no task is held and the run is settled, and no Critical or
Important finding of the latest code-sweep round is unanswered. Each attempt
is a row in `run_merges` with the verdict of every condition, and an event. A
false condition makes the command exit non-zero and print each failing
condition. `--dry-run` checks and merges nothing.

## Consequences

- The pr step fails until a task with its own commits has a note. It runs
  after land, so the work is on the run branch before the note is needed.
- horch writes the title of the pull request once, so a person can change it.
- The run-level parts of the body come from the first note. Only `ship-run`
  writes them again, from the full diff, because horch cannot merge notes by
  subject.
- A repair task (`pr-note --no-section`) leaves the body as it is. The step
  refuses it while the run has no pull request, because nothing would describe
  the change, and for a task with a code-sweep waiver, because a reviewer must
  see the waiver.
- A new section goes after the last end marker and not at the end of the
  body, so it stays inside the `<details>` block that `ship-run` makes.
- The note refuses an HTML comment, because a marker in a note would let it
  replace the section of another task.
- When the body is longer than GitHub takes, horch shortens the oldest task
  sections first.
- The note is a file in the task's evidence folder and not a ledger column,
  so a replacement worker reads the same note.
- GitHub updates the head of a pull request some seconds after a push. The
  step reads the head a few times. When the remote run branch holds the landed
  commit but the head still lags, the step passes with a note instead of
  failing.
- `gh pr create` refuses a head with no commit ahead of the base. When the
  landed commit is already an ancestor of the base branch, the step is not
  applicable.
- With the default, the orchestrator briefing says that the operator merges
  the pull request. With `--auto-merge` it says that the orchestrator runs
  `horch ledger run merge` after the run gate, then `horch ledger run close`.
- A refused merge leaves the pull request open for the operator.
- A new merge condition is a new field in `conditions_json` and a new check in
  `run_merge.rs`, never a change in the briefing alone.
