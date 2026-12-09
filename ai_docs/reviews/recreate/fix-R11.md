# Fix report for R11: export and the end-to-end test

Branch: `fleet/recreate-T69-f11-correct-the-review-findings-of-unit`. Each new test failed on the old `export.py` before the correction (31 of 31 red, run on 2026-12-08), then passed after it. Test files: `tests/skills/app-recreate/test_e2e_pipeline.py` (E) and `tests/skills/app-recreate/test_export_incremental.py` (I).

## Findings

| ID | Severity | Result | Test or reason |
| --- | --- | --- | --- |
| R11-F1 | high | fixed | E `TestDestination.test_non_writable_destination_stages_in_k_and_prints_the_command`: the manifest has no `command` key and no C path. The command is on stdout only. `cmd_status` builds its own command from the task, so it needs no change. |
| R11-F2 | high | fixed | I `TestDestinationPaths.test_tracked_symlink_on_an_output_folder_refuses`, `test_symlink_at_the_record_folder_refuses`; E `TestIntegrity.test_git_metadata_path_refuses_before_any_write`. Every read and write in the destination walks real folders with `O_NOFOLLOW` and `dir_fd`, so a path change after the check cannot redirect a write. The record path gets the same conflict check. |
| R11-F3 | high | fixed | I `TestDestinationPaths.test_removal_of_a_name_with_glob_characters_is_literal`. Removal uses `os.unlink` and `git update-index --index-info` with literal paths. `GIT_LITERAL_PATHSPECS=1` is set for every git call. |
| R11-F4 | high | fixed | I `TestDestinationPaths.test_ignored_verified_file_is_committed`; E `TestFullPipeline.test_build_units_export_to_a_standalone_repo_with_1_commit` compares each committed blob and mode with the stage. Blobs come from `hash-object --no-filters`; the tree is built in a temporary index and checked entry by entry against the verified bytes before the commit. |
| R11-F5 | high | fixed | I `TestDestinationGit.test_destination_hooks_do_not_run`, `test_destination_with_a_filter_driver_refuses`. Git runs with `core.hooksPath=/dev/null`, `core.fsmonitor=false`, no system or global config and a minimal environment. The commit uses plumbing (`commit-tree`, `update-ref`). A repository config with `filter.*`, `include.*` or `includeIf.*` is refused. |
| R11-F6 | high | fixed | I `TestLocks.test_export_refuses_while_another_export_holds_the_destination`, `test_export_refuses_while_another_export_of_the_task_runs`. A task lock in A and a destination lock beside A are held from the prior-record read to the last write. The branch is created with `update-ref` `create`, which fails when the branch exists. |
| R11-F7 | high | fixed | I `TestOwnership.test_shared_file_records_every_owner`, `test_shared_file_stays_while_an_owner_remains`, `test_replacing_a_file_of_another_owner_refuses`. The record holds `owners` (a list). A path is removed only when no owner remains, and other bytes for a path of an owner that is not exported again are refused. |
| R11-F8 | high | fixed | E `TestIntegrity.test_record_of_another_task_refuses`, `test_record_that_fails_its_schema_refuses`. The record is validated against `unit-verify`, and its `task_id` and `unit_id` must match. |
| R11-F9 | high | fixed | I `TestDestinationGit.test_initialized_repo_with_staged_work_refuses`, `test_initialized_empty_repo_gets_its_first_commit_on_main`. `git status` must be empty for every repository, also with no `HEAD`. The first commit goes to `refs/heads/main`. |
| R11-F10 | medium | fixed | I `TestDestinationGit.test_write_failure_restores_the_destination`. Writes keep a journal. A failed write restores each changed file, removes each new folder, and stops with exit 2. A retry then succeeds. |
| R11-F11 | medium | fixed | E `TestIntegrity.test_file_and_folder_on_1_path_refuse_before_any_write`, `test_names_that_differ_only_in_case_refuse`. In the destination, a name that differs only in case or Unicode form from an existing entry is refused at write time. |
| R11-F12 | medium | fixed | E `TestIntegrity.test_third_party_licence_file_refuses` (`NOTICE_VENDOR`, `NOTICE VENDOR` and 3 more). The check uses `targets.LICENCE_PREFIXES`. |
| R11-F13 | medium | fixed | I `TestOwnership.test_unit_with_only_scaffold_rows_retires_its_files`. The exported owners come from the passed records, plus `@scaffold` and `@generated`. Each passed record must list the same `K/out` files. |
| R11-F14 | medium | fixed | I `TestDestinationGit.test_retry_of_an_incremental_export_is_a_no_op`. The intended tree is compared with `HEAD` and with the branch tip before the branch is refused. |
| R11-F15 | medium | fixed | E `TestIntegrity.test_third_party_licence_file_refuses` records each notice with its real digest and requires the licence message. |
| R11-F16 | medium | fixed | `tests/skills/app-recreate/test_repo_rules.py`: the key-name, ASCII and bytecode tests also scan `skills/skill-intake/scripts/intakelib/recreate`; `test_rules_cover_the_package_of_the_cli` proves that the scan reaches `export.py`. No violation existed, so the new scope found nothing to fix. |
| R11-F17 | medium | fixed | I `TestDestinationPaths.test_executable_file_keeps_its_mode`. The mode comes from the K file and goes to the stage, the manifest and the commit (`100755`). Gap: the GATE 2 record holds no mode, so a writer can set the executable bit after verify. The record belongs to `gate2.py` and `unit-verify.schema.json` (another unit). |
| R11-F18 | medium | fixed | E `TestIntegrity.test_oversized_file_refuses_without_a_full_read`. K reads and destination reads use `fstat` and a size limit (`gate2.FILE_LIMIT` in K, 16 MiB in the destination) before the read. |
| R11-F19 | medium | fixed | E `TestIntegrity.test_unreadable_folder_in_a_unit_refuses`. The walk raises on an unreadable folder. A unit root or `K/out` that is a symlink or not a folder is refused. |
| R13-F6 | should fix | fixed (export part) | E `TestIntegration` (4 tests; 3 need an OS sandbox and skip without one). The export runs the contract `build` and `test` commands in the verification sandbox on a copy of the full tree that it commits. A failure stops the delivery with exit 6. No test command gives `not-tested`, and no sandbox gives `unverified`; both print "the exported tree is not tested". Open for `gate2.py` (other unit): run each unit test in a tree with `K/out` and the upstream units. |

