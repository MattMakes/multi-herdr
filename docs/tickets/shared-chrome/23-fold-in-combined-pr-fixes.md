# 23: Fold the shared-Chrome fixes of pull request 476 into the run branch

<!-- horch-ticket: 1 -->
**Persona:** primary `sonnet-feature`, fallback `rust-developer` · **Parallel:** no
**Kind:** fix
**Review:** light
**Check:** `bash scripts/phase-gate.sh`
**Own:** `crates/ui-prop-tester/`, `crates/horch-core/src/browser/guard.rs`, `skills/one-page-design/`, `skills/video-capture/scripts/capture.mjs`, `skills/video-qa/`, `skills/ui-redesign/references/evidence.md`, `docs/architecture.md`, `CHANGELOG.md`, `docs/tickets/shared-chrome/`

## Goal

Pull request 476 (branch `fleet/master-pr`) combines this run's pull request 475 with fixes from an
audit. 4 of those fixes change the shared-Chrome work. Put the same 4 commits on this run branch,
so that pull request 475 holds them too.

## Facts

The 4 commits exist on `origin/fleet/master-pr`. Apply them in this order:

1. `e1a606c7` Set Chrome ownership in the launch test fixture (`ui-prop-tester/src/browser/process.rs`).
2. `42c84749` Scope browser downloads and count external test profiles (tracker, guard, tests).
3. `7a4408bd` Handle browser lock failures and timeout cleanup (skill scripts, docs).
4. `fd1198a1` Remove repeated video QA reference details.

`e1a606c7` is a merge commit on that branch: apply it with `git cherry-pick -m 1 e1a606c7`.

## Steps

1. Run `git fetch origin fleet/master-pr`.
2. Cherry-pick the 4 commits in the order above. Keep each commit message.
3. When a cherry-pick conflicts, take the version of `origin/fleet/master-pr` for that file
   (`git checkout origin/fleet/master-pr -- <file>`), then continue. Record each conflict.
4. Confirm that each file of the 4 commits now equals its version on `origin/fleet/master-pr`:
   `git diff origin/fleet/master-pr -- <file>` prints nothing.
5. Copy this ticket file from
   `/Users/matthewscott/repo/multi-herdr/docs/tickets/shared-chrome/23-fold-in-combined-pr-fixes.md`
   into the same folder of your worktree and commit it unchanged.
6. Run the Check 1 time. Run `horch ledger complexity`.
7. Run `horch ledger finish` in the foreground.

## Out of scope

- Do not apply other commits of pull request 476. They belong to other pull requests.
- Do not change the code of the 4 commits. Add no code comments.

## Done when

- The 4 commits are on the run branch, and step 4 shows no difference.
- The Check passes.
- The done report lists each conflict and how it was resolved.
