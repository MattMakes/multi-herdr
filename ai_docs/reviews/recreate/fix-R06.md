# Corrections for review R06

Branch: `fleet/recreate-T64-f06-correct-the-review-findings-of-unit`. Tests are in `tests/skills/app-recreate/test_web_observe.py`. Each new test fails on the base code. 15 of these tests fail with an error on the base code, because they use the new `Output(task, declared)` API or new record fields.

| Finding | Result | Evidence |
| --- | --- | --- |
| R06-F1 high | fixed | `test_a_redirect_out_of_the_allowlist_ends_the_admitted_transaction`. An excluded hop ends the admitted transaction with its 3xx status. A response from an excluded origin is dropped. No body is fetched for it. |
| R06-F2 high | fixed | `test_a_page_load_outside_the_allowlist_is_blocked_before_it_is_sent`. `Fetch.enable` pauses each Document request before Chrome sends it. A guard thread answers `Fetch.failRequest` (BlockedByClient) for an origin outside the allowlist. The step fails with `origin_refused`, page evidence stops, later steps are cancelled, and no final screenshot runs. Not proven: real Chrome behavior. The test uses the mock CDP server. |
| R06-F3 high | fixed | `test_a_declared_secret_across_a_text_cut_is_redacted`. `TextRedaction` redacts the full text before the cut for bodies, frames, console, exceptions, DOM text and step errors. `bytes` keeps the original length. |
| R06-F4 high | fixed | `test_the_capture_budget_omits_rows_and_reports_them`, `test_a_dom_node_with_unread_children_marks_the_snapshot_truncated`. A 48 MiB capture budget and a 20000 row limit apply to every row and body. Bodies are processed 1 at a time, and only map candidates stay in memory, within `MAP_BUDGET`. `DOM.getDocument` asks for depth 64. Each omission is counted in `omitted`. Limit: 1 body can still be up to the 64 MiB CDP message cap in memory. |
| R06-F5 high | fixed | `test_unreferenced_maps_are_not_read`, `test_map_reads_stop_at_the_aggregate_budget_and_report_it`, `test_the_file_walk_stops_at_the_count_limit`. Maps are read on demand within a 64 MiB budget. The walk stops at the count limit. |
| R06-F6 high | fixed | `test_a_failed_dom_snapshot_fails_the_step_and_storage_is_still_recorded`, `test_lost_step_evidence_fails_the_step_without_cancelling_later_steps`, `test_a_failed_final_screenshot_fails_the_run_and_bodies_are_still_collected`. Each collector runs alone and records `{what, code}`. A step with lost evidence fails with `evidence_missing`. A final failure goes to `capture.failures` and fails the run. |
| R06-F7 high | fixed (this unit), open (stand-in) | `test_each_step_keeps_its_inputs_and_conditions_for_replay`. Each step of `scenario.json` keeps its redacted `inputs`. Open: `standin.py` must build replay steps from `steps[].inputs` and report an unchecked condition. The owner of `standin.py` must act; the orchestrator has the request. |
| R06-F8 medium | fixed | `test_a_post_redirected_to_a_get_keeps_no_post_body`. Each hop rebuilds method, headers and body. Each redirect entry keeps the prior method. |
| R06-F9 medium | fixed | `test_events_during_the_final_screenshot_are_collected`. The final collection drains events and collects in at most 3 rounds. Events after the last round are counted as `late_event`. |
| R06-F10 medium | fixed (this unit), open (stand-in) | `test_loading_and_body_failures_are_recorded_apart_from_success`. `Network.loadingFailed` and body errors set `failure` with stage `loading` or `body`. Open: `standin.py` must exclude a row with a `failure`. |
| R06-F11 medium | fixed | `test_a_map_the_page_did_not_request_is_a_coverage_unknown`. I chose the coverage option: an unfetched map is a `source_map` coverage unknown. The observer does not fetch maps itself. |
| R06-F12 medium | fixed | `test_an_ipv6_origin_keeps_its_brackets`. Not changed: `seeded` still records the requested seed. The storage snapshots show what the browser applied. |
| R06-F13 medium | fixed | `test_invalid_scenarios_are_refused_before_chrome` (list as action), `test_malformed_entry_fields_do_not_escape_typed_errors`, `test_a_deeply_nested_scenario_is_a_caller_mistake`, `test_an_index_map_and_a_deep_document_are_refused_as_invalid`. |
| R06-F14 medium | fixed | `test_a_path_replaced_after_the_walk_is_not_followed`. Bundle files are listed with `os.fwalk` and opened relative to the root descriptor with `O_NOFOLLOW` at each step. The regular-file check uses the open descriptor. An explicitly named input can be a symlink that the operator chose; its check and read use 1 descriptor. |
| R06-F15 medium | fixed | `test_decoder_limits_apply_before_large_allocations`, `test_source_names_are_bounded_in_aggregate`. |
| R06-F16 medium | fixed | `test_root_relative_and_protocol_relative_sources_resolve_by_url`. |
| R06-F17 medium | fixed | `test_concurrent_redirects_to_one_target_keep_every_transaction`. Ambiguous hops stay separate. |
| R06-F18 medium | fixed | `test_same_document_routes_are_reached`, `test_hash_routes_stay_distinct`. Each step location is also added to the reached routes. |
| R06-F19 medium | fixed | `test_a_url_less_script_is_attributed_to_its_context_origin`. A script with no URL and no known context is counted as `anonymous_script`. |
| R06-F20 medium | fixed | `test_a_document_change_during_the_snapshot_fails_the_step`. The DOM `documentURL` and the location before and after the storage snapshot must match, or the step records `document_changed`. |
| R06-F21 medium | fixed | `test_recorder_omissions_survive_the_transport_counter`. `dropped` counts recorder omissions and `lost` counts CDP queue loss. |
| R06-F22 medium | fixed | `test_an_empty_input_value_and_an_empty_storage_value_are_valid`, `test_invalid_scenarios_are_refused_before_chrome` (4 new combinations). |
| R06-F23 low | fixed | `test_a_bad_timeout_is_a_caller_mistake_before_chrome`. |
| R06-F24 low | fixed (write), open (read) | `test_contradictory_records_are_refused_at_the_write`. Open: the readers in `standin.py` do not check these invariants yet. |
| R13-F3 part 1 | fixed | `test_a_stored_capture_adds_its_scripts_and_map_paths_to_the_fingerprints`, `test_a_task_without_fingerprints_gets_a_recorded_file`, `test_a_changed_fingerprint_file_is_refused`. Identifiers, shingles and the new key `paths` go to `C/fingerprints.json` through `authority.record`. |
| R12-F7 (from T-59) | fixed | `test_a_web_task_refuses_origins_outside_its_allowed_origins`, `test_the_origin_check_fails_closed`. `capture` and `scenario` read `C/task.json` through `authority.check` and refuse without a record or without `web.allowed_origins`. Needs T-59 on `fleet/recreate`. |

## Test quality

- Line 478 (input outcome): the mock now accepts an input only for an existing element and records the value. `test_an_empty_input_value_and_an_empty_storage_value_are_valid` checks the value.
- Line 519 (fixed wait): `test_a_fixed_wait_takes_its_time` checks the elapsed time.
- Missing cases in the table of the report: the new tests above cover each named case except these: the seed effect in a real page, per-tab seed isolation, a scrolled-viewport screenshot, teardown failure and parallel capture isolation. These need a real Chrome.

## Counts

- fixed: 26 rows (3 rows have an open stand-in part)
- not a defect: 0
- open: 0 rows as a whole; the stand-in parts of R06-F7, R06-F10 and R06-F24 need the owner of `standin.py`
