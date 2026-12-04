# 02: Resolve the merge conflict of PR 472 with main

<!-- horch-ticket: 1 -->
**Persona:** primary `opus` · **Parallel:** yes
**Kind:** report
**Review:** none
**Check:** none

## Goal

PR 472 (`fleet/refresh-usage-telemetry-promptly-and-on`, tip `ca8c7cea`) merges into `main` with no
conflict, and its code builds and passes its tests. This task does not land on the run branch
`fleet/readable-branch-names`. Its result is 1 merge commit pushed to the branch of PR 472.

## Facts

- The only conflict is in `crates/horch/src/cmd/spawn.rs`. It has 2 hunks.
- Hunk 1 is in the spawn function. `main` adds `read_skills`, `add_project_skills` and the
  `add_ticket_skills` block. The PR branch adds the `needs_prestaged_worktree` block that sets
  `plan.execution.workdir` (commit `c012236e`).
- Hunk 2 is below it. `main` adds the functions `add_project_skills` and `enable_available`. The PR
  branch adds the function `needs_prestaged_worktree`.
- Both sides add code. Keep both sides in each hunk. Do not drop a line of either side.

## Steps

1. Run `git fetch origin`.
2. Run `horch ledger worktree scratch pr-472-merge-main --from origin/fleet/refresh-usage-telemetry-promptly-and-on`.
   If `scratch` takes no `--from`, run `horch ledger worktree scratch --help` and follow it. Do not
   run `git worktree add`.
3. In that worktree, run `git merge origin/main`. Do not rebase. Do not force-push.
4. Resolve `crates/horch/src/cmd/spawn.rs`. Read `git show c012236e` and the `main` version first.
   Decide the order of the 2 blocks of hunk 1 from what each block reads and writes in `plan`.
   State the order and the reason in the merge commit message.
5. Run `cargo fmt --all -- --check`.
6. Run `cargo clippy -p horch-core -p horch --all-targets -- -D warnings`.
7. Run `cargo test -p horch-core -p horch`.
8. Run `cargo test -p horch-e2e --test sandboxed_worktree --test telemetry_hc_restart`.
9. Fix a failure that the merge causes, in the merge commit or 1 commit after it. Report a failure
   that `origin/main` has too; do not fix it here.
10. Commit the merge. Add no attribution line.
11. Run `git push origin HEAD:fleet/refresh-usage-telemetry-promptly-and-on`.
12. Run `gh pr view 472 --json mergeable,headRefOid`. Wait up to 2 minutes for `MERGEABLE`.
13. Run `horch ledger worktree drop` for the scratch worktree after the push. Then run
    `horch ledger done`.

## Out of scope

- Do not edit the PR text. Do not merge PR 472.
- Do not touch `fleet/solo-sp211b731ae5b59e14653018cb253e66d0`, PR 465 or PR 467.
- Do not touch `.worktrees/T1-name-each-branch-from-its-work-never-fro`.
- Do not wait for CI.

## Done when

- `gh pr view 472` shows `MERGEABLE`.
- Steps 5 to 8 pass on the pushed commit. The done report gives each command and its result.
- The done report names the pushed commit and the order chosen in step 4.
