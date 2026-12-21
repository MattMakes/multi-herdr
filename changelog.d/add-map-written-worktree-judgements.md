- `horch ledger add-map` now follows the notes under `## Worktree groups` in
  `MAP.md`: a written group shares 1 worktree, and an isolated ticket gets its
  own. `--dry-run` shows each note, and the computed groups beside a note that
  differs from them. A `**Worktree:**` line in a ticket still comes first.
- The parallelism report prints a judgement of several files once, and gives a
  source file and a folder a remedy that fits them.
