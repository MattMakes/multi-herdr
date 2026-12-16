# A run with no remote never pushes

A run records its remote in `runs.remote` when `horch ledger run new` creates
it: `--remote <name>`, else `origin` when that remote exists. A run whose
remote is empty is a local-only run. Land does not push its run branch
(`push_landed` in `crates/horch-core/src/taskledger/finish/land.rs`), no
`pr` finish step runs, and `horch worktree triage` does not offer a PR action
for its worktrees. When `origin` exists, `--no-push` is the only way to make a
local-only run. `--no-push` conflicts with `--remote`, removes `pr` from the
finish steps, and refuses `--steps` that name `pr`. `--remote` must name a
configured git remote, not a path or a URL.

## Consequences

- `horch ledger status` prints `Remote: none (local only).` for such a run.
- `horch ledger run close` needs no merged PR for a local-only run. It prints
  that the run pushed nothing and names the local run branch and its tip.
- A run that landed no commit beyond its base closes without a run gate.
