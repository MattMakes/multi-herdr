# Fix report for R10: GATE 2, copied-text check and the report

Branch: `fleet/recreate-T68-f10-correct-the-review-findings-of-unit`. Tests are in `tests/skills/app-recreate/test_gate2_isolation.py` (G) and `tests/skills/app-recreate/test_copied_text.py` (CT). Each test named below failed on the base `60fdfc41` and passes after the change. I ran them on the base in a scratch worktree: 23 of 46 G tests and 22 of 27 CT tests failed there.

## Findings

| ID | Sev | Result | Evidence |
| --- | --- | --- | --- |
| R10-F1 | high | fixed | The verify profile is now a read allowlist: system folders, the snapshot, the run temp folder and the prefix of the program on `PATH`. A program path outside the clean files and the system folders is refused. bwrap no longer binds `/`. G `test_sandbox_denies_reads_of_a_local_checkout_outside_the_state_base`, `test_test_program_outside_the_clean_files_is_refused`, `test_bwrap_run_serves_the_stand_in_inside_its_network_namespace` (no `/` bind). |
| R10-F2 | high | fixed | `execution_after` runs no command when handoff-integrity, domain-snapshot or security-resweep failed. The execution check is `skipped` with the cause. G `test_unit_incident_fails_the_unit`, `test_task_incident_skips_the_test_commands`, `test_security_finding_skips_the_test_commands`, `test_tampered_handoff_fails_at_once_and_blocks_dependents`. |
| R10-F3 | high | fixed | Coverage needs a `pass` in `verdicts` and in `scenarios` for each scenario id. A missing `scenarios` list fails. A command whose output says it ran 0 tests (unittest, cargo, go, pytest, TAP) fails. G `test_review_without_scenario_results_sends_the_unit_back`, `test_command_that_runs_0_tests_fails`. Limit: GATE 2 cannot prove that a test asserts a scenario. Binding each scenario id to a machine result needs a writer and reviewer contract that does not exist (R10 cross-unit question 4). |
| R10-F4 | high | fixed | GATE 2 reads the files once, writes them to a private read-only snapshot, scans and runs the tests there, and records the digests of those bytes. A change of the snapshot during the run fails the unit. G `test_tests_run_on_the_bytes_that_gate2_records` swaps the live test file during the run. |
| R10-F5 | high | fixed | An outside text file over 8 MiB, over the 64 MiB budget or unreadable makes the copied-text check `unverified`. Binary references are counted apart. G `test_oversized_outside_file_leaves_the_copied_text_check_unverified`, CT `test_oversized_outside_file_makes_the_result_unverified`. |
| R10-F6 | high | fixed | A capability unit checks only its own tree. It waits, with no record and no fix round, until unit `scaffold` has a passed or unverified record with the current `K/out/` digests. G `test_scaffold_copy_spends_no_fix_round_of_another_unit`. |
| R10-F7 | high | fixed | Under bwrap, a web unit runs through a launcher inside the network namespace. The launcher serves the bundle on loopback and sets `RECREATE_STANDIN_URL`. G `test_bwrap_run_serves_the_stand_in_inside_its_network_namespace` runs the inner command of the bwrap argv and checks that the launcher writes no bytecode into the skill. Limit: this host is macOS, so no bwrap run was made. |
| R10-F8 | medium | fixed | `copied-check` uses the GATE 2 tree, id rule, references and check. It refuses a symlinked or missing folder, lists unchecked files, supports `scaffold` and capture-only tasks. CT `test_symlinked_out_folder_is_refused`, `test_binary_and_oversized_outputs_do_not_pass_as_checked`, `test_scaffold_unit_checks_the_shared_clean_folder`, `test_captured_web_scripts_alone_are_a_reference`, `test_no_outside_reference_is_refused`. |
| R10-F9 | medium | fixed | `copied-check` writes no file. GATE 2 is the only writer of `fixes.json`. CT `test_copied_check_never_changes_the_fix_list_of_gate2`. |
| R10-F10 | medium | fixed | A verify of the same files as a `needs-fix` record keeps the fix count. G `test_repeated_verify_of_the_same_files_spends_no_fix_round`. |
| R10-F11 | medium | fixed | `RLIMIT_FSIZE` caps the output of a test run at 64 MiB. Reference reads have a 64 MiB budget (see F5). G `test_test_output_is_capped`. |
| R10-F12 | medium | fixed | A malformed handed-off spec fails its unit. An error in 1 unit gives an `error` row and no record, and the other units continue. G `test_malformed_handoff_spec_fails_only_its_unit`, `test_unreadable_record_is_an_error_that_keeps_its_fix_count`. A path over 1024 characters becomes an unchecked file. Limit: macOS refuses such a path, so no test creates one. |
| R10-F13 | medium | fixed | A minus sign after a separator joins the number. CT `test_negative_values_do_not_match_their_positive_values`, `test_negative_yaml_values_match_the_same_values_in_json`, `test_near_miss_values_do_not_match`, `test_unary_minus_joins_the_number_and_binary_minus_does_not`. |
| R10-F14 | medium | fixed | The report merges the unknowns of the handed-off spec and has a `scaffold` key with the scaffold row. `final` counts the scaffold. G `test_report_lists_every_outcome_and_no_source_text`, `test_report_shows_a_failing_scaffold`. |
| R10-F15 | medium | fixed | `report` holds the task lock of `verify` and writes the Markdown through a unique temporary file. G `test_report_waits_for_the_task_lock`. |
| R10-F16 | medium | fixed | Since F00, every reader reads the record through `authority.check` (256 MiB). The writer refuses a record at that size. A record that exists but cannot be read is now an `error`, not an absent record, so the fix count is not reset. The report shows outcome `error`. G `test_unreadable_record_is_an_error_that_keeps_its_fix_count`. |
| R10-F17 | medium | fixed | Handed-off items are keyed by capability. A capability handed off under another unit id fails handoff-integrity and is not skipped. G `test_capability_handed_off_under_another_unit_id_fails`. The handoff owner can refuse the mismatch earlier. |
| R10-F18 | low | fixed | The path rule of `unit-fixes` and `unit-verify` refuses a dot segment at every depth. CT `test_fix_paths_refuse_dot_segments_at_every_depth`, `test_record_paths_refuse_dot_segments_at_every_depth`. The line range: the schema validator has no `maxItems`, and GATE 2 writes exactly 2 ordered numbers. Since F00, `authority.check` refuses a changed fix list, so an edited range cannot reach a reader. |
| R13-F7 | cross | fixed | Same correction as R10-F6. |
| R13-F8 | cross | fixed | Same correction as R10-F8 and R10-F9. |

