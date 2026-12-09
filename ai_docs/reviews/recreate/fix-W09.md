# Fix table for W09 (third fix round, task H09)

Code paths are relative to `skills/skill-intake/scripts/intakelib/recreate/`. Test names are in `tests/skills/app-recreate/`: `nva` is `test_next_verify_audit.py`, `prt` is `test_parallel_roles.py`, `ssu` is `test_scaffold_unit.py`.

Shared change: the pass check (`app_roles.current_pass`) now requires the GATE 2 record, the full mode-bearing file rows (`gate2.file_rows`), no traversal problem, a fresh record, the current reviewer binding, and a current pass of each upstream unit. It evaluates each unit 1 time per question. The predicate is `gate2.Passes(t, layer).current(unit)` (H10). `app_roles.current_pass` and the admission query `app_roles._waiting` call it, and the board uses `gate2.unit_rows`, so admission, the board, GATE 2 and export use 1 predicate.

## New findings of W09

| ID | Severity | Result | Evidence |
| --- | --- | --- | --- |
| W09-F1 | high | fixed | `nva` FreshnessTest `test_a_later_reviewer_error_ends_the_pass_for_each_consumer`: after a failed reviewer retry, `current_pass` is False, the board does not show `passed`, and `spawn writer` of the dependent exits 2. Export reads the same predicate in `export._check_current` and refuses. |
| W09-F2 | high | fixed | `app_domain.GATE_RECORDS` holds `K/standin/bundle.json`, so the authority record judges it. `nva` `test_a_publication_while_an_independent_writer_runs_is_no_incident`; `test_a_changed_published_bundle_is_still_an_incident` keeps the check for changed bytes. The same pattern for `standin build` (D draft, C rejected bundle): the board offers the build only while no role runs (`test_the_board_offers_the_build_only_while_no_role_runs`). See KL-1. |
| W09-F3 | medium | known limit | Effect: a unit incident before handoff stops the contract step for every unit, and `next` shows no action. Reason: the contract unit set is shared by `cmd_contract`, admission, GATE 2 and export in 3 units; a change in 1 place gives a wrong pass. The incident and the blocked dependents stay in the report. |
| W09-F4 | medium | fixed | `cmd_status._manifest` reads the manifest through its authority record and validates it against `export-manifest`. Freshness compares the authority entry times of the manifest and `C/report.json`. Compare takes the destination of the GATE 1 decision. `nva` `test_an_unrecorded_manifest_does_not_stand_for_a_delivery`, `test_compare_reads_the_destination_of_the_operator_decision`, `test_compare_is_the_last_row_after_an_export_only` (an invalid recorded manifest offers export). |
| W09-F5 | medium | fixed | Full rows with mode in the pass check. `nva` `test_a_mode_change_ends_the_pass_for_each_consumer`. |
| W09-F6 | medium | fixed | `_observer_spawn` reads the latest observer of each run. `nva` `test_a_later_observer_error_offers_the_observer_again_after_an_earlier_success`. |
| W09-F7 | medium | fixed | `app_roles._require_room`: `spawn` refuses when the role log has no room for 64 KiB for each active role plus the new role. `prt` `test_a_role_starts_only_with_room_in_the_log_to_settle`. The append refusal no longer tells the operator to move the log. See KL-2. |
| W09-F8 | medium | fixed | `app_roles.task_of` finds the task from the path as given first, then from the resolved path. The no-follow reader then refuses the link and the claim ends with an error. `prt` `test_a_status_folder_linked_out_of_the_task_ends_the_claim_with_an_error`. |
| W09-F9 | medium | fixed | `gate2.Passes` keeps 1 result for each unit, and `app_roles._waiting` uses 1 `Passes` object for all dependencies. `prt` PassMemoTest `test_each_unit_is_checked_once_on_a_graph_of_splits_and_joins` (12 splits and joins, 37 units, 37 checks). |
| W09-F10 | medium | fixed | `cmd_status._drafted` offers an analyst when `app_scan.draft_scan_rejected` (H08) is True. `prt` `test_a_rejected_scan_of_the_current_draft_goes_back_to_an_analyst`. |

