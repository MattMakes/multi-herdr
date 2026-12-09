# fix-V06: second fix round of unit V06 (web observation, source maps, scenarios)

Tests are in `tests/skills/app-recreate/test_web_observe.py`. `B` is `BundleImportTest`, `H` is `HarImportTest`,
`L` is `LiveCaptureTest`, `S` is `ScenarioTest`. Each `fixed` test failed on the base commit (28 red tests, run
kept in the task transcript), except the rows marked "guard" or "test quality".

## V06 findings

| ID | Result | Evidence |
| --- | --- | --- |
| V06-F1 | fixed | `B::test_parallel_captures_keep_every_fingerprint` (2 threads read the same old document before the fix), `B::test_a_capture_is_published_only_after_the_fingerprint_commit`. `Scripts.fingerprints` holds `state.transition(t)` from the read to `authority.record`, reads with `authority.trusted`, and `write_capture` writes `capture.json` only after the commit. |
| V06-F2 | fixed | `B::test_a_capture_with_a_skipped_script_leaves_the_coverage_incomplete`, `B::test_truncated_fingerprints_and_a_broken_map_leave_the_coverage_incomplete`, `B::test_map_source_content_and_bundle_paths_are_fingerprinted`, `B::test_a_complete_capture_keeps_complete_coverage` (guard), `L::test_recorder_omissions_survive_the_transport_counter`. The merge sets `coverage.complete` false and adds 1 `omitted` row per skipped script (its path) and per other gap reason (`script_limit`, `script_source`, `anonymous_script`, `file_unreadable`, `map_budget`, `late_event`, `map_error`, truncation). `sourcesContent` is fingerprinted. Script paths go into `paths`. |
| V06-F3 | fixed | `L::test_response_headers_count_against_the_capture_budget`, `L::test_a_capture_over_the_artifact_limit_is_not_written`. Redirect, response and retire updates and route and unknown sets are charged; a row whose update does not fit gets failure `capture_budget`. The serialized artifact must be at most 64 MiB (`capture_too_large`). |
| V06-F4 | fixed | `L::test_a_tall_or_invalid_png_is_not_stored_and_fails_the_run`, `S::test_an_invalid_step_screenshot_fails_the_step_and_keeps_the_other_evidence`. The diagnostic row stays; the step or the run fails; other collectors still run. |
| V06-F5 | fixed | `L::test_an_exchange_still_open_at_cutoff_is_marked_unfinished`, `H::test_a_body_the_export_left_out_is_not_an_empty_success`. Live: `loading/unfinished`, and `body/late_event` for an uncollected body. HAR: `body/body_missing` when `content.size` > 0, `body/body_invalid` for bad base64. A 204 stays without failure. |
| V06-F6 | fixed | `L::test_a_page_load_refused_during_the_final_collection_fails_the_run`, `S::test_a_page_load_refused_during_the_last_step_evidence_fails_the_scenario`. A refusal that no step reported adds failure `{what: origin, code: origin_refused}`. The `Guard` thread is deleted; the CDP hold handler is the only responder. |
| V06-F7 | fixed | `B::test_the_map_budget_is_checked_before_each_read` (reads and bytes), `B::test_map_reads_stop_at_the_aggregate_budget_and_report_it`. The remaining budget is checked before a read and limits the read. |
| V06-F8 | fixed | `L::test_a_reload_of_the_same_url_during_the_snapshot_fails_the_step`. The observer counts main-frame `Page.frameNavigated` events; a change during the evidence gives `document/document_changed`. |
| V06-F9 | fixed | `H::test_a_redirect_joins_only_a_request_with_the_method_it_implies`, `H::test_a_redirect_without_a_follower_is_kept_and_reported`. A hop joins only 1 pending redirect whose implied method (307/308 same, 303 GET, POST after 301/302 GET) matches. Unjoined hops stay separate rows with an unknown of the new kind `redirect`. |
| V06-F10 | fixed | `H::test_malformed_link_redirect_and_map_urls_keep_the_rest_of_the_import`, `L::test_a_malformed_link_in_the_dom_keeps_the_snapshot`. `split_url`, `join_url` and `url_path` return nothing for an invalid URL; a map reference gives error `url_invalid`. |
| V06-F11 | fixed | `L::test_an_expanded_ipv6_origin_seeds_the_page`. `origin_of` compresses IPv6 like Chrome. The mock now applies the seed by the origin list, so the snapshot shows the applied value apart from `storage.seeded`. |
| V06-F12 | fixed (my part); open (cdp) | `L::test_a_loading_error_is_redacted_before_it_is_cut`, `S::test_a_browser_error_text_is_not_kept_in_the_step_message`. A step message of a `CdpError` holds only its code. Open: `cdp.py` `_remote_error`, `navigate`, `evaluate` still cut remote text before redaction (owner of cdp; NOTE sent). |
| V06-F13 | open | `web_observe.py` already refuses the shape on write. The schema validator has no `oneOf`, so the schema cannot refuse an all-null screenshot. `standin.py` must apply the same invariants on read (owner of stand-in; NOTE sent). Low. |

