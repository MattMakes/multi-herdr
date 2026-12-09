# fix-V07: second fix round of unit V07 (stand-in backend)

Branch `fleet/recreate-T114-g07-correct-the-findings-of-the-second`, base `57eb1496c`. Tests are in
`tests/skills/app-recreate/test_standin.py`. Class codes: `Ref` RefusalTest, `Pub` PublishTest, `Inf` InferenceTest,
`Rep` ReplayTest, `Sc` ScenarioCheckTest, `W` WallTest, `Reb` RebuildTest, `M` ModelTest, `Con` ContractTest,
`Iso` IsolationTest. Each test named in a `fixed` row failed on the base commit (64 red tests and subtests: the new test
file run against the base code in a scratch worktree), except the rows marked "test quality".

## V07 findings

| ID | Result | Evidence |
| --- | --- | --- |
| V07-F1 | fixed | `W::test_a_rejected_build_keeps_its_bytes_in_c_and_writes_no_draft`, `W::test_publish_needs_the_declared_secrets_of_the_build`. A build with a finding writes its bytes to `C/standin/rejected-bundle.json` and writes no draft. `A/standin-build.json` records the build state and the digest of the declared secrets file. Publish refuses unless the last build is `built` with the same `--secrets-file`. |
| V07-F2 | fixed | `W::test_a_complete_endpoint_path_is_scanned_as_a_source_path`, `W::test_a_mime_parameter_is_scanned`. The value scan reads every string of the whole document, including complete targets and MIME strings, with no allowance. |
| V07-F3 | fixed | `Ref::test_a_public_name_clears_only_the_routes_of_its_unit`, `Ref::test_a_public_name_clears_only_the_exact_whole_name`, `Ref::test_a_private_identifier_in_a_key_needs_a_handed_off_public_name`, `Ref::test_a_damaged_public_names_file_is_a_finding`. A public name clears a key or a path segment only in the scope of an http-route item of the same unit spec that matches the endpoint, and only when `app_scan.approved_public_names` (G08) lists the exact name. The scan is `app_scan.Scan(wall, frozenset(), public, waiting)`. A damaged `O/public-names.json` gives the G08 finding `public-names`. Values never get an allowance. |
| V07-F4 | fixed | `W::test_a_body_without_a_data_format_is_excluded`, `W::test_publish_refuses_a_body_without_a_data_format`. A body enters the bundle only when it is empty, parses as JSON and is not a source map, or is a form request body. All other bodies get the exclusion `unclassified-body` or `source-body`. Publish applies the same rule to the sanitized draft. |
| V07-F5 | fixed | `W::test_a_formatted_json_body_gets_the_structured_scan` (request and response), `W::test_publish_refuses_a_body_without_a_data_format` (broken-json). Build and publish parse JSON with the same function. Publish refuses a JSON body that does not parse. |
| V07-F6 | fixed | `Iso::test_hidden_paths_cover_the_state_base_of_the_bundle`, `Iso::test_a_caller_sandbox_must_hide_the_roots_and_deny_egress`. The Seatbelt profile hides the side folders of the state base of the bundle. A caller sandbox is accepted only when a probe cannot read those folders and cannot connect out. `--no-sandbox` stays the operator opt-out. |
| V07-F7 | fixed | `Reb::test_a_rejected_rebuild_withdraws_the_earlier_publication`, `Reb::test_a_failed_rebuild_withdraws_the_earlier_publication`, `Reb::test_a_missing_secrets_file_withdraws_the_publication`. Build holds `state.transition(t)` and the package lock. At its start it sets the build record to `pending`, removes the draft and the rejected copy, and forgets the K bundle in A. |
| V07-F8 | fixed | `Rep::test_a_capture_without_a_scenario_record_is_incomplete`, `Sc::test_capture_loss_makes_the_replay_incomplete` (dropped, lost, failures), `Sc::test_a_capture_without_a_scenario_has_no_checks`. Each scenario carries `capture` {dropped, lost, failures}. Replay reports gaps, and a gap stops a pass. |
| V07-F9 | fixed | `M::test_a_later_item_read_does_not_change_an_earlier_list`. Build replays each scenario in-process against the model. A resource with a mismatched step falls back to static replay. |
| V07-F10 | fixed | `M::test_a_static_write_falls_back_for_its_resource`. Same in-process check. |
| V07-F11 | fixed | `M::test_different_missing_outcomes_fall_back`, `M::test_changing_envelope_metadata_falls_back`, `Inf::test_put_and_patch_keep_their_own_status`. Same in-process check. |
| V07-F12 | fixed | `M::test_an_update_that_changes_nothing_stays_static`. An update confirms only when the later read differs from the prior record. |
| V07-F13 | fixed | `Con::test_a_resource_that_cannot_answer_its_routes_fails_the_schema` (no-envelope, wrong-respond), `Con::test_a_static_entry_must_name_its_endpoint`. `schema_errors` checks the conditional operation fields and the static and scenario references. Serve and publish both use it. |
| V07-F14 | fixed | `Con::test_a_redirect_hop_keeps_its_own_method`. Each hop uses its recorded method. A hop without a method gets the method `UNKNOWN`. |
| V07-F15 | fixed | `Iso::test_a_timed_out_test_command_leaves_no_child`. The test command starts in a new session. On a timeout or an interrupt, `runner.teardown` kills and reaps the process group. |
| V07-F16 | fixed | `M::test_a_queried_variant_of_a_stateful_endpoint_counts_its_static_replays`. An endpoint carries the optional count `static_replays`. |
| V07-F17 | fixed | `Con::test_text_compares_by_bytes_and_charset`. JSON comparison applies only to a JSON MIME. Other bodies compare by bytes. The base type and the charset must match. |
| V07-F18 | fixed | `Con::test_replay_refuses_a_bundle_with_no_scenario`. Standalone replay exits 2 on 0 scenarios. |

