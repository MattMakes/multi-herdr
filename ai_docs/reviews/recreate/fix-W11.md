# fix-W11 — Third fix round of export and the end-to-end test (H11)

Branch `fleet/recreate-T166-h11-correct-the-findings-of-the-third`. Code: `skills/skill-intake/scripts/intakelib/recreate/export.py`. Tests: `tests/skills/app-recreate/test_export_incremental.py` (`inc`), `test_e2e_pipeline.py` (`e2e`), `test_repo_rules.py` (`rules`). Each new test failed before its correction (red run: 21 of 23 new tests failed; the 2 others are the folder-to-file rollback case and the owner-bit case, see their rows).

## New findings of W11

| ID | Sev | Result | Evidence |
| --- | --- | --- | --- |
| W11-F1 | high | fixed | `inc` `test_record_row_inside_git_refuses_and_keeps_the_git_file`, `test_record_row_on_the_record_folder_refuses`. Reproduced: before the fix the export deleted `.git/config` and exited 0 (git `update-index` ignores the `.git` path and exits 0). `_record_row` now refuses a prior path in `.git` or `.recreate`, by the same folded rule as new output (`_reserved`), except the 2 generated names. |
| W11-F2 | high | fixed | `inc` `test_asset_row_with_text_for_its_width_refuses_before_the_stage`, `test_record_owner_that_is_not_a_clean_id_refuses`, `test_record_path_with_outside_text_refuses`, `TestIntegrationNote.test_failed_command_output_stays_out_of_the_note`; `e2e` `test_failing_contract_test_stops_the_delivery` asserts the manifest holds no command output. Asset rows are typed (kind equals the slot prefix, integer width and height, status `needed`, `used_by` of clean ids). Record owners must be clean unit ids, `@scaffold` or `@generated`. Record paths pass the leakage scan. The manifest note names the command and exit code only; the output tail goes to stderr in the `IntegrationFailed` message. |
| W11-F3 | high | fixed | `inc` `test_failure_after_a_file_becomes_a_folder_restores_the_file` (red: "could not restore docs"), `test_failure_after_a_folder_becomes_a_file_restores_the_folder` (passed before, kept as a guard). `_rollback` removes new leaves, then the folders the export made, then restores earlier leaves. |
| W11-F4 | high | fixed | `inc` `test_gate1_stop_during_the_check_refuses`, `test_task_incident_during_the_check_refuses`, `test_new_verify_record_during_the_check_refuses`. `run` reads O under `state.transition`. `_commit` takes `state.transition` again before the index lock and holds it through the publication. Under it, `_recheck` compares the GATE 1 decision, the task halt, `_check_current` and the A digests of the selected verify records. Lock order: task lock, destination lock, transition, index lock. The integration check runs outside the transition. |
| W11-F5 | high | fixed | `inc` `test_person_edit_of_a_written_file_during_the_check_stays`, `test_person_commit_during_the_check_refuses`, `test_git_folder_replaced_during_the_check_refuses`, `test_index_lock_of_another_git_command_stays` (red with the old cleanup, shown by a one-off run that put the old unconditional unlink back). `_put` and `_drop` refuse a file whose bytes and mode are not the accepted ones, at the moment of the write; the rollback restores. Under the index lock, HEAD must equal the parent of the new commit. The `.git` inode is pinned after preflight. The lock cleanup unlinks `index.lock` only when it is the inode that the export made. |
| W11-F6 | high | fixed | `inc` `test_retained_file_that_a_person_changed_to_outside_bytes_refuses`, `test_unowned_file_with_outside_bytes_refuses`. `check_candidate` hashes each regular blob of the candidate tree that the export does not write (1 streamed `git cat-file --batch`) and refuses an outside digest with exit 5. This also refuses a local outside checkout as the destination, because its files carry outside digests. The retained record digest stays the bytes that the export wrote: the conflict check needs it (see W13-F3). |
| W11-F7 | high | fixed | `inc` `TestWebIntegration.test_check_of_a_web_unit_reaches_the_published_stand_in`. When an exported unit is a web unit (`gate2.is_web`), `Exec` gets `gate2.load_standin(t)`. The test patches `runner.sandbox_kind` and `gate2._started` only; the stand-in server, `RECREATE_STANDIN_URL` and the loopback request are real. Known limit: a retained web unit of an earlier task is tested with no stand-in, because its stand-in belongs to that task. |
| W11-F8 | high | fixed | Code: H10 (`gate2.git_mode`, owner bit) in `export._bounded` and the `e2e` fixture. Test: `inc` `test_owner_bit_alone_sets_the_executable_mode` (mode `0o654` exports as `100644` in the commit and the record). It passes on this base because H10 landed first. |
| W11-F9 | medium | fixed | `inc` `test_record_row_with_a_list_for_its_mode_refuses`, `test_deeply_nested_record_refuses`, `test_record_with_a_duplicate_key_refuses` (red: Traceback, Traceback, exit 0). `_parse_dest` catches `RecursionError` and refuses a repeated key; `_record_row` checks the type before the membership test. |
| W11-F10 | medium | fixed | `inc` `TestUpstream.test_selection_checks_each_unit_pass_1_time` (red after the H09 rebase: the scaffold was checked 3 times). `_check_current` uses 1 `gate2.Passes` for all selected units, so each unit and ancestor is checked 1 time for each check (selection, then publication). |
| W11-F11 | medium | known limit | Effect: no single end-to-end run takes a failing upstream through real GATE 2, the report and export. Reason: the parts have tests: `test_gate2_isolation` `test_failing_unit_stops_alone_and_blocks_its_dependents`, `test_failed_unit_blocks_transitive_dependents_only`, `test_parallel_roles` `test_an_upstream_incident_blocks_a_reviewed_dependent_and_the_report_follows`, `inc` `TestUpstream`; the full fixture needs a second sandboxed role pipeline (more than 40 lines). |
| W11-F12 | low | open | The text is in `skills/app-recreate/references/export-and-compare.md`, which H11 does not own. A NOTE to the orchestrator gives the lines for its owner (H12), with the new refusals of this round. |

