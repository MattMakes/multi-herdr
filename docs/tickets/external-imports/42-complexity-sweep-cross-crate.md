# 42: complexity-sweep blames unchanged functions when a task changes 2 or more crates

<!-- horch-ticket: 1 -->
**Persona:** primary `sonnet-bugfix`, fallback `codex-terra` · **Parallel:** yes
**Kind:** bugfix
**Review:** none
**Check:** `cargo test -p horch-core`
**Own:** `crates/horch-core/src/taskledger/finish/complexity.rs`

## Goal

The complexity-sweep step reports a Rust finding only for a function that the branch changed, also when the branch changes files in 2 or more crates.

## Context

- Found in T-20 of this run (2026-11-30) by rust-developer-1. The task changed 3 crates. The step reported 4 `functionLength` findings in `crates/horch-core/tests/golden_prompts.rs` for functions with no changed line.
- Root cause as reported, not yet verified by a test: `rust_violations` in `crates/horch-core/src/taskledger/finish/complexity.rs` runs clippy with `--workspace` 1 time for each changed crate. For each run, `rust_starts` holds only the files of 1 crate. `keep_changed` then uses the end line `u64::MAX` for a function in a file of another crate, so the finding overlaps each later changed line of that file.
- Evidence files: `/Users/matthewscott/.horch/evidence/72dcf083-4892-4c8a-a516-93fb87b1b6fc/f855d8cd-87a3-4a98-bc8d-986df7e54fb6/3-clippy.json` and the 2 files beside it.

## Steps

1. Write a failing test first: a change set with files in 2 crates, a clippy finding in a file of crate A for a function with no changed line, and a changed line later in that file. Check: the test fails before the fix because the finding is kept.
2. Fix the cause. A finding in a file whose function starts are not known in this run must not get an open end line: either collect the function starts for all changed files before the filter, or drop findings for files that are not of the crate of this run.
3. Check that each finding is reported 1 time only when 2 or more crate runs see the same file.
4. Run the Check line.

## Constraints

- Do not change the pass rule of the step: 0 violations in functions the branch changed.
- Never read, print or use `ANTHROPIC_API_KEY`. No attribution lines in commits. Write no code comments.

## Done when

- The Check passes, and the new test fails without the fix.
- The DONE summary states the verified root cause.

## Report

Run `horch ledger finish`, then `horch ledger done`.
