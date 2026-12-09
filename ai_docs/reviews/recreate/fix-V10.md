# fix-V10: second fix round of unit V10 (GATE 2, copied-text check, report)

Branch `fleet/recreate-T117-g10-correct-the-findings-of-the-second`, base `57eb1496c`. Tests are in
`tests/skills/app-recreate/test_gate2_isolation.py` and `tests/skills/app-recreate/test_copied_text.py`. Class codes:
`Iso` IsolationTest, `Snap` SnapshotTest, `In` InputTest, `Res` ResultsTest, `Lim` LimitTest, `Tab` ReportTableTest,
`Td` TeardownTest, `Ref` RefusalTest, `Rep` ReportTest, `Rpl` ReplayTest, `Web` WebUnitTest, `Fix` FixLoopTest,
`Lin` LinuxStandinTest, `CC` CopiedCheckTest, `Tok` TokenizerTest, `FS` FixSchemaTest. Each test named in a `fixed`
row failed on the base code: the new test files were run against the base code in a scratch worktree. The 2 report
tests of R09-F1 and V09-F5 failed against the previous `app_report.py`. Rows marked "test quality" correct a test, not
the code. The land step needs T-114 (G07), T-116 (G09), T-111 (G04) and T-113 (G06) on `fleet/recreate` first.

## V10 findings