## Rows carried from the second review

| ID | W11 status | Result | Evidence |
| --- | --- | --- | --- |
| V11-F1 | partly fixed | fixed | Remaining part is W11-F2: typed asset values, scanned record paths, clean owners. |
| V11-F2 | fixed | fixed | Unchanged. W11-F5 adds the concurrency part. |
| V11-F3 | fixed | fixed | Unchanged. |
| V11-F4 | partly fixed | fixed | Remaining part is W11-F3. |
| V11-F5 | fixed | fixed | Unchanged. The incident fixtures move to A in H09. |
| V11-F6 | fixed | fixed | Unchanged. |
| V11-F7 | fixed | fixed | W11-F8 test added. |
| V11-F8 | fixed | fixed | Unchanged. |
| V11-F9 | fixed | fixed | Unchanged. |
| V11-F10 | fixed | fixed | Unchanged. |
| V11-F11 | fixed | fixed | `inc` `test_tree_with_a_submodule_runs_no_command` now covers the command suppression. |
| V11-F12 | fixed | fixed | `inc` `test_regular_blobs_stream_to_their_files` now shows that only the symlink blob is read whole. |
| V11-F13 | fixed | fixed | W11-F3 adds the late-failure case. |
| R11-F2 | partly fixed | fixed | Remaining part is W11-F1. |
| R11-F5 | fixed | fixed | Unchanged. |
| R11-F6 | fixed | fixed | Unchanged. |
| R11-F7 | fixed | fixed | Unchanged; W13-F3 adds the scaffold owner. |
| R11-F9 | fixed | fixed | Unchanged. |
| R11-F10 | partly fixed | fixed | Remaining part is W11-F3. |
| R11-F11 | fixed | fixed | Unchanged. |
| R11-F16 | fixed | fixed | Test quality item 5 below. |
| R11-F17 | fixed | fixed | Unchanged; W11-F8. |
| R11-F18 | fixed | fixed | Unchanged. |

## Findings of other reports that name export files

