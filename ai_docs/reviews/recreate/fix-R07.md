# fix-R07. Corrections for the stand-in backend review

Tests are in `tests/skills/app-recreate/test_standin.py`. Each new test failed before its correction. The one exception is a test defect, which is noted below.

| Finding | Status | Evidence |
| --- | --- | --- |
| R07-F1 (high) | fixed | `test_a_private_identifier_in_a_key_needs_a_handed_off_public_name`, `test_a_public_name_does_not_clear_the_same_name_in_a_value`. The exception now comes only from `public_contract` names of handed-off specs, read through `authority.check`. It applies to names in key position and path segments only. Values get no exception. |
| R07-F2 (high) | fixed | `test_script_html_and_source_map_bodies_never_enter_the_bundle`, `test_publish_refuses_a_script_body_that_the_sanitizer_added`, `test_a_har_import_of_recreate_web_replays_offline`. A script, style, HTML or source-map response is excluded with reason `source-body`, and its endpoint is unmodeled. Publish blocks such a body if the draft gets one later. |
| R07-F3 (high) | fixed | `test_a_credential_field_of_a_json_body_is_a_finding`, `test_a_json_body_that_does_not_parse_is_excluded`. The scan and the redaction re-check parse JSON bodies and check each field. A JSON-typed body that does not parse is excluded as `malformed`. |
| R07-F4 (high) | fixed | `test_a_scenario_with_no_step_is_incomplete`, `test_a_scenario_with_excluded_exchanges_is_incomplete`. Replay gives `incomplete` with the count of excluded exchanges when a scenario has no step or has exclusions. Only `passed` exits 0. |
| R07-F5 | fixed | `test_an_item_only_history_starts_from_the_first_read`, `test_a_delete_with_no_known_earlier_state_stays_static`. The initial state comes from each read before the first write of that id. A write to an id with no known earlier state keeps the resource static. |
| R07-F6 | fixed | `test_a_queried_list_replays_its_recorded_responses`. A target with a query string never enters inference and replays as a static entry. |
| R07-F7 | fixed | `test_put_and_patch_keep_their_own_status`, `test_a_failed_create_keeps_the_resource_static`. `operations.methods` holds the response of each update method. An error branch that is not a missing item, or 2 success statuses for 1 method, keeps the resource static. |
| R07-F8 | fixed | `test_a_create_that_returns_an_existing_item_is_not_a_create`, `test_a_failed_read_does_not_confirm_a_delete`, `test_a_read_after_the_next_write_does_not_confirm`. Only 404 and 410 show absence. The evidence window ends at the next write to the same id. A create of an id that exists keeps the resource static. |
| R07-F9 | fixed | `test_a_change_of_list_shape_keeps_the_resource_static`. 2 list shapes keep the resource static, and `records` checks the shape of each response. |
| R07-F10 | fixed | `test_build_refuses_a_bundle_larger_than_the_reader_limit`. Build, publish and `load_bundle` use `standin.BUNDLE_LIMIT`, which is `app_scan.MAX_ARTIFACT_BYTES` (1,000,000), the limit of `gate2.load_standin`. |
| R07-F11 | fixed | `test_the_test_command_runs_in_seatbelt_with_a_scrubbed_environment`, `test_the_test_command_is_refused_without_a_sandbox`, `test_no_sandbox_runs_with_a_scrubbed_environment_and_a_warning`. `standin test` passes a scrubbed environment (PATH, LANG, LC_ALL, TERM, a temporary HOME and TMPDIR, the stand-in URL). On macOS it wraps the command in Seatbelt with reads of C, D, A, O and credential folders denied and only the loopback port open. Inside a Seatbelt pane, where nesting fails with exit 71, it relies on the caller sandbox. On a host with no usable sandbox, or with `SKILL_INTAKE_NO_SANDBOX=1`, it refuses with exit 2 and names the reason. The option `--no-sandbox` runs the command with only the scrubbed environment and prints a WARNING. This is the orchestrator decision, and the operator can reverse it. `test_next_verify_audit.StandinTestCommandTest` now passes `--no-sandbox`. With `SKILL_INTAKE_NO_SANDBOX=1` in the child environment, 2 of its 5 tests failed with exit 2 before this change and pass after it. On a host with a sandbox, `--no-sandbox` does not remove the sandbox. The Seatbelt test is skipped, with a reason, on a host that cannot start `sandbox-exec`. |
| R07-F12 | fixed | `test_redirects_are_reported_as_unmodeled`. Each redirect hop is an unmodeled endpoint with reason `redirect` and an exclusion. A recorded 3xx exchange is excluded as `redirect`. |
| R07-F13 | fixed | `test_serve_refuses_a_stateful_route_that_cannot_answer`. `standin.schema_errors` now also returns cross-reference errors, so `load_bundle` and `gate2.load_standin` refuse a stateful endpoint with no resource route or a null operation. |
| R07-F14 | fixed | `test_a_failed_build_removes_the_earlier_draft`, `test_a_failed_publish_removes_the_earlier_bundle`, `test_a_sanitizer_of_an_earlier_draft_does_not_count`. Build removes the old draft first. Publish takes the handoff lock, records the exact bytes that the sanitizer ended on, and removes the K bundle and its authority record on any refusal or leak. |
| R07-F15 (low) | fixed | `test_json_comparison_keeps_the_type`, `test_replay_fails_on_a_changed_status_or_mime`. |
| R07-F16 (low) | fixed | `test_a_named_reset_never_takes_a_response_of_another_scenario`. |
| R07-F17 (low) | fixed | `test_the_control_namespace_is_reserved`. A recorded path under `/__standin/` is excluded as `reserved-path`. |
| R13-F3 part 2 | fixed (needs T-68 and T-70) | `PublishTest` (8 tests), `test_only_standin_publish_writes_the_clean_standin_path`. `standin build` writes `D/standin/bundle.json` only. `standin publish --task C` needs GATE 1, a done sanitizer of unit `standin` whose `draft_sha256` matches the draft (T-67), and a clean leakage scan with the fingerprints read through A. It records `K/standin/bundle.json` with `authority.record`. T-68 must change `gate2.load_standin` to read through `authority.check`. T-70 must state 2 commands that write to K in the texts. |
| R06-F10 (from T-64) | fixed | `test_an_exchange_that_did_not_complete_is_excluded`. An http row whose `failure` is not null is excluded with reason `failure`. |
| R06-F24 (from T-64) | fixed | `test_contradictory_step_and_screenshot_records_are_refused`. `standin.record_problem` refuses a passed step with an error, a cancelled step with evidence and a screenshot with both a path and an error, when `standin` reads `scenario.json` or `capture.json`. |
| R06-F7 (from T-64) | open, owner: follow-up task F14 | See the section below. |