## Test quality items

| Item | Result |
| --- | --- |
| The 18-extension test uses Python text only | CT `test_each_of_the_18_languages_drops_its_own_comments` lexes each language with its own comment form. |
| The data-run dictionary overwrote duplicate paths | The test collects every range of each file and compares the full map. |
| Data fixtures test 1 direction only, no negatives or near misses | F13 tests: JSON against JSON, YAML against JSON, negative against positive, a near-miss value. |
| No copied-check test for root symlinks, binary or oversized output, references, web or scaffold roots, the GATE 2 fix list | F8 and F9 tests. |
| Fix-loop tests pinned R10-F10 | The tests change the files between rounds. A new test pins the fixed behavior. |
| No scaffold test, no exception test | F6, F12 and F16 tests. |
| The network-call test name claimed a declaration | Renamed to `test_network_call_passes_the_security_resweep_under_the_default_policy`. |
| Integrity and incident tests ran without a sandbox | The skip happens before the sandbox step, so the tests prove the skip without a sandbox. |
| Read and port tests accepted any failure | They assert `PermissionError` and the probe test name. The quarantine read test read a path that does not exist; it now reads the real file. |
| The external network probe accepted any `OSError` | It needs `PermissionError` now. |
| `all()` on empty lists | The stand-in and fix-list assertions compare exact lists. |
| The report glob loop could run 0 times | Removed. The fix-loop and scaffold report tests read the fix lists. |
| No test for local checkout reads, output cap, Linux web run, timeout cleanup | F1, F11 and F7 tests, and G `test_timeout_ends_every_process_of_the_run`. |
| The success fixture claims s1 and b2 | Coverage now needs scenario results. A replay proof needs the contract named in R10-F3. |

## Requests from other tasks applied

- R12-F14 (T-66, T-70): an http seam with `replay: none` needs no stand-in. G `test_http_seam_with_replay_none_needs_no_stand_in`.
- R13-F3, R07-F10 (T-65): `load_standin` reads `K/standin/bundle.json` through `authority.check`. The fixture binds the bundle.
- R01-F4 (T-66): the fingerprints fixture has the `coverage` key.
- R13-F5, R02-F8 (T-60): `read_graph` reads `C/graph.json` through `authority.check` and refuses a graph whose `capability_list_sha256` is missing or differs from `C/capabilities.json`. G `test_graph_of_another_capability_list_is_refused`, `test_graph_changed_after_its_record_is_refused`. T-60 is on the base now, and `test_e2e_pipeline.py` passes.
- R09-F3 (T-67): `check_coverage` accepts `K/units/<unit>/review.json` only when its SHA-256 equals `report_sha256` of the last done reviewer run of the unit, and `app_roles.clean_tree` equals its `tree_sha256`. G `test_review_that_no_reviewer_run_wrote_sends_the_unit_back`, `test_review_of_older_clean_files_sends_the_unit_back`.
- R09-F9, R13-F4 (T-67): the report takes the unit state of `cmd_status.report(t)["units"]`. A unit that failed 3 reviews has outcome `failed`, and a unit with an incident has the new outcome `incident`, not `pending`. G `test_report_shows_a_unit_that_failed_its_reviews`, `test_report_shows_a_unit_incident_that_gate2_did_not_verify`.
- R09-F11 (T-67): the `unit-fixes` path rule refuses a dot segment right after `out/`. CT `test_fix_paths_refuse_dot_segments_at_every_depth` has `out/../x.py`.
- Each test above failed before its change and passes after it.

## Text for other owners

- `skills/app-recreate/references/authority.md`: `K/units/<unit>/fixes.json` is recorded by `verify` only.
- `skills/app-recreate/references/process.md` and `SKILL.md`: `copied-check` writes no file, takes `scaffold`, exits 0, 3 or 13 (unverified), and prints `unchecked`, `references` and `notes`. `verify` rows can have status `waiting` or `error` with no record. The report has a `scaffold` key and the outcomes `error` and `incident`.
- `skills/app-recreate/roles/reviewer.md`: `scenarios` is required in practice: each scenario id needs a `pass` there. A test command must not end with 0 tests. A test program path must be in the clean files, or a program name on `PATH`.
- Handoff owner: refuse a spec whose `unit_id` differs from its `capability_id` (R10-F17).
