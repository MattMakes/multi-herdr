# 22: Make the full gate green on the run branch

<!-- horch-ticket: 1 -->
**Persona:** primary `sonnet-feature`, fallback `opus` · **Parallel:** no
**Kind:** fix
**Review:** none
**Check:** `HORCH_REQUIRE_GIT=1 HORCH_REQUIRE_SQLITE=1 just gate`
**Own:** `crates/horch-core/tests/`

## Goal

`HORCH_REQUIRE_GIT=1 HORCH_REQUIRE_SQLITE=1 just gate` prints `GATE GREEN` on the tip of `fleet/recreate`.

## Context

The run gate failed at the first step, the format check. `cargo fmt --check` shows a difference in a Rust test of the roster (an `assert!` on `t.persona.contains("recreate export")` that is too long for 1 line). The gate stopped there, so the later steps of the gate did not run on this branch yet.

## Steps

1. Run `cargo fmt`. Commit the result.
2. Run the gate. Use your own Cargo target folder in your worktree.
3. If a later step fails, find the cause. Correct it when the correction is small and in a file of this run (`skills/app-recreate/`, `skills/skill-intake/scripts/intakelib/recreate/`, `tests/skills/app-recreate/`, `teammates/`, `crates/horch-core/tests/`, docs). These files are in your Own list for that purpose.
4. If the cause is not small, or it is outside those files, do not correct it. Send a BLOCKED line with the step, the exact error text and your proposal.

## Constraints

- Do not change what a test proves to make it pass.
- Never raise `scripts/comments/baseline.json`. Never add an entry to `scripts/deadcode/keep.json`.
- Never set `HORCH_BLESS=1`.
- Do not drop your worktree before the finish step.

## Done when

The gate prints `GATE GREEN`.

## Report

Send each step that failed and what you changed with `horch ledger done`.
