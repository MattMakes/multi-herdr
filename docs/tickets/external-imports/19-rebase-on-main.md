# 19: Rebase the run branch on the new main

<!-- horch-ticket: 1 -->
**Persona:** primary `opus`, fallback `codex-sol` · **Parallel:** no
**Kind:** quality
**Review:** none
**Check:** none

## Goal

The branch `fleet/external-imports` (PR #467) is rebased on `origin/main` (commit `ca11987e`, PR #466), all its 18 changes are kept, the full gate passes on the new tip, and the new tip is on the remote.

## Context

- The operator ordered this rebase on 2026-11-30. This ticket is the authorization for 1 `git push --force-with-lease` of `fleet/external-imports`. It authorizes no other push.
- Old tip: `ed11cbbfc19e5d5bdb956487e37f37284834a884`. It has 18 commits on top of `06930d95`.
- `main` moved to `ca11987e` ("Godot and Rust support, fleet workflow fixes, run pull request text"). It rewrote `skills/orchestrate/SKILL.md` and changed skills, teammates, prompts and oracles.
- The orchestrator tried `git rebase origin/main`. Commit 1 of 18 (`2357b144`, "Add an operator review gate for specs and ticket maps") has a content conflict in `skills/orchestrate/SKILL.md`: section 0 (the branch adds 1 step, "Gate each spec and `MAP.md` by its Review gate") and section 8 (main made the list shorter). Later commits can have more conflicts.
- No other task of this run is in work during this ticket. Do not land through `horch ledger finish` steps that change the run branch: this ticket moves the run branch itself.
- Frozen oracles pin skill byte sizes: `crates/horch/tests/oracles/`, `crates/horch-core/tests/baseline_oracles.rs`. `HORCH_BLESS=1` writes them again. `skills/orchestrate/SKILL.md` has a limit of 12288 bytes (`crates/horch-core/tests/skills_catalog.rs`).
- The skill catalog reads a lone backtick word that is a skill name (for example `check`) as a use of that skill.

## Steps

1. Run `horch ledger worktree scratch rebase-467 --from fleet/external-imports` (read `horch ledger worktree scratch --help` first for the exact form). Work only in that worktree.
2. Run `git fetch origin`, then `git rebase origin/main`.
3. Resolve each conflict. Rule: keep the structure and wording of `main`, and add the change of the branch commit to it. For `skills/orchestrate/SKILL.md`: keep main's sections 0 and 8, add the review-gate step to section 0 with correct step numbers, and keep the file at 12288 bytes or less. If the file is too large, make the new step shorter; do not delete a rule of main. Check: `git diff origin/main --stat` shows each file the 18 commits changed.
4. For a conflict in an oracle file or a golden prompt file, take the version of `main`, finish the rebase, then write the oracles again in step 5.
5. Run `./scripts/phase-gate.sh && python3 -I skills/design-system/scripts/test_palette.py`. If only oracle or golden tests fail because of intended text of this branch, run those tests with `HORCH_BLESS=1`, read the diff, and commit it as 1 commit "Bless oracles after the rebase on main". Run the full command again. Check: exit code 0.
6. Run `git range-diff ed11cbbf...HEAD` (base `06930d95` and `origin/main`). Check: no commit of the 18 is lost, and no change of a commit is lost other than a resolved conflict.
7. Move the branch: `git branch -f fleet/external-imports HEAD` (from the scratch worktree; the branch is checked out in no worktree), then `git push --force-with-lease=fleet/external-imports:ed11cbbfc19e5d5bdb956487e37f37284834a884 origin fleet/external-imports`.
8. Run `gh pr view 467 --json mergeable,headRefOid`. Check: `headRefOid` is the new tip.
9. Drop the scratch worktree with `horch ledger worktree drop` and a reason.

## Constraints

- Do not push `main`. Do not merge the PR. Do not push a branch other than `fleet/external-imports`.
- If the lease push is refused, stop. Send `horch tell orchestrator "BLOCKED: ..."` with the output and end your turn.
- If a conflict needs a decision that changes behaviour (not text), send `horch tell orchestrator "QUESTION: ..."` and end your turn.
- Do not change a file that the 18 commits and the conflict resolution do not need.
- Never read, print or use `ANTHROPIC_API_KEY`. No attribution lines in commits.

## Done when

- `git merge-base --is-ancestor origin/main origin/fleet/external-imports` exits 0.
- The command of step 5 exits 0 on the new tip.
- The DONE summary gives the new tip, each conflict file with 1 line on its resolution, and the result of step 5.

## Report

Run `horch ledger done` with the summary. This ticket has no commit of its own in a task worktree: if `horch ledger finish` has nothing to land, drop the task worktree with a reason, as a report ticket does.