## First-review findings that V07 did not mark fixed

| ID | Result | Evidence |
| --- | --- | --- |
| R07-F1 | fixed | Same as V07-F3. |
| R07-F2 | fixed | Same as V07-F4. |
| R07-F3 | fixed | Same as V07-F5. |
| R07-F4 | fixed | Same as V07-F8 and V07-F18. |
| R07-F7 | fixed | Same as V07-F11. |
| R07-F8 | fixed | Same as V07-F12. Test quality: `M::test_a_failed_read_is_no_view_and_the_window_ends_at_the_next_write` tests the failed-read predicate and the window directly. `Inf::test_a_failed_read_does_not_confirm_a_delete` and `Inf::test_a_read_after_the_next_write_does_not_confirm` now use a later read that confirms the write without the window. |
| R07-F11 | fixed | Same as V07-F6. |
| R07-F12 | fixed | Same as V07-F14. |
| R07-F13 | fixed | Same as V07-F13. |
| R07-F14 | fixed | Same as V07-F7. |
| R07-F15 | fixed | Same as V07-F17. |

## Findings of other units in the stand-in files

| ID | Result | Evidence |
| --- | --- | --- |
| V06-F3 | not a defect (stand-in part) | The stand-in reader refuses a capture over `CAPTURE_LIMIT` (64 MiB, `standin.py:22`) before it parses it, so a large capture cannot exhaust the stand-in. The recorder budget is in `web_observe.py` (G06, fixed there). |
| V06-F5 | fixed (stand-in part) | `W::test_a_response_with_no_recorded_body_is_excluded`. A response with no body and no failure, other than 204 or 205, gets the exclusion `no-body`. |
| V06-F13 | fixed | `Con::test_a_reader_refuses_records_that_the_emitter_refuses`. The reader refuses a passed step with null evidence, an all-null screenshot, and a screenshot with both a file and an error. |
| V12-F1 | fixed | Same as V07-F1. |
| V12-F2 | fixed (stand-in part) | `Sc::test_a_scenario_names_the_unit_of_its_capability`, `Sc::test_a_capture_without_a_scenario_has_no_checks`, `Rep::test_a_capture_without_a_scenario_record_is_incomplete`. Each scenario names its units (clean ids). A capture without a scenario record never passes. GATE 2 must select the scenarios of the unit (G10, NOTE sent with the field names). |
| V12-F6 | open | Standalone `standin test` on Linux has no isolation backend. It refuses without `--no-sandbox`, so it fails closed. The Linux server path of GATE 2 and the doc limitation belong to the owner of `gate2.py` and `web-observation.md`. |
| V12-F8 | open | The command text in `skills/app-recreate/SKILL.md` and `web-observation.md` belongs to the owner of the skill text. The parser behavior in `cmd_standin.py` is correct: it requires `--task` and at least 1 input. |
| V13-F6 | fixed (stand-in part) | `W::test_a_complete_endpoint_path_is_scanned_as_a_source_path`, `W::test_a_mime_parameter_is_scanned`, `Con::test_an_endpoint_reason_is_a_known_code`. The value scan reads the whole document. The endpoint `reason` is an enum. Units hold clean ids only. Wall rules for C capability ids belong to `app_scan.py`. |
| V13-F8 | fixed (stand-in part) | `Sc::test_an_http_assert_is_checked_and_a_dom_assert_is_excluded`, `Sc::test_a_missing_step_stops_a_pass_and_an_excluded_step_does_not`, `Sc::test_a_step_whose_exchange_the_wall_removes_is_excluded`, `Sc::test_a_browser_action_with_a_replayed_exchange_is_checked`. Each step gets 1 check row with the state `checked`, `excluded` or `missing`. Only a missing step or a capture gap stops a pass. The binding of a unit to its scenarios in GATE 2 belongs to G10. |
| R08-F4 (G08 request) | fixed | Same as V07-F3. Exact whole names only. |
| R09-F6 (G09 request, stand-in part) | fixed | `Pub::test_publish_refuses_after_a_task_incident`. Publish refuses inside `state.transition(t)` when `app_domain.halted(t)` is true, and the refusal forgets the earlier K bundle. Red evidence: with a non-halting incident file the same test publishes with exit code 0. |
| V09-F2 (G09 request) | fixed | Build and publish hold `state.transition(t)` from the checks to the commit, before the package lock. |

## Test quality items of V07

| Item | Result | Evidence |
| --- | --- | --- |
| `:723`, `:730` | fixed | See R07-F8. |
| `:842`, `:844` | fixed | The replay tests assert the step count. `Rep::test_a_scenario_with_no_step_is_incomplete` has no exclusion. |
| `:548` | open (known limit) | The writer test reads the syntax of the source. It cannot see a write through an alias. A complete proof needs a runtime trace of file writes. |
| `:762` | fixed | See V07-F6 and V07-F15. |

## Edit outside the own files

- `tests/skills/app-recreate/test_gate2_isolation.py`: only the fixtures `BUNDLE` and `GAP_SCENARIO` get the new fields `units`, `capture`, and `state` and `reason` on each check row (orchestrator approval). G10 edits the same file. Keep both sides at the land.
