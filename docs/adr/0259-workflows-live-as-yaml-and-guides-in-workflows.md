# Workflows live as YAML and guides in workflows/

A workflow was a Markdown table in `references/workflow.md` of a skill
([ADR 0227](0227-workflows-are-marked-by-references-workflow-md.md)). The table
had no place for an answer, a condition, a second output, a review loop or a
time limit. A person decided by hand which phases to add, and the planner could
not check that an output has a reader.

Now a workflow is the folder `workflows/wf-<name>/` with 2 files.
`workflow.yaml` holds the questions, the phases and the final steps, and only
horch reads it as a contract. `guide.md` explains the workflow to people and
repeats no table. `workflows/_final.yaml` holds the final steps that workflows
share. `crates/horch-core/build.rs` compiles the folder into the binary.

YAML and not Markdown, because a phase has nested values and an unknown key
must be an error. The structs in `crates/horch-core/src/workflows/schema.rs`
are the only schema, with `deny_unknown_fields`. `serde_yaml` reads YAML 1.2,
so `yes` and `no` stay text.

## Consequences

- `horch workflow check` runs the rules V1 to V20 for each combination of the
  answers to `choice` and `yes_no` questions. A workflow with more than 1024
  combinations is an error, not a sample.
- A phase that its `when` switches off takes its gate with it, and `plan`
  prints the dropped question: the gate asks about an output that nobody
  writes. `--skip` moves the gate to the next phases, because the operator
  skips work and not the approval. When no ticket follows, `MAP.md` asks the
  question before the closing steps.
- A review whose fix phases are all skipped has no `Loop`, so horch queues no
  fix. `plan` then adds a question for the operator after the review, in the
  same places as a gate that `--skip` moves.
- A gate that `--skip` moves loses its default answer, so that no approval of
  skipped work passes by a time limit.
- An input of a phase that is off is replaced by the inputs of that phase. The
  readers after it then get the newest output that exists.
- `MAP.md` has a line `Answers: <key>=<value>, ...`. `plan --next` reads it, so
  the operator does not repeat the answers. The lines `Included:` and
  `Skipped:` do the same for `--include` and `--skip`.
- `plan --next` finds the tasks of a phase by the ticket field `Phase` and not
  by the title, so it shows the newest round of a review loop.
- The probe of each tool is in code (`workflows/toolchain.rs`), not in the
  YAML. A workflow names tools from a closed list and runs no command of its
  own at check time.
- A phase that uses the skill `ui-prop-tester` needs the program
  `ui-prop-tester`, and the YAML does not name it. The probe looks in the same
  places as the launcher script of the skill. `plan` asks for the program only
  when such a phase is active, and `check --tools` for each such phase.
- The optional key `reads_reviews` of a step in `_final.yaml` gives its ticket
  the reports of the active phases that have the check `verdict`. A phase of a
  workflow cannot have the key.
- `not_fired: true` hides a workflow that never ran for real from
  `horch workflow list`. `show`, `check` and `plan` read it.
- `{slug}` in a path, a check or a text of a workflow is the answer to its
  required question `slug`. `plan` puts it there, so 2 runs of `wf-research`
  do not write the same files. An edit of the planned files after `--out`
  cannot do this: it breaks the digest in their last line and hides the
  reports of an earlier run from `plan`. The value is lowercase words and
  digits with hyphens, because it goes into paths and shell commands.
- The `Check` of an output in `ai_docs/` passes when the file is in the
  worktree or in the main checkout. Where git ignores the folder, only the
  main checkout is visible to the next worker.
- `--dir <path>` reads another folder in the place of `workflows/`, so an
  author can check a workflow before it is compiled in.
- horch no longer reads `references/workflow.md` of a skill. An installed
  skill that ships this file does not list or plan as a workflow. Its author
  writes `<folder>/<id>/workflow.yaml` and passes `--dir <folder>`.
