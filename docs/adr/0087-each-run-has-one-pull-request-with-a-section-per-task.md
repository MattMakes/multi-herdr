# Each run has 1 pull request with a section per landed task

The pr step (`taskledger::finish::pr`, #37) keeps the run's 1 pull request,
from the run branch into the main branch, with a section for every landed
task. Each task owns the text between `<!-- horch:task T-<n> -->` and
`<!-- /horch:task T-<n> -->`. Text outside every marker is never changed.
Body updates run under the repository's landing lock, so 2 workers never
overwrite each other's section.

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
- The note is a file in the task's evidence folder and not a ledger column,
  so a replacement worker reads the same note.

- GitHub updates a PR's `headRefOid` some seconds after a push.
  `pr::HeadWait::GITHUB` reads the PR head up to 6 times, 5 s apart. When the
  remote run branch holds the landed commit but the head still lags, the step
  passes with a note instead of failing.
- `gh pr create` refuses a head with no commit ahead of the base. When the
  landed commit is already an ancestor of the base branch, `pr::step` returns
  not-applicable instead of calling `gh`.
