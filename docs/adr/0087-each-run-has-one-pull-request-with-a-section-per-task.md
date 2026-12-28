# Each run has 1 pull request with a section per landed task

The pr step (`taskledger::finish::pr`, #37) keeps the run's 1 pull request,
from the run branch into the main branch, with a section for every landed
task. Each task owns the text between `<!-- horch:task T-<n> -->` and
`<!-- /horch:task T-<n> -->`. Text outside every marker is never changed.
The creation of the PR and the body updates run under a PR lock of the
repository (`locks::pr_lock`), so 2 workers never create 2 PRs or overwrite
each other's section. It is not the land lock, because a landing can hold
that lock for its full check. The compare of the heads needs no lock: the
run branch only moves forward, so a head that holds the landed commit keeps
it.

The text tells the final state, the reasons and the gotchas, because GitHub
already shows the commits and the files, and a task id or a worker name
means nothing to a reader of the PR. The worker that did the task writes the
text (`horch ledger pr-note <file>`, `taskledger::finish::prnote`); horch
generates none of it.

## Consequences

- The pr step fails until a task with its own commits has a note. It runs
  after land, so the work is on the run branch before the note is needed.
- The title is the run's `--title`, else the title of the task that creates
  the PR. horch writes it once, so a person can change it.
- The run-level parts come from the first note. Only `ship-run` writes them
  again, from the full diff, because horch cannot merge notes by subject.
- A repair task (`pr-note --no-section`) leaves the body as it is. The step
  refuses it while the run has no PR, because nothing would describe the
  change, and for a task with a code-sweep waiver, because a reviewer must
  see the waiver.
- A new section goes after the last end marker and not at the end of the
  body, so it stays inside the `<details>` block that `ship-run` makes.
- The note refuses an HTML comment, because a marker in a note would let it
  replace the section of another task.
- When the text of the run pull request is longer than 250,000 bytes, horch
  shortens the oldest task sections first.
- The note is a file in the task's evidence folder and not a ledger column,
  so a replacement worker reads the same note.

- GitHub updates a PR's `headRefOid` some seconds after a push.
  `pr::HeadWait::GITHUB` reads the PR head up to 6 times, 5 s apart. When the
  remote run branch holds the landed commit but the head still lags, the step
  passes with a note instead of failing.
- `gh pr create` refuses a head with no commit ahead of the base. When the
  landed commit is already an ancestor of the base branch, `pr::step` returns
  not-applicable instead of calling `gh`.