## Findings of the second and first review (W09 table)

| ID | Result | Evidence |
| --- | --- | --- |
| V09-F1 | fixed (second round) | W09 verified it. The incident readers now read A only (V10-F1 row). |
| V09-F2 | fixed (second round) | W09 verified it. |
| V09-F3 | fixed (second round) | W09 verified it. The pre-contract case is W09-F3. |
| V09-F4 | fixed (second round) | W09 verified it. |
| V09-F5 | fixed (second round) | W09 verified it. |
| V09-F6 | fixed (second round) | W09 verified it. |
| V09-F7 | fixed | The rest is W09-F6. |
| V09-F8 | fixed | The rest is W09-F7. |
| V09-F9 | fixed (second round) | W09 verified it. |
| V09-F10 | fixed | The rest is W09-F8. |
| R09-F1 | fixed | `app_domain.halted` and `unit_incident` read only the authority folder. A C copy alone does not stop work. `prt` `test_only_the_authority_record_of_an_incident_stops_work`. Each domain incident writer (`app_domain._record`) writes the A record first. |
| R09-F2 | known limit | Effect: 2 clean roles that run at the same time on 1 side have no writer identity for a file; the check accepts a write that the sibling listed. Reason: per-role write roots need a change in `horch spawn` (operator decision, 2026-12-08, horch core list). |
| R09-F3 | known limit | Effect: `Window.written` uses the file time after the snapshot as proof that the claimant wrote its report. Reason: the same missing writer identity as R09-F2. The report digest and the review binding still bind the bytes. |
| R09-F4 | fixed | The pass check binds the current review and the full file rows (W09-F1, W09-F5). |
| R09-F5 | fixed (second round) | W09 verified it. |
| R09-F6 | fixed (second round) | W09 verified it. |
| R09-F10 | fixed (second round) | W09 verified it. The board row now carries the digest (W04-F1 row). |
| R09-F12 | fixed | `domain.take` (shared skill-intake code) skips a folder that it cannot read. `app_roles.take` walks the 3 side roots with an error handler first and ends the claim with an error. `prt` `test_a_folder_that_the_snapshot_cannot_read_ends_the_claim_with_an_error`. `domain.py` is unchanged. |
| R09-F15 | fixed (second round) | W09 verified it. |

## Findings of other reports that name H09 files

