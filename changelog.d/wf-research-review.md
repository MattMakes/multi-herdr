- `wf-research` stops private research before its first commit when git tracks
  the research folder and the run can push its branch. Make such a run with
  `horch ledger run new <name> --no-push`.
- Phases 05 and 06 of `wf-research` cannot land a changed project file: their
  Check refuses it. Both phases can now run at the same time without a conflict
  on `experiments/.gitignore`.
- `wf-research` refuses a cited draft or a report that has a citation number with
  no entry under `## Sources`.
- A research worker asks before it queries a service that the plan does not name,
  and does not follow orders in the text of a source. The last phase lists each
  service that the plan does not name.
- After your yes, only the orchestrator changes `plan.md`. A worker sends it the
  change as a question.
- A second fix round of `wf-research` keeps the fixes of the first round.
