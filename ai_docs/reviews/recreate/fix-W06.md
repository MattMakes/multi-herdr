# Fix table for W06: web observation, source maps and scenarios

Branch `fleet/recreate-T161-h06-correct-the-findings-of-the-third`. Test names are in `tests/skills/app-recreate/test_web_observe.py`. Each test named in a `fixed` row failed on the base `58bbf6640` and passes on the branch, except where the row says otherwise.

## Findings of the third review

| ID | Severity | Result | Evidence |
| --- | --- | --- | --- |
| W06-F1 | high (inferred) | fixed (producer part) | `scenario_record` writes `runs/<id>/scenario.json` with `authority.record` under `state.transition`, as `write_capture` does for `capture.json`. Test: `ScenarioTest.test_a_scenario_is_recorded_in_the_authority_root` (red: no record in A). The reader part (stand-in reads both files through `authority.trusted` and checks the scenario-to-capture association) is in `standin.py`, owner H07, which asked for this change. GATE 2 provenance is with H07 and H10. |
| W06-F2 | high (verified) | fixed | 3 gaps now reach the A-backed coverage: (1) a HAR script whose body is missing or invalid is a coverage omission with its `body_missing` or `body_invalid` reason, test `HarImportTest.test_a_script_the_export_left_without_its_body_leaves_the_coverage_incomplete`; (2) a map with status `error` and `url_invalid` is a map error, test `BundleImportTest.test_an_invalid_map_url_leaves_the_coverage_incomplete`; (3) `lost` above 0 is the omission `events_lost`, test `LiveCaptureTest.test_events_the_client_queue_dropped_fail_the_capture`. A map with status `unavailable` stays outside the wall gaps: see the row "unavailable map". |
| W06-F3 | high (verified) | fixed | `_prints_body` serializes the merged record and refuses with `fingerprints_too_large` when it is over `authority.MAX_BYTES`. The refusal comes before both writes, so the last trusted record stays and no capture is published. Test: `BundleImportTest.test_a_merged_fingerprint_record_over_the_read_limit_keeps_the_last_trusted_record`. Known limit: a task whose fingerprints pass 256 MiB cannot add a capture; the message names the limit. |
| W06-F4 | high (verified) | fixed | `sourcemap._source` applies 1 text rule to each source name and each `sourcesContent` string: encode with `surrogatepass`, decode with `replace`. This is the rule that the compiled script text already uses. Test: `BundleImportTest.test_a_lone_surrogate_in_map_content_keeps_the_import` (red: exit 1 with `UnicodeEncodeError`). |
| W06-F5 | medium (verified) | fixed | `_judged` checks the refusal again after the step evidence, so the next action does not run. `Session.loss` fails a step whose interval lost events (`events_lost`, which does not cancel later steps, like `evidence_missing`). `passed` requires `lost == 0`, so loss during the final collection fails the capture. Tests: `ScenarioTest.test_a_page_load_refused_during_step_evidence_stops_the_next_action`, `LiveCaptureTest.test_events_the_client_queue_dropped_fail_the_capture`. Changed test: `test_a_page_load_refused_during_the_last_step_evidence_fails_the_scenario` now expects the refusal on the step, not in `failures`; the scenario still fails. |
| W06-F6 | medium (verified) | fixed | When a later HAR request has the URL and method of a request that took a redirect, the import separates both: the redirect row is kept, the follower loses the hop, and a `redirect` unknown is recorded. Test: `HarImportTest.test_two_requests_a_redirect_could_lead_to_are_kept_apart_and_reported`. Limit: a later reload of the same URL also separates a correct chain; the result is an unknown, not a wrong chain. |
| W06-F7 | medium (verified) | fixed | `_route_size` charges each route at the JSON size of its route string plus its unknown row. Test: `HarImportTest.test_discovered_routes_are_charged_at_their_full_written_size` (red: 13249 bytes written for a 9000 byte budget). |
| W06-F8 | low (verified) | fixed, owner H07 (`standin.py`) | `standin.record_problem(data, kind)` calls `web_observe.INVARIANTS[kind](data)`, so the reader and the writer use 1 checker. `web_observe.INVARIANTS` keeps its name and its 2 keys `scenario` and `web-capture`. |
| W06-F9 | low (verified) | fixed | `check_scenario` uses `NAME.fullmatch`. Test: `ScenarioTest.test_a_name_with_a_final_newline_is_refused_before_chrome` (red: Chrome connection and capture file). |

