# Workflows live as YAML and guides in workflows/

A workflow is a folder `workflows/wf-<name>/`. `workflow.yaml` holds the
questions, the phases and the final steps, and it is the only contract that
horch reads. `guide.md` explains the workflow to people and repeats no table.
The build compiles the folder into the binary.

A workflow was a Markdown table in `references/workflow.md` of a skill. The
table had no place for an answer, a condition, a second output, a review loop
or a time limit. A person decided by hand which phases to add, and the planner
could not check that an output has a reader. The format is YAML, because a phase
has nested values and an unknown key must be an error. The structs in
`crates/horch-core/src/workflows/schema.rs` are the only schema.

## Consequences

- `horch workflow check` runs its rules for each combination of the answers. A
  workflow with too many combinations is an error, not a sample.
- A phase that its `when` switches off takes its gate with it: the gate asks
  about an output that nobody writes. `--skip` moves the gate to the next
  phases, because the operator skips work and not the approval. A moved gate
  loses its default answer, so that no approval passes by a time limit.
- A review whose fix phases are all skipped has no loop. `plan` then adds a
  question for the operator after the review.
- The readers of a phase that is off get the inputs of that phase, so they get
  the newest output that exists.
- `MAP.md` records the answers, the included and the skipped phases, so that
  `plan --next` does not ask again. It finds a task by the ticket field `Phase`
  and not by the title, so it shows the newest round of a review loop.
- A workflow names tools from a closed list, and the probe of each tool is in
  code. A workflow runs no command of its own at check time.
- `not_fired: true` hides a workflow that never ran for real from
  `horch workflow list`.
- `plan` puts the answer to the question `slug` in the paths of a workflow, so
  that 2 runs do not write the same files. An edit of the planned files cannot
  do this, because it breaks the digest in their last line.
- The check of an output in `ai_docs/` passes when the file is in the worktree
  or in the main checkout. Where git ignores the folder, only the main checkout
  is visible to the next worker.
- An installed skill that still ships `references/workflow.md` is no workflow.
  Its author writes `<folder>/<id>/workflow.yaml` and passes `--dir <folder>`.
