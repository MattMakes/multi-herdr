# Workflows are marked by references/workflow.md

A workflow is a skill that plans a multi-phase project for a fleet run. A
skill is a workflow when it ships `references/workflow.md`, which starts with
`<!-- horch-workflow: 1 -->` and holds an intake, a table of phases and 1
brief for each phase. A front-matter field such as `kind: workflow` does not
mark it. The file is the contract that `horch workflow plan <id>` reads: it
prints the intake and the phases, or with `--out <dir>` it writes `MAP.md`
and 1 ticket for each phase. The parser, the validator and the planner are in
`crates/horch-core/src/skills/workflow.rs`. Every workflow id starts with
`wf-`, and every `wf-` skill has the file (`fu_c02_*` in
`crates/horch-core/tests/skills_catalog.rs`).

## Consequences

- A phase row gives the category, the persona, the skills, the artifact, the
  check, the blockers and the gate of its ticket. A `Gate` cell becomes a
  workflow gate in the task ledger (ADR 0221).
- `--include` adds a conditional phase, `--skip` leaves a phase out, and
  `--check` replaces `{repo_check}`. `--next` prints the state of each phase
  of the active run.
- A workflow links to its phase skills only with informational links
  (ADR 0224).
