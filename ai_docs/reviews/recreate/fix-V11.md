# fix-V11: second fix round of unit V11 (export and the end-to-end test)

Tests are in `tests/skills/app-recreate/`. `I` is `test_export_incremental.py`, `E` is `test_e2e_pipeline.py`,
`R` is `test_repo_rules.py`. Code is `skills/skill-intake/scripts/intakelib/recreate/export.py`. Each `fixed`
test failed on the base commit `57eb1496` (red runs in the task transcript), except the rows marked "guard":
a guard passed on the base because the base was already correct, and it now detects a regression.

## Shared design of the corrections

- Order of `recreate export`: read the decision in O, then select under `state.transition(t)` (records,
  graph, contract, K bytes read 1 time into memory), then the task lock, then the destination lock, then
  repository checks, prior metadata, plan, person-change check, stage, integration, commit. The transition
  lock is never taken inside an export lock.
- The destination lock is `flock` on the destination folder itself. It is the same lock for every state base
  and every spelling of the path. The export keeps that folder descriptor for the whole transaction and checks
  that the path and `.git` still name the same inodes before the commit.
- The commit is 1 transaction: take `.git/index.lock` (refuse when it exists), write files (each write is a new
  inode by rename), build the new index in a temporary file and refuse when `diff-files` shows a converted
  file, create the branch, set HEAD, move the new index in through the lock. A failure at any step restores
  files, deletes the branch, restores HEAD, and the message names each part that it could not restore.
- Prior metadata in the destination (`capabilities.json`, `assets-needed.json`, `.recreate/export-record.json`)
  is accepted only in the form that an export writes: known fields, clean ids, clean slot ids, evidence files
  that the record gives to the capability, a mode in each record row, text that passes the wall check of the
  task. Retained file digests go through the outside-digest check. All of this happens before the stage.
- The stage is written to `K/.export-stage-new` and moved to `K/export-stage` when it is complete. The
  manifest is written through `authority.record`, so a role cannot change it without an incident. It has a
  new `retained` list.
- Unit selection: a unit is a candidate when it is a build unit, has no unit incident, has a current passed
  record. Then every unit whose plan dependency is not selected is dropped, until no unit drops. Independent
  units stay.

## Rows

