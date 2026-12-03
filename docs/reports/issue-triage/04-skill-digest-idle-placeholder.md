# Triage 04: skill digest, idle placeholder, plan fallback

## #369 INVALID

Evidence:

- The digest of a bundled skill is computed once, in `crates/horch-core/build.rs:116` (`tree_digest`). Production code reads it from `BUNDLED_SKILL_DIGESTS` in `crates/horch-core/src/skills/catalog.rs` (`bundled_entry`). Production code never recomputes it.
- The second implementation, `crates/horch-core/src/skills/catalog.rs:665-666`, is `#[cfg(test)]`. It was `#[cfg(test)]` at commit `877421c` too (`catalog.rs:820`). It is not a run-time digest.
- That test copy is an independent oracle. `build_time_digests_equal_the_run_time_digest` (`catalog.rs:697`) compares it with the build-time digest for every bundled skill. `skl_11_digest_covers_the_execute_bit` (`catalog.rs:714`) ties it to `horch_marketplace::integrity::tree_digest` for files without the execute bit.
- So a drift in `build.rs` fails `cargo test -p horch-core`. The issue's failure case ("every bundled skill looks modified") cannot ship silently.
- The proposed fix (1 shared source for `build.rs` and the test) removes the independent check. A bug in the shared rule then passes both sides. The fix costs more than it gives.

Change: none

## #374 VALID

Evidence: `(idle - awaiting assignment)` has 3 definitions: `crates/horch-core/src/execution/plan.rs:22` (`pub const IDLE_TASK`), `crates/horch-core/src/execution/records.rs:8` (`pub(crate) const IDLE_TASK`) and `crates/horch-core/src/telemetry/collect.rs:44` (`pub const IDLE_TASK`). Telemetry compares `r.task` with its copy at `collect.rs:823` and `collect.rs:1102`.

Change: none

Worth fixing: yes
Value: low
Effort: small
Reason: one `pub` constant in `execution::records` imported by `plan` and `telemetry::collect` removes the hand-kept copies in 14 changed lines, with `cargo test -p horch-core` and clippy green.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/04.patch

## #399 INVALID

Evidence:

- Every code path that writes a record task also writes `plan` from the same text with `telemetry::plan_slug`: `execution/records.rs:105-106` (spawn), `records.rs:191` (resume), `records.rs:221` (assign), `execution/plan.rs:412` and `plan.rs:455` (planned spawn).
- So for a new record, `plan` is `None` only when `plan_slug(&r.task)` is `None`. The fallback in `telemetry/collect.rs:818` then gives `None` too. It changes the result only for ledgers written before the `plan` field.
- The issue's harm ("a task text that mentions a plan path is attributed to that plan") is the same attribution that spawn and assign write into `plan`. It is the intended rule, not a defect of the fallback.
- Removing the fallback drops support for older ledgers. No removal condition is stated in the issue or the code.

Change: none

## Outside my scope

- `crates/horch-core/src/execution/store.rs:934` (`overlay_record`): the task from the task ledger replaces `r.task`, but `r.plan` is not updated. A record keeps the plan of its earlier task.
- `crates/horch-core/build.rs:104`: `skill_digests` is `pub(crate)` in a build script, where the visibility has no effect.
