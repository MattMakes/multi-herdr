- The hourly cleanup and `horch doctor --clean` keep skill bundles, Codex
  homes, handoffs, registries and mail when horch cannot read the ledger or 1
  of its session records, and they print the reason. Before, an older horch
  with a newer ledger could remove the Codex home of a live pane.
- The cleanup also treats a record that only an old session file holds as
  ended when its pane is closed or its launch was abandoned.
- `horch compact` and `horch mode` refuse a role whose pane belongs to another
  project in the same workspace, and they name that project. A new orchestrator in a workspace
  ends the record of the earlier one, also when that one is of another project.
- A read error no longer lets horch link a Codex or Pi session that another
  record already has. The harvest log names the error.
- The hook `keep-landed-work` no longer blocks a commit because of a landed
  change that the task branch had already replaced when the task started.