| ID | Result | Test or reason |
| --- | --- | --- |
| V11-F1 | fixed | `I::TestPriorMetadata::test_asset_row_with_an_unknown_field_refuses_before_the_stage`, `test_capability_with_an_outside_id_refuses_before_the_stage`, `test_capability_with_an_unknown_field_refuses_before_the_stage`, `test_capability_with_outside_text_refuses_before_the_stage`. Each also checks that K has no stage. |
| V11-F2 | fixed | `I::TestDestinationPaths::test_write_replaces_a_hard_linked_file_and_keeps_the_other_name`. Writes use a temporary name and `rename`. Identity recheck: `_git_dir` compares the path and the held descriptors before the commit. |
| V11-F3 | fixed | `I::TestDestinationGit::test_author_lookup_reads_no_operator_environment`. The lookup uses the restricted git wrapper (no global config, no inherited environment). Else the fallback identity. |
| V11-F4 | fixed | `I::TestDestinationGit::test_held_index_lock_refuses_before_any_change`, `test_failure_after_the_branch_is_created_restores_the_repository`. Incomplete recovery is named in the message (`_undone`). |
| V11-F5 | fixed | `I::TestUpstream::test_missing_upstream_record_blocks_its_dependent`, `test_failed_upstream_blocks_its_dependent_and_keeps_an_independent_unit`. |
| V11-F6 | fixed | `I::TestLocks::test_export_refuses_while_another_export_holds_the_destination_by_another_name`. The lock is the folder inode, so 2 state bases and 2 spellings get 1 lock. |
| V11-F7 | fixed (export); GATE 2 part with G10 | `I::TestDestinationPaths::test_mode_change_by_a_person_refuses`, `test_executable_file_keeps_its_mode` (record binds the mode), `I::TestOwnership::test_same_bytes_with_another_mode_than_a_remaining_owner_refuses`. G10 adds the required `mode` to each GATE 2 row. `_verified` compares it with the K mode: `I::TestDestinationPaths::test_mode_change_after_gate2_refuses` runs when that schema lands, and skips before. |
| V11-F8 | fixed | `E::TestIntegrity::test_folders_that_differ_only_in_case_refuse_before_the_stage`. `check_paths` folds every folder prefix. The stage moves in only when complete. |
| V11-F9 | fixed | `I::TestDestinationGit::test_unborn_repo_with_an_ignored_file_refuses`. |
| V11-F10 | fixed | `I::TestDestinationGit::test_attribute_that_changes_a_verified_file_refuses`. |
| V11-F11 | fixed | `I::TestMaterialize::test_candidate_symlink_is_copied_and_a_submodule_is_named`. A symlink is copied as a symlink. A submodule gives the integration status `unverified`, the `excluded` list in the manifest, and no command runs. |
| V11-F12 | fixed | `I::TestMaterialize::test_blob_over_the_limit_refuses_the_check`, `test_tree_over_the_total_limit_refuses_the_check`. Sizes come from `cat-file --batch-check`. Each blob streams to its file with `cat-file blob`. |
| V11-F13 | fixed | `I::TestDestinationPaths::test_owned_file_becomes_a_folder_on_reexport`. The person-change check skips a path whose parent is removed, and the index removes rows before it adds rows. |
| R11-F2 | fixed | As V11-F2. |
| R11-F5 | fixed | As V11-F3. |
| R11-F6 | fixed | As V11-F6. |
| R11-F7 | fixed (export) | As V11-F7. |
| R11-F9 | fixed | As V11-F9. |
| R11-F10 | fixed | As V11-F4. |
| R11-F11 | fixed | As V11-F8. |
| R11-F16 | fixed | `R::test_each_rule_covers_the_package_of_the_cli`. The 3 guards read named root tuples, and the test checks that each tuple holds the package. |
| R11-F17 | fixed (export); GATE 2 part with G10 | As V11-F7. |
| R11-F18 | fixed | Guard: `E::TestIntegrity::test_oversized_file_is_read_no_further_than_the_limit` (counts reads). Integration reads: as V11-F12. |
| V02-F2 | fixed (export side); compare with G02 | Each exported row has `clean_id` equal to `capability_id`. A retained row without it refuses: `I::TestPriorMetadata::test_capability_with_an_outside_id_refuses_before_the_stage`. G02 matches `clean_id` to `clean_id`. The all-stage test keeps `--map` until G02 lands. |
| V10-F4 | fixed (export side); GATE 2 snapshot with G10 | As V11-F5. Closure uses the plan dependencies. |
| V10-F5 | not a defect (export) | `_outside_digests` reads `C/inventory.json` and `C/asset-manifest.json` through `authority.trusted`, the acquisition records bound in A, not a walk of live files. The reference corpus of GATE 2 belongs to G10. |
| V10-F6 | fixed (export side); GATE 2 with G10 | As V11-F7. |
| V10-F7 | not a defect (export) | The export walk stops on an error: guard `E::TestIntegrity::test_unreadable_folder_in_a_unit_refuses`. The GATE 2 walk belongs to G10. |
| V13-F1 | fixed | `I::TestUpstream::test_upstream_with_a_unit_incident_blocks_its_dependent`, guard `E::TestOnlyPassedUnits::test_halted_task_refuses_and_writes_nothing`. Export calls `app_domain.halted(t)` and `app_domain.unit_incident(t, unit)`. G09 moves their state to A with the same names. |
| V13-F3 | fixed (export side) | `E::TestIntegrity::test_contract_record_of_another_handoff_generation_refuses`, `test_contract_record_of_other_units_refuses`. Export compares the record with `app_handoff.generation(t)` and refuses a generation with the key `refused` (G08 contract). Review binding in GATE 2 belongs to G10 and G08. |
| V13-F4 | fixed (export side) | As V11-F5. The report overlay belongs to the owner of `app_report.py`. |
| V13-F7 | fixed (export side) | As V11-F11. The GATE 2 layout belongs to G10. |
| V13-F10 | not a defect (export) | The exported list already holds `clean_id`. Compare belongs to G02. |
| V13-F12 | fixed, 1 part open | As V11-F1, plus `I::TestPriorMetadata::test_retained_file_with_outside_bytes_refuses`. Open: no record names an application lineage, so the export cannot scope prior records to 1 lineage. The operator must decide if a lineage id goes into the GATE 1 decision. |
| V13-F13 | fixed | `I::TestOwnership::test_scaffold_file_stays_while_a_retained_unit_remains`, mode rows as V11-F7. |
| V13-F14 | fixed (export side), 2 parts open | `E::TestDestination::test_destination_other_than_the_gate1_destination_refuses`, `test_manifest_is_bound_in_the_authority_root`. `_switch` failures are in the rollback (V11-F4). The manifest has a `retained` list. Open for the owner of `cmd_status.py`: build the operator command from O and offer a retry after `integration-failed`. Open for the skill text owner: `references/export-and-compare.md` must say that `tree/` holds new and generated files and `retained` names the rest. |
| V13-F15 | fixed | `E::TestRolePipeline::test_scaffold_without_a_sandbox_is_unverified` (runs where no sandbox exists), and the all-stage test now has `skipUnless(SANDBOX)`. |
| G00 item 13 | fixed | `E::TestIntegrity::test_export_graph_check_refuses_a_graph_of_another_list` calls the own check of export directly. |
| TQ verify fixture with empty checks | not a defect | The export tests test how export consumes a bound record. GATE 2 checks are tested in `test_gate2_isolation.py`. The all-stage test uses real verification. |
| TQ role fixture: failed, blocked, independent | fixed (export level) | `I::TestUpstream::test_failed_upstream_blocks_its_dependent_and_keeps_an_independent_unit`. Observation in the all-stage test stays open: the repository fixture has no web capture (owner of web observation). |
| TQ repo rules and 64 MB read | fixed | As R11-F16 and R11-F18. |
| TQ failure assertion and rollback after ref | fixed | `E::TestIntegration::test_failing_contract_test_stops_the_delivery` now checks refs and the index. Rollback after the branch: as V11-F4. |
| TQ markers and asset metadata | partly fixed | Prior asset metadata: as V11-F1. Fix-list leakage: not a defect for export, which writes no fix list. Open (low): no test has nonempty `used_by`, because the fixture specs have no asset refs. |
| TQ lock path and mode authority | fixed | As V11-F6 and V11-F7. |
| G10 results protocol | done | The role pipeline writes result lines: `tests/test_results.py` in each unit and `report-results` in the scaffold. Both write nothing when `RECREATE_RESULTS` is not set. |

Counts: 45 rows. fixed 39 (12 of them fix only the export part; another owner holds the rest), not a defect 4,
partly fixed 1, done 1. Open parts: 1 in V13-F12 and 2 in V13-F14. No `high` row is open.