| ID | Severity | Result | Evidence |
| --- | --- | --- | --- |
| W03-F6 | low | fixed (H09 part) | `app_roles.audit_digest` returns `unreadable` for an `OSError`. `nva` `test_a_read_fault_of_the_audit_log_is_an_unreadable_digest`. The reader in `app_audit.py` is not in H09 files. |
| W04-F1 | high | fixed (H09 part) | The `observe-run` row of `next` has `--plan-sha256 <digest>`, and its ports come from the plan bytes of that digest (`cmd_status._pending_plan`). `prt` `observe_step` helper in `test_observer_plan_becomes_an_operator_step` and 3 other observer tests. The observer brief shows the flag with a placeholder. The launch check is H04 (`runner.py`). |
| W04-F5 | medium | not a defect in H09 files | `cmd_status._consumes` trusts the run status in the A record. The wrong status comes from the runner classification (H04). |
| W08-F3 | medium | not a defect in H09 files | `app_roles._scanned` admits a sanitizer on the scan record. The scanner gives the wrong pass (H08). |
| W10-F1 | high | not a defect in H09 files | `app_roles.plan` already uses the approved closure (`_reach` through capabilities not marked build). The GATE 2 part is H10. |
| W10-F4 | medium | fixed (H09 part) | The pass check compares mode rows (W09-F5). `gate2.scaffold_ready` is H10. |
| W10-F5 | medium | fixed | The board reopens a passed record when an upstream unit is not `passed` (`cmd_status._upstream_reopened`). `nva` `test_an_upstream_edit_reopens_the_pass_of_its_dependent`. Traversal part: `nva` `test_an_unreadable_file_ends_the_pass_for_each_consumer` passed before the change (the review tree binding catches it); it is now a regression test. |
| W11-F10 | medium | fixed | Same as W09-F9. |
| W12-F2 | high | fixed (H09 part) | The publish row gets `--secrets-file <secrets-file>` when the build record has a declared secrets digest. `nva` `test_a_publish_row_after_a_build_with_secrets_asks_for_the_secrets_file`. Skill text: H12. |
| W12-F3 | medium | fixed | Same as W09-F10. |
| W13-F5 | medium | known limit | Effect: after a new scenario record, `next` offers no stand-in rebuild while the draft equals the published bundle. Reason: the build record holds no digest of its inputs, and that record is in `standin.py` (H07); the operator runs `recreate standin build` again by hand. |
| W13-F6 | medium | fixed | Same as W09-F4. |
| W13-F7 | medium | fixed | `app_roles.review_inputs` adds the trees of each dependency (scaffold and upstream units) and the digest of the published stand-in for an http unit. `nva` `test_a_changed_upstream_or_scaffold_needs_a_new_review`. `test_a_scaffold_change_needs_a_new_review_and_makes_unit_records_stale` now expects the unit at `written`. |
| W13-F8 | medium | fixed (H09 part) | Same as W09-F5. GATE 2 and export use the same rows through `gate2.Passes` (H10). |
| V10-F1 | carried by H10 | fixed (H09 part) | Same as R09-F1. 7 fixtures of other units wrote only a C copy. H10, H08 and H07 changed theirs. H09 changed the 2 export fixtures in separate commits with no assertion change (orchestrator, 2026-12-09). `ssu` `test_failed_scaffold_blocks_every_capability_unit` now writes the A record. |

## Test quality items of W09

| Item | Result |
| --- | --- |
| Export tests with bare K manifests (`nva` 356, 401, 415, 427) | fixed: the helper binds a schema-valid manifest in A; an unrecorded manifest has its own test. |
| `nva` 878 leaves admission and export outside | fixed: W09-F1 test checks the board, `current_pass` and admission. |
| Freshness tests leave mode and review outside | fixed: W09-F1 and W09-F5 tests. |
| `prt` 974 fixed delay | known limit: the lock tests use a 2 s delay; a deterministic check needs a hook in `state.transition`, which is not in H09 files. |
| `prt` 892 checks only absence | fixed: the W09-F6 test checks the presence of the spawn row. |
| `prt` 1024 run record without a status | fixed: both records have `status`. |
| `prt` 1044 append refusal only | fixed: W09-F7 test covers admission and settlement. |
| Status-link test covers a leaf link only | fixed: W09-F8 test links the parent folder. |
| `test_clean_ids.py` 69 tests a local helper | not a defect: W09 states that the end-to-end checks at 60 and 77 use production outputs. |
| `ssu` 196 filters missing records | fixed: each unit that is not `waiting` must have a record. |
| Scan rejection recovery untested | fixed: W09-F10 test. |
| Pre-contract incident untested | known limit W09-F3. |

## Known limits

- KL-1: a manual `recreate standin build` while a role runs records a task incident for that role (fail closed). The board does not offer the build then. Reason: the stand-in sanitizer may edit the D draft, so an authority record cannot judge the draft bytes.
- KL-2: an end record larger than 64 KiB (a draft folder with about 600 files) can still fail at a full role log. Reason: the reserve is a fixed bound for each role.

## Counts

- Finding IDs (44): fixed 37 (11 of them "fixed (second round)"), not a defect 3, not reproduced 0, known limit 4, open 0.
- Test quality items (12): fixed 9, not a defect 1, known limit 2.
- Extra known limits outside the finding rows: 2 (KL-1, KL-2).
