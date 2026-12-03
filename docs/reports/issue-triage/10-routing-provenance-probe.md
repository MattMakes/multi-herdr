# Issue triage 10: routing provenance and version probe

## #386 VALID

Worth fixing: no
Value: low
Effort: large
Reason: Both copies come from 1 decision in `execution/plan.rs`, so they agree in practice, and the fix needs a record format migration across about 15 files.

Evidence:

- `crates/horch-core/src/execution/plan.rs:350-351` still writes `draft.via` and `draft.substitution_reason` on each substitution, next to the stored `routing` provenance.
- `crates/horch-core/src/execution/plan.rs:194-203` (`resume_routing`) falls back to `RoutingProvenance::legacy` when a record has no `routing`.
- `crates/horch-core/src/routing/decision.rs:414` defines `RoutingProvenance::legacy`.
- `crates/horch/src/cmd/context.rs:235-241` (`launched_teammate`) reads `routing.resolved` and then falls back to `record.via`.
- `crates/horch-core/src/execution/store.rs:796-799` prints `ran via` from `via` and `substitution_reason`, not from `routing`.
- `grep -rln substitution_reason crates` lists 15 files.

The defect is real: 1 decision is stored twice, and readers handle both shapes with no end date.

Change: none.

Proposed fix: add a record schema version. Migrate each record without `routing` once, with `RoutingProvenance::legacy`. Then stop writing `via` and `substitution_reason`, make the readers in `execution/plan.rs`, `execution/store.rs`, `telemetry/collect.rs`, `cmd/context.rs` and `cmd/telemetry/view.rs` use `routing` only, and delete `legacy()`. Size: about 250 to 400 changed lines in about 15 files, with tests and fixtures. Risk: it changes the ledger record format and drops read support for records that older horch releases wrote. No code or issue states a removal condition. Out of scope by the ticket rules (file format, old data, more than 20 lines outside Own).

## #387 NOT-APPLICABLE

Evidence:

- The issue justifies the 15 s `VERSION_TIMEOUT` by the dataset preflight: "a missed version fails the dataset preflight".
- Commit `306bfe72` (TRF-47, "Remove competitive dataset rounds") deleted `multi-herdr-dataset` and `crates/horch-core/src/dataset/`. `ls crates` has no dataset crate. `grep -rln preflight crates` finds no match.
- `harness_version` (`crates/horch-core/src/routing/quota_probe.rs:277`) has no caller outside its own test (`quota_probe.rs:699`).
- The remaining users of `VERSION_TIMEOUT` treat `VersionProbe::NoAnswer` as a soft result, not as a failure:
  - `probe_harnesses` (`quota_probe.rs:546-573`) skips a `NoAnswer` and keeps the previous version.
  - `crates/horch/src/cmd/agentlist.rs:58` shows the probe result in a list.
  - `crates/horch-core/src/harness/update.rs:209,221` records the version before and after an update.

No path fails on a slow `--version` today, so the "too short fails the preflight" side of the trade-off is gone. The 15 s value only bounds a wait that runs in parallel threads.

Change: none.

## Outside my scope

- `crates/horch-core/src/routing/quota_probe.rs:277`: `pub fn harness_version` has no caller outside the test at `quota_probe.rs:699`. It is dead code in the public API.