| ID | Sev | Result | Evidence |
| --- | --- | --- | --- |
| W13-F3 | high | fixed | Outside bytes: W11-F6 tests. Scaffold replacement: `inc` `test_changed_scaffold_file_with_a_retained_unit_refuses` (red: exit 0 and README replaced); `_join` uses `_keepers`, so `@scaffold` counts as an owner while earlier units stay. Stale digest, removal and mode of a retained file: not a defect. The record row is the export baseline ("each exported file with its SHA-256", reference lines 42 to 44); the conflict check needs it to refuse a later overwrite of the person change (`inc` `test_export_stops_and_names_a_file_a_person_changed`). The committed tree is checked by `_check_tree` and now by `check_candidate`. |
| W13-F4 | high | fixed | Same as W11-F4. |
| W09-F1 | high | fixed (H09 part) | H09 makes `app_roles.current_pass` call `gate2.Passes` with the review binding. Export reads that predicate at selection and again under the transition at publication (`_recheck`). |
| W10-F1 | high | not a defect in H11 files | Export takes the closure from `app_roles.plan(t, decision)["deps"]` in `passed_units` and `_check_current` (W10 names `export.py:324` as the correct reader). |
| W09-F4 | medium | not in H11 files | `cmd_status._manifest` (H09). Export records the manifest in A at each status. |
| W09-F9 | medium | fixed (H11 part) | Same as W11-F10. |
| W13-F6 | medium | not in H11 files | Same as W09-F4 (H09). |
| W13-F8 | medium | fixed (H11 part) | Export reads mode rows (`_verified`) with `gate2.git_mode`; W11-F8 test. The `current_pass` part is H09. |
| V13-F12 | partly fixed | fixed | Same as W13-F3. |
| V13-F13 | partly fixed | fixed | Same as the scaffold part of W13-F3. |
| V13-F14 | partly fixed | not in H11 files | The remaining part is `cmd_status` (W13-F6, H09). |

## Test quality items of W11

| # | Item | Result |
| --- | --- | --- |
| 1 | `e2e` role results written apart from the behavior assertions | fixed: `tests/test_money.py` and `tests/test_layout.py` write `b1` and `two-lines` after their assertion; `tests/test_results.py` is gone. |
| 2 | `e2e` all-stage test omits the integration status | fixed: it asserts `integration` is `passed`. The explicit compare map stays: known limit, the pairing without a map is tested in `test_compare.py:313`. |
| 3 | `e2e` marker scans cover a fix-list glob with no fix list | known limit. Effect: the 2 scans cannot fail on a fix list. Reason: a real fix list needs a needs-fix GATE 2 round in a sandbox; `test_gate2_isolation` checks fix-list content at line 879. |
| 4 | `e2e` asset checklist with empty asset refs | fixed: the cart spec names the logo slot, and the test asserts `used_by` is the cart unit. |
| 5 | `rules` guard can stop consuming its tuple | fixed: each guard and the coverage test read 1 `RULES` table. |
| 6 | `inc` unknown-field test name | fixed: renamed `test_capability_with_an_unowned_evidence_file_refuses_before_the_stage`. |
| 7 | `inc` materializer tests skip the command suppression and streaming | fixed: rows V11-F11 and V11-F12. |

## Counts

Finding rows (46):

- fixed: 40 (all 8 high findings of W11, W11-F10, W13-F3, W13-F4, W09-F1 and W09-F9 (export parts), 23 carried rows)
- not a defect or not in H11 files: 4 (W10-F1, W09-F4, W13-F6, V13-F14)
- known limit: 1 (W11-F11), plus a known-limit part in W11-F7
- not reproduced: 0
- open: 1 (W11-F12, low, skill text owner)

Test quality items (7): 6 fixed, 1 known limit (item 3), plus a known-limit part in item 2.

## New mechanisms

- `check_candidate`: 1 streamed `git cat-file --batch` over the inherited blobs of the candidate tree. Needed for W11-F6: the copy check had only recorded digests, never the committed bytes.
- `Export.decision`, `Export.verified`, `Export.git_id`, `Export.tail`: in-memory fields only; no new file, record or format.