## Findings of other reports that name my files

| ID | Severity | Result | Evidence |
| --- | --- | --- | --- |
| W10-F2 | high | fixed (producer part) | Each decoded `sourcesContent` is stored on C as `runs/<capture_id>/scripts/<sha256>.src` and listed in the capture record (in A) as `scripts[].originals[]` with `name`, `path`, `sha256`, `bytes`, `verified`. The folder `scripts/` keeps the Read deny of `app-recreator`. Test: `BundleImportTest.test_map_originals_are_stored_on_c_so_every_fingerprint_has_a_readable_reference`: every trusted shingle is in the stored script or original files. The reader part is `gate2._capture_rows`, owner H10; I sent the field names to H10 and the orchestrator. |
| W05-F3 | (W05 report) | fixed (my part) | `ObservedTab.start` calls `refuse_open_popups()` of H05 after `_open()`. Test: `ScenarioTest.test_a_chrome_that_lets_a_page_open_a_popup_is_refused_before_navigation`. |
| W05 question 1 with W06-F5 | medium | fixed | `Session.pump` reads `blocked` from `tab.recording()`. A blocked count above 0 is a refusal when the event that names it was dropped. Test: `ScenarioTest.test_a_refusal_is_counted_when_the_event_queue_drops_its_event`. Needs the H05 branch, which my branch is rebased on. |
| W13-F1 | high | fixed (producer part) | Same correction as W06-F1. |
| W13-F2 | high | fixed (producer part) | Same correction as W10-F2. A map with status `unavailable` is not a wall gap: see the next table. |

## Other decisions

| Item | Result | Evidence |
| --- | --- | --- |
| Unavailable map (W06-F2 rest, W13-F2 rest) | not a defect | An unavailable map gives no original text to C and no fingerprint, so GATE 2 has nothing to match and the clean side cannot have seen its content. Live capture records it as a `source_map` unknown. |
| Lone surrogate in a HAR URL | known limit | Effect: `cdp.Allowlist.allows` refuses such a URL, so the entry is counted in `excluded` and the coverage stays complete. Reason: the allowlist is in `cdp.py` (not my file) and fails closed; the content never enters C. |
| Same-pattern search | done | Screenshots are written to C without an A record; no gate reads them (analyst evidence only). Script and original files are bound by their digests in the A-recorded capture. Source names now use the W06-F4 text rule. |

## Second-review rows

| ID | Result | Evidence |
| --- | --- | --- |
| V06-F1, V06-F4, V06-F5, V06-F7, V06-F10, V06-F11, V06-F12 | fixed (third review) | No change. |
| V06-F2 | fixed | W06-F2. |
| V06-F3, R06-F4 | fixed | W06-F7. Unknown rows were already charged at their JSON size in `Recorder.unknown`. |
| V06-F6, V06-F8, R06-F2, R06-F20 | fixed | W06-F5. |
| V06-F9, R06-F17 | fixed | W06-F6. |
| V06-F13, R06-F24 | fixed, owner H07 | W06-F8. |
| R06-F3, R06-F5, R06-F6, R06-F10, R06-F12, R06-F13 | fixed (third review) | No change. |

## Test quality

| Item | Result |
| --- | --- |
| Reload regression asserts only exit 1 | fixed: `test_a_reload_of_the_same_url_during_the_snapshot_fails_the_step` also asserts `evidence_missing` with `{"what": "document", "code": "document_changed"}`. |
| Redirect test uses a different method | fixed: new same-method test (W06-F6). |
| Header budget loop can skip its assertion | fixed: `test_response_headers_count_against_the_capture_budget` asserts that at least 1 padded row has the `capture_budget` mark. |
| Missing script body, dropped events, trailing-newline name | fixed: new tests above. |
| Map-read wrapper, seed mock, screenshot fixture | known limit: each covers its fixture boundary; a change needs a new mock layer, which the round rule does not allow. |
| Multiple captures over the global read limit | fixed: W06-F3 test. |