## R06-F7: what the follow-up task F14 must change

- The scenario steps of `scenario.json` (`steps[].inputs`, on the T-64 branch) are browser actions. The stand-in replay is an HTTP replay, so it can check only a step whose condition is an HTTP exchange.
- An `assert` step with `inputs.request` and `inputs.status` maps to 1 HTTP check: the replay sends the recorded request and compares the status. Every `navigate`, `click`, `input` and `wait` step, and every assert on DOM text, a selector or storage, has no HTTP check.
- The bundle schema `standin-bundle.schema.json` needs, in each `scenarios[]` entry, a list `checks` (index, action, the HTTP check or null) next to `steps`. A step with a null check is missing coverage.
- `cmd_standin.replay_scenario` must report the unchecked steps and give `incomplete` when any step is unchecked, in the same way that it now treats excluded exchanges.
- `standin._scenario_capture` reads `scenario.json` and must carry `steps` to `make_bundle`. Today it uses the scenario only to find its capture.

## Test quality

| Item | Status | Evidence |
| --- | --- | --- |
| Schema check repeats the producer validation (old line 298) | fixed | Replaced by `test_every_stateful_endpoint_has_a_resource_route`, which checks the routes and operations directly. |
| Assertion on a path absent from the capture (old line 301) | fixed | `test_build_reports_a_leak_and_writes_nothing_to_the_clean_side` now puts a C path in a body and expects `source-path`. |
| Loopback check reads only the advertised address (old lines 333-335) | fixed | `test_server_listens_on_loopback_only` checks the bound socket address. |
| Reset compares 2 equal results, delete not asserted (old lines 354, 357) | fixed | `test_reset_restores_the_initial_state` asserts each value and the state after the delete. |
| Replay failure never asserted | fixed | `test_replay_fails_on_a_changed_status_or_mime`, the 2 `incomplete` tests. |
| WebSocket row flag, mismatched task id, symlink | fixed | Sub-test `frame`, `test_build_refuses_a_capture_of_another_task`, `test_build_refuses_a_capture_that_is_a_symlink`. The task id check is new in `_read_valid`. |
| Skipped tests | not a defect | The only skip is `test_the_test_command_runs_in_seatbelt_with_a_scrubbed_environment`, with the reason "the host cannot start sandbox-exec". |

## Notes

- The test `test_script_html_and_source_map_bodies_never_enter_the_bundle` first failed on its own defect: the word `sources` matched inside `resources`. The test now looks for the quoted key.
- Seatbelt can wrap a command in this pane, and the wrapped test command reached the loopback port.
- Not proven here: the Linux path of `standin test` and the Seatbelt profile under `bwrap` hosts. An adversarial pass on inference (random capture orders) is still useful.