## First-review findings that V06 did not mark fixed

| ID | Result | Evidence |
| --- | --- | --- |
| R06-F2 | fixed | Same as V06-F6. |
| R06-F3 | fixed (my part); open (cdp) | Same as V06-F12. |
| R06-F4 | fixed | Same as V06-F3. |
| R06-F5 | fixed | Same as V06-F7. |
| R06-F6 | fixed | Same as V06-F4. |
| R06-F10 | fixed | Same as V06-F5. |
| R06-F12 | fixed | Same as V06-F11. |
| R06-F13 | fixed | Same as V06-F10. |
| R06-F17 | fixed | Same as V06-F9. |
| R06-F20 | fixed | Same as V06-F8. |
| R06-F24 | open | Same as V06-F13 (stand-in reader). |

## Test quality items of V06

| Item | Result |
| --- | --- |
| `{}` evidence fixture of the cancelled step | fixed: `S::test_contradictory_records_are_refused_at_the_write` uses complete evidence, asserts the schema accepts it, and the invariant refuses it. |
| Map read test without read checks; file walk test cannot see an early stop | fixed: `count_reads` checks every map read and its bytes; the walk test counts `_regular` calls (4 of 10). The walk now stops at the file that passes the limit. |
| DOM depth checked against the same constant | fixed: asserts `0 < depth <= 64`. |
| Seed tests check requested values only | fixed: the mock applies the seed by origin; `S::test_a_scenario_that_passes_exits_0` and the IPv6 test assert the applied value. |
| Fixed wait test timed process start | fixed: measures the time between `Debugger.enable` and the next command in the mock. |
| Refusal only in the action window | fixed: V06-F6 tests cover the step evidence and the final collection windows. |
| Missing cases | fixed: tests named in the rows above. |

## Findings of other reports that name my files

| ID | Result | Evidence or owner |
| --- | --- | --- |
| V05-F7 | fixed (my part) | `L::test_the_observed_tab_keeps_no_second_request_history`. `ObservedTab._observe` gives events only to the observer. The byte count of the CDP queue is in `cdp.py` (owner of cdp). |
| V07-F14 | not a defect in my files | `hop()` records `method` for each live and HAR hop (`L::test_a_post_redirected_to_a_get_keeps_no_post_body`). `standin.py:419` must read it (owner of stand-in; NOTE sent). |
| V12-F9 | not a defect in my files | `web sourcemap` reads no task and no secrets by design. `references/web-observation.md` must limit the statement to capture, scenario, HAR and bundle (owner of skill text; NOTE sent). |
| V13-F5 | fixed | Same as V06-F1 and V06-F2; also G08 request item 7. No G08 function is called, so the land step does not need G08 first. |
| V01-F4 | fixed (my part); owner action | `B::test_a_stored_capture_is_recorded_in_the_authority_root`. `write_capture` records `C/runs/<capture-id>/capture.json` with `authority.record` under `state.transition`, after the fingerprint merge. `cmd_curate.py` must read it with `authority.trusted(t, t.c / "runs" / <id> / "capture.json")` and check `task_id` (owner of curate). |
| V10-F5 | fixed (my part); owner action | Same test as V01-F4. The trusted `capture.json` holds `scripts[]` with `path`, `sha256`, `bytes`, `verified`, `url`. `gate2.py` must enumerate `C/runs/*/capture.json` from `authority.recorded(t)`, read each with `authority.trusted`, and check each script file against `sha256` (owner of GATE 2). |