| ID | Result | Evidence |
| --- | --- | --- |
| V10-F1 | fixed | `In::test_unit_incident_in_the_authority_root_fails_the_unit`. `check_domain` reads `app_domain.unit_incident` and `app_domain.halted` (G09), which read the A record and the C copy. |
| V10-F2 | fixed | `In::test_review_of_an_older_spec_with_the_same_spec_id_sends_the_unit_back`, `In::test_review_of_an_older_contract_sends_the_unit_back`. A review is bound through `app_roles.review_bound` (G09): the start line holds the package item sha256 of the spec and the sha256 of `K/contract-record.json`. GATE 2 also needs a recorded contract (`contract_digest`). |
| V10-F3 | fixed | `Rep::test_verify_reads_and_writes_under_the_transition_lock`. `verify` holds `state.transition(t)` for the whole run; `task_lock` is deleted. |
| V10-F4 | fixed | `Snap::test_dependent_tests_import_the_pinned_upstream_unit`, `Snap::test_dependent_of_a_changed_upstream_unit_waits`. Each upstream unit tree goes into the snapshot when `app_roles.current_pass` (G09) is true and the captured rows equal the record. Otherwise the unit gets an unsaved `waiting` row. |
| V10-F5 | fixed | `In::test_deleted_outside_file_leaves_the_copied_text_check_unverified`, `In::test_changed_outside_file_...`, `In::test_deleted_captured_script_...`, `In::test_changed_captured_script_...`, `In::test_renamed_captured_script_...`, `Fix::test_oversized_outside_file_leaves_the_copied_text_check_unverified`. References are the trusted `C/inventory.json` rows and the scripts rows of each trusted `C/runs/<id>/capture.json` (G06), each checked against its sha256. A missing or changed file is a gap. The trusted fingerprint shingles must all occur in the files read. |
| V10-F6 | fixed | `Snap::test_executable_file_keeps_its_mode_in_the_snapshot_and_the_record`. The snapshot keeps mode 0555 for an executable file. Each files row has the required field `mode` (`100644` or `100755`). |
| V10-F7 | fixed | `In::test_unreadable_clean_folder_fails_the_copied_text_check`. The tree walk records a folder that cannot be read as a problem, and the copied-text check fails. |
| V10-F8 | fixed | `Snap::test_stale_pass_shows_as_pending_in_the_report`, `Rep::test_unit_that_the_board_blocks_shows_as_blocked`. A passed record shows as `pending` when the board state is not `passed`. A board state `blocked` gives the outcome `blocked`. |
| V10-F9 | fixed | `Rpl::test_record_keeps_200_scenarios_and_the_totals_of_201`, `Rpl::test_report_shows_the_missing_checks_of_each_scenario`. Each replay row has `missing_count` and `gaps`; `counts` holds the totals and `listed`; the report names the scenarios and steps that it does not list. |
| V10-F10 | fixed | `Tab::test_title_with_a_pipe_keeps_10_columns`. `table_text` escapes `\`, `|` and the backtick. |

## First-review findings that V10 did not mark fixed

| ID | Result | Evidence |
| --- | --- | --- |
| R10-F1 | fixed | `In::test_sandbox_hides_the_authority_and_operator_roots_and_the_source_input`, `Td::test_sandbox_reads_grant_no_runtime_install_tree`, `Td::test_program_found_only_outside_the_system_folders_is_refused`. A and O and the source input are hidden. No runtime install tree is granted. A program must be in the clean files or in a system folder on PATH, or in a folder that the operator approves in `O/<task>/toolchains.json` (see the toolchain rows). |
| R10-F3 | fixed | `Res::*` (0 lines, a line that is not a result object, unknown id, 2 results for 1 id, fail line, missing id, file over 1 MiB or a symlink, scaffold id), `Snap::test_tests_that_write_no_result_line_do_not_pass`, `Snap::test_tests_that_skip_a_required_item_do_not_pass`. Results protocol: GATE 2 makes a new empty `results/results.jsonl` and sets `RECREATE_RESULTS`; each required behavior and scenario id (or `scaffold`) needs a `pass` line. Trust limit: the test and the code run in 1 sandbox, so the protocol proves that each item ran and reported, not that the report is honest. The reviewer role and the copied-text check are the other barriers. |
| R10-F4 | fixed | `Snap::test_review_binds_to_the_files_that_gate2_captured`. The review must name the digest of the tree that GATE 2 captured, and the live tree. |
| R10-F5 | fixed | Same tests as V10-F5. The references come from trusted records, not from a walk of the quarantine. |
| R10-F7 | open | No native Linux run is possible in this pane. `Lin::test_bwrap_run_serves_the_stand_in_inside_its_network_namespace` checks the arguments and runs the inner command. A Linux CI job must run GATE 2 under bwrap end to end (owner: CI). |
| R10-F8 | fixed | `CC::test_bad_input_exits_2` (`u1`, upper case, 1 digit more, `../`, a valid id with no folder), `CC::test_empty_clean_folder_does_not_pass`. |
| R10-F10 | fixed | `Ref::test_review_of_older_clean_files_sends_the_unit_back` (now asserts `fix_iterations` 0), `Web::test_web_unit_without_a_stand_in_does_not_pass`. A missing or unbound review and a missing bundle spend no fix round. |
| R10-F11 | fixed | `Lim::test_clean_tree_over_the_file_count_limit_is_not_passed`, `Lim::test_clean_tree_over_the_size_limit_is_not_passed`, `Lim::test_full_comparison_index_leaves_the_copied_text_check_unverified`, `Lim::test_spec_text_over_the_reference_budget_leaves_the_copied_text_check_unverified`. Caps: 20,000 files and 256 MiB for 1 tree; spec text is in the 64 MiB reference budget; the index has 3,000,000 keys (measured 354 bytes for each key). |
| R10-F12 | fixed | `Lim::test_blocked_dependent_that_cannot_be_recorded_is_an_error_and_others_continue`, `In::test_deeply_nested_spec_is_refused_without_an_error`. |
| R10-F13 | fixed | `Tok::test_minus_after_a_keyword_or_an_operator_keeps_the_sign_of_the_value` (`return -1103` gives `n:-1103`). |
| R10-F15 | fixed | `Rep::test_failed_json_publish_leaves_a_pair_that_a_reader_can_refuse`, `Rep::test_report_builds_and_publishes_under_the_transition_lock`, `Rep::test_report_files_are_recorded_in_the_authority_root`. 1 generation id in `report.json` and the line `Generation: <id>.` of `report.md`. Reader: `cmd_status._report_pair` reads `report.json` with `authority.trusted` and `report.md` with `authority.check`, and refuses a pair whose generation line differs (edit permitted by the orchestrator). Tests in `test_next_verify_audit.py`: `EndStepTest::test_a_rewritten_final_report_does_not_open_the_export`, `EndStepTest::test_a_report_pair_of_2_generations_does_not_open_the_export` (a stop between the 2 records, and a deleted `report.md`). Both failed before the reader change. |
| R10-F16 | fixed | `Lim::test_record_above_1_000_000_bytes_is_saved_and_read_back`. The code was correct; this adds the missing test. |
| R10-F18 | open | GATE 2 writes exactly 2 ordered line numbers. The in-house schema validator has no `maxItems`, and `schema.py` is not my file. The writer-fix reader in `app_roles.py` must check 2 integers, first <= second (owner: G09; NOTE sent). |

## Findings of other reports that name my files

| ID | Result | Evidence |
| --- | --- | --- |
| V07-F7 | fixed | `Web::test_web_unit_without_a_stand_in_does_not_pass`. A missing bundle makes the execution check `unverified`; nothing runs. G07 withdraws the bundle at the start of a build. |
| V07-F8 | fixed | `Rpl::test_capture_loss_makes_the_scenario_incomplete`. A capture loss is a gap, and a gap stops a pass. |
| V07-F18 | not a defect in my files | GATE 2 refuses a bundle with no scenario for the unit: `Rpl::test_bundle_without_scenarios_does_not_pass_the_replay`. The standalone command is G07's. |
| V08-F8 | open | The operand check of a scenario expectation belongs at handoff (`app_handoff.py`, owner G08). GATE 2 takes scenario results from the results protocol (R10-F3). |
| V09-F1 | fixed | Same test as V10-F1. |
| V09-F4 | fixed | `Lin::test_http_seam_with_replay_none_needs_no_stand_in`. `gate2.is_web` calls `app_roles.replayed` (G09), the 1 replay predicate. The spawn gate is G09's. |
| V09-F5 | fixed | `Rep::test_unit_that_the_board_blocks_shows_as_blocked`. `gate2.BLOCKED` is in `STOPPED`. |
| V12-F2 | fixed | `Rpl::test_incomplete_scenario_of_another_unit_does_not_stop_this_unit`, `Rpl::test_bundle_without_scenarios_does_not_pass_the_replay`. Only scenarios whose `units` names the unit count. |
| V12-F6 | not a defect in gate2 | `Exec.launched` starts the stand-in inside bwrap for a web unit: `Lin::test_bwrap_run_serves_the_stand_in_inside_its_network_namespace`. The text in `process.md` is the docs owner's. |
| V12-F7 | open | The text in `references/process.md` belongs to the docs owner (T-121 edits that file; I must not). |
| V13-F1 | fixed | Same test as V10-F1. |
| V13-F2 | fixed | Same tests as V10-F5. |
| V13-F3 | fixed | Same tests as V10-F2. |
| V13-F4 | fixed | Same tests as V10-F4 and V10-F8. |
| V13-F7 | fixed in gate2 | `Snap::test_dependent_tests_import_the_pinned_upstream_unit`. GATE 2 keeps the K layout and adds the pinned upstream trees. The export layout is G11's (decision Q2). |
| V13-F8 | fixed | `Rpl::test_excluded_browser_and_wall_steps_do_not_stop_the_replay`. Only `missing` steps and gaps stop a pass. |
| V13-F13 | fixed in gate2 | `Snap::test_executable_file_keeps_its_mode_in_the_snapshot_and_the_record`. Each files row has `mode`. The export join and scaffold retirement are G11's. |

## Requests from other units

| ID | Result | Evidence |
| --- | --- | --- |
| R09-F1 | fixed | `Rep::test_report_files_are_recorded_in_the_authority_root`. `report.md` and `report.json` are recorded with `authority.record` under the transition lock. |
| V04-F2 pattern (G04 item 4) | fixed | `Td::test_teardown_ends_a_process_that_left_the_group_of_the_run`, `Td::test_teardown_gets_the_run_marks_and_the_unreaped_leader`, `Td::test_sandbox_reads_grant_no_runtime_install_tree`. GATE 2 gives `runner.teardown` 2 real mark paths that the Seatbelt profile denies and allows, waits for the leader without a reap, and grants no runtime install tree. |
| Toolchain approval | fixed | `Td::test_operator_approved_toolchain_folder_runs_and_no_other_does`, `Td::test_toolchain_folder_that_is_wide_or_near_a_hidden_folder_is_refused`, `Td::test_rustup_and_nvm_folders_are_approvable_and_cargo_is_not` (0 bytes, 1 byte, symlink), `Td::test_credential_file_that_gets_content_refuses_the_next_run`. `O/<task>/toolchains.json` `read_roots`: exact, read-only, checked at each run. |
| Export repeat runs | fixed | `Td::test_prepare_gives_each_run_a_new_empty_result_file`. `prepare` replaces the results folder, also when a run left a symlink. |

## Test quality

| Item | Result | Evidence |
| --- | --- | --- |
| `test_failing_tests_send_the_unit_back` imported a wrong package | fixed | It uses the unit package and asserts `AssertionError` and no `ImportError` in the output. |
| `web = PASSED if SEATBELT` | fixed | `PASSED if DIRECT`: bwrap also serves the stand-in. |
| Trivially true `assertNotEqual` in `test_check_that_names_a_step_outside_the_scenario_does_not_pass` | fixed | Deleted; the test asserts the check status and note. |
| `test_copied_text.py:13` old id `u1` | fixed | The fixture uses a clean id and a trusted inventory. |
| `test_copied_text.py:540`, `:551` hard-coded fields and another sort key | fixed | `CC::test_fix_entries_hold_only_the_four_clean_side_fields` reads the command output and asserts the GATE 2 fix-list order; the command now uses `gate2.fix_list`. |
| `test_copied_text.py:610`, `:622` absence-only assertions | fixed | Both tests also assert the extracted values (`values`). |
| `test_copied_text.py:661` 1 depth only | fixed | `FS::test_record_paths_refuse_dot_segments_at_every_depth` checks each depth and a newline. |
| Toolchain refusal lost its file name and problem under a long path (found in the joined G10 + G11 run) | fixed | `Td::test_credential_file_that_gets_content_refuses_the_next_run` uses a toolchain folder name of 160 characters and asserts `O/toolchains.json` and the problem in the reason. It failed before the change, because the 200-character reason cap cut the text after the path. The refusal now names the file and the problem first, and the folder last. |
| Verify fixtures of other units without the new required fields | fixed | Permitted edits: `test_parallel_roles.py` `file_rows` adds `mode`; `test_next_verify_audit.py` `ReplayGapTest` rows add `missing_count` and `gaps`; `test_scaffold_unit.py` asserts the scaffold order only on units with a record in A, and asserts that 1 or more such unit exists. The 3 files: 160 tests OK on T-116 + G10. |