## Requests from other tasks

| Source | Result |
| --- | --- |
| T-60, reference text for `compare` | applied |
| T-66, `provenance.notes` in 2 fixtures | applied |
| T-66, `coverage` key in `fingerprints.json` fixtures | not needed: no fixture in my files writes `fingerprints.json`; `acquire` writes it |
| T-60, R13-F5 and R02-F8: dependencies from `C/graph.json` | fixed, fails closed: a graph with no `capability_list_sha256`, or with another digest than `C/capabilities.json`, is refused with exit 5. The key lands with T-60, so this branch lands after T-60. Tests build against a bound graph fixture. |
| T-67, R09-F4 and R09-F6: `prepare` refuses a halted task and takes a pass only from a fresh record | fixed: E `TestOnlyPassedUnits.test_halted_task_refuses_and_writes_nothing` (exit 2) and `test_record_older_than_an_upstream_record_stays_out`. Both failed before the change. `prepare` calls `app_domain.halted`, and a record is a pass only when `app_roles.fresh_record` with `app_roles.plan_deps` is true |

## Test quality

| Item | Result |
| --- | --- |
| Cross-unit test with a wrong digest | fixed: the record now holds the real digest, so only the ownership check can refuse it |
| No blob or mode comparison | fixed: `committed()` compares git blobs and modes with the stage |
| `PipelineCase.ready` name | not changed: `test_authority.py` (another unit) calls it. The new helper `ready_with` names its inputs |
| Combined case with a real failed verification | not changed: that test needs `verify` with a failing sandbox run, which belongs to the GATE 2 unit |
| Fixture records | each fixture record is a full `unit-verify` record now |
