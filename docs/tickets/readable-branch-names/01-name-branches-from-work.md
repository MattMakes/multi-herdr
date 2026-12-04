# 01: Name each branch from its work, never from a workspace id

<!-- horch-ticket: 1 -->
**Persona:** primary `rust-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Review:** none
**Check:** `cargo fmt --all -- --check && cargo clippy -p horch-core -p horch --all-targets -- -D warnings && cargo test -p horch-core -p horch && cargo test -p horch-e2e --test i308_fleet_steward`
**Own:** `crates/horch-core/src/taskledger/runs.rs`, `crates/horch-core/src/taskledger/worktree_ops.rs`, `crates/horch-core/src/taskledger/finish/mod.rs`, `crates/horch/src/cmd/taskledger.rs`, `crates/horch/src/cmd/taskledger_spawn.rs`, `crates/horch/src/cmd/recipes.rs`, `crates/horch-core/tests/`, `crates/horch-e2e/tests/i308_fleet_steward.rs`, `teammates/_base/fleet-orchestrator.md`, `docs/fleet-workflow.md`, `docs/specs/task-ledger.md`, `docs/live-checks/harnesses.md`, `README.md`, `CHANGELOG.md`

## Goal

Every branch, run slug and worktree folder that horch creates has a name a person can read.
Today `horch ledger task` makes the run `solo-<workspace id>` and the branch
`fleet/solo-<workspace id>`. On the hc backend the id is `sp` plus 32 hex characters, so the branch
is `fleet/solo-sp211b731ae5b59e14653018cb253e66d0`. Task branches and scratch branches start with
the run branch or the run slug, so they carry the hash too.

## Requirements

- R1: A new solo run takes its name from the title of its first task. The slug is
  `solo-<title slug>`. The run branch is `fleet/<title slug>`. Example: title "Fix the quota
  refresh" gives `solo-fix-the-quota-refresh` and `fleet/fix-the-quota-refresh`.
- R2: No name contains the workspace id.
- R3: A second task in the same workspace joins the same active solo run. `active_solo` finds the
  run by `workspace_id` plus `is_solo`, not by its slug.
- R4: A solo run from an older horch (`solo-w7`, `solo-sp<hex>`) that is still active keeps working.
  New tasks of that workspace join it. Do not rename existing runs or branches.
- R5: On a collision, append `-2`, `-3` and so on, to the slug and the branch together. A collision
  is: an existing run of the project with the slug in any status, a local branch, or a
  remote-tracking branch `refs/remotes/<remote>/<branch>`.
- R6: When the title has no ASCII letter or digit, the title slug is `one-off-<YYYY-MM-DD>`.
- R7: `slug()` in `crates/horch/src/cmd/taskledger.rs` cuts at a word boundary. Its maximum stays
  40 characters. A first word longer than 40 characters is cut at 40.
- R8: `horch ledger run new` refuses a slug or a `--branch` that holds an opaque id.
  `horch ledger worktree new` refuses such a name too, for task and scratch worktrees. An opaque id
  is 12 or more consecutive hex characters with at least 1 digit. The error names the opaque part
  and asks for a name that says what the work is. R8 checks only the name the caller gives, so a
  legacy run branch never blocks its own tasks. Write 1 function in `horch-core` for the rule.
- R9: Solo behavior stays the same in all other ways: minimal profile, `is_solo`, and
  `refuse_a_2nd_workspace_run`.

## Steps

1. Read `solo_slug`, `is_solo`, `solo_new_run` and `active_solo` in
   `crates/horch-core/src/taskledger/runs.rs`.
2. Read `queue_one_off_in`, `solo_run`, `default_branches` and `slug` in
   `crates/horch/src/cmd/taskledger.rs`.
3. Read both worktree branch builders: `worktree_new` in `finish/mod.rs` and the one at line 87 of
   `worktree_ops.rs`.
4. Write failing tests for R1 to R8. Include a hc workspace id such as
   `sp5465b3798dd0df521adb0ec7c4a3692d`. In a git fixture, assert the run branch, a task branch and
   a scratch branch hold no workspace id.
5. Implement. Then run the tests.
6. Search `crates`, `teammates`, `docs` and `README.md` for `solo-<workspace>` and `solo-w`. Update
   each text that states the old name. The briefing must say: run the `horch spawn` line that
   `horch ledger task` prints.
   Update the golden prompt expectation to match. Leave historical records as they are:
   `docs/specs/test-suite-audit.md`, `docs/specs/hark/SIMILARITY.md`, `docs/tickets/`, and the
   drill in `docs/specs/telemetry.md`.
7. Add 1 entry under `## Unreleased` in `CHANGELOG.md`.
8. Search again for code that builds a branch name with `git branch` or `worktree add -b`. Report
   each builder you found and why its name is readable.

## Out of scope

- Do not rename, push or delete existing branches. Do not touch PR 465.
- Do not rename session ids, state folders or workspace ids.
- PR 467 changes `worktree_ops.rs`, `finish/mod.rs`, `taskledger.rs` and `golden_prompts.rs` too.
  Keep the diff small there. Do not reformat and do not move code.
- Add no code comments.

## Done when

- The check passes.
- Tests prove R1 to R8, and each failed before the change.
- The done report lists the branch builders of step 8.
