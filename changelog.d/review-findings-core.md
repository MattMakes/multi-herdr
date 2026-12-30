- The check of a workflow phase finds a report in `ai_docs/` of the main
  checkout also in a submodule and in a repository with a separate git
  directory.
- `{slug}` in the title of a workflow phase is replaced, and
  `horch workflow check` reports a title that uses it without the question.
- `horch ledger done --output` keeps the sent file when the pane closes while
  the command still runs.
- A failed compaction of the orchestrator sends it 1 message and not 2.
- 2 processes that see the same damaged quota file no longer move the new
  good file aside.
