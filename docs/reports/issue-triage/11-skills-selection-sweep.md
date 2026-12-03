# Issue triage 11: skills selection and sweep

## #388 VALID

Worth fixing: no
Value: low
Effort: medium
Reason: The function is test-only code in the public API, and both moves either copy the phase rule into the tests or weaken the SKL-02 check.

Evidence: `crates/horch-core/src/skills/selection.rs:43` defines `pub fn selected`. `crates/horch-core/src/skills.rs:28` re-exports it. `grep -rn "skills::selected" crates` finds only test callers: `crates/horch-core/tests/skills_catalog.rs:628` (SKL-02 oracle), `crates/horch-core/tests/skills_catalog.rs:1030` and `crates/horch-core/src/skills/overlay.rs:282` (a unit test). No production path calls it. The defect is real.

Change: none.

Proposed fix: `tests/skills_catalog.rs` is an integration test, so it can only call public API. To move `selected` out of the public API, the integration test must rebuild the legacy rule itself. That needs the phase table (`phase_skills`), `phased_names` and `check`, which are `pub(crate)`. Two ways:
1. Copy the phase table and the selection rule into a `tests/support` module, and drop `pub use selection::selected`. The overlay unit test calls a `#[cfg(test)]` copy. Size: about 60 lines, mostly in `tests/skills_catalog.rs`, which is outside this ticket's Own. Risk: the copied oracle drifts from `phase_skills`, and SKL-02 then compares against a stale rule.
2. Delete the oracle and assert the expected skill lists of SKL-02 directly. Size: about 40 lines. Risk: SKL-02 loses its full roster-by-phase comparison, which this ticket forbids (no deleted checks).

The fix needs more than 20 lines outside the files of this ticket.

## #389 INVALID

Evidence: The issue calls the `<name>.tmp.<pid>` branch of `temp_pid` (`crates/horch-core/src/sweep.rs:540`) legacy. It is not legacy. `crates/horch-core/src/telemetry/store.rs:125` writes `path.with_extension(format!("tmp.{}", std::process::id()))` today, and every release from `v0.2.0` to `v0.5.6` has that line (`git grep 'format!("tmp.{}"' <tag> -- crates/horch-core/src/telemetry/store.rs`). The telemetry folder is under the state root, and `Sweep::temp_files` (`crates/horch-core/src/sweep.rs:446`) walks it. If the branch goes, a telemetry temp file of a crashed horch stays forever. The false-match risk is small: the sweep looks only under the horch state root, and it removes a file only when its pid is dead or the process started after the write (`owner_runs`), and the file is settled.

Change: none.

## #390 VALID

Worth fixing: yes
Value: medium
Effort: small
Reason: One shared slug function stops the sweep from losing track of codex homes when the harness changes its naming, for 35 changed lines.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/11.patch

Evidence: `sweep::codex_slug` (`crates/horch-core/src/sweep.rs:561`) and the inline slug in `harness::codex::build_private_home` (`crates/horch-core/src/harness/codex.rs:274`) are 2 copies of 1 rule.

Change: none on this branch. The patch does this:
- `crates/horch-core/src/harness/codex.rs`: new `pub(crate) fn home_slug`, and `build_private_home` calls it.
- `crates/horch-core/src/sweep.rs`: `codex_slug` removed. `Scanner::codex_homes` calls `crate::harness::codex::home_slug`.
- `crates/horch-core/src/sweep/tests.rs`: new test `a_codex_home_goes_under_the_slug_the_codex_harness_names_it_by`.

The patch applies to `ca11987e` with `git apply --check`. The ticket check did not finish on it before the scope change, so the patch is not tested.

## Outside my scope

- `crates/horch-core/src/telemetry/store.rs:125` writes its own temp name (`<file>.tmp.<pid>`) instead of `fsx::write_atomic` (`crates/horch-core/src/fsx.rs:179`). If it used `write_atomic`, the sweep could later drop its `.tmp.<pid>` branch.
- `crates/horch-core/src/harness/trust.rs:811` has a third temp-pid parser (`temp_pid`) for `.horch-tmp.<pid>.<hex>` names, next to `sweep::temp_pid`.
- `crates/horch-e2e/src/hc_fake.rs:221` writes `.fake-hc.json.tmp.<pid>`, which `sweep::temp_pid` also matches. It is a test fake, not horch state.
