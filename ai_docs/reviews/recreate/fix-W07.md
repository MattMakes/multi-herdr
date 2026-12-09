# Fix W07: stand-in backend, third fix round

Commit `48cba892f` on `fleet/recreate-T162-h07-correct-the-findings-of-the-third`. Files: `standin.py`, `cmd_standin.py`, `test_standin.py`. The schema file needed no change.

Red proof: the final `test_standin.py` ran against the base `eee4bfbea`: 21 failures and 10 errors, 1 or more in each new or changed test below. On the change: 122 of 122 pass (the Seatbelt test skips in a pane).

## New findings of W07

| ID | Sev | Result | Evidence |
| --- | --- | --- | --- |
| W07-F1 | high | fixed | `IsolationTest.test_each_sandboxed_run_has_its_own_cleanup_marks`: each run creates `mark-deny` and `mark-allow` with O_EXCL in a fresh folder outside the writable `tmp` (the H04 contract of `runner.teardown`). The profile denies a read of the first and allows a read of the second. A process of another run does not deny this run's `mark-deny`, so the sweep does not select it. An unsandboxed run has no mark rules, so its sweep selects no process. `IsolationTest.test_sigterm_to_standin_test_ends_the_test_command`: SIGTERM goes through the cleanup and exits 143. On the base, the child survived the CLI. The concurrent Seatbelt run is not tested in a pane (Seatbelt does not nest). |
| W07-F2 | high | fixed | The build record in A holds `claims_sha256`: the units, capture losses, checks and step origin, method and status of each scenario. Publish refuses a draft with other claims. `EvidenceTest.test_publish_refuses_a_draft_that_changes_the_scenario_claims` (3 cases), `EvidenceTest.test_publish_accepts_a_sanitizer_change_of_wire_data`. GATE 2 reads K through `authority.trusted`, and only publish writes K, so GATE 2 needs no change. |
| W07-F3 | high | fixed | The caller-Seatbelt mode is removed. `standin test` accepts only `sandbox-exec`, or `--no-sandbox`. The refusal names the limit. `IsolationTest.test_a_caller_sandbox_is_not_trusted_as_isolation`. The code got smaller: the probes `_inside_seatbelt`, `_readable`, `_egress_denied` and `caller_problem` are deleted. |
| W07-F4 | high | not a defect | The scan exempts only `declared & approved` (`_scope_findings`). `approved` is the operator file `O/public-names.json`: the operator approves each exact spelling for the task. So no name that the operator did not approve reaches D or K. The route scope is a second, narrower filter. A contract route has no origin, so an origin scope cannot be checked against it. Tests: `test_a_private_identifier_in_a_key_needs_a_handed_off_public_name`, `test_a_public_name_clears_only_the_routes_of_its_unit`, `test_a_public_name_clears_only_the_exact_whole_name`. |
| W07-F5 | high | fixed | The form exception holds only for a request body, and only when the text matches the form encoding. Both boundaries apply it (`_unclassified`, `_carries_source`). `WallTest.test_the_form_exception_holds_only_for_a_form_encoded_request`, `WallTest.test_publish_refuses_a_response_text_that_claims_form_data`. |
| W07-F6 | high | fixed | Only `navigate`, `click`, `input` and `wait` without an exchange are `excluded`. Each other step without a check is `missing` with `not-recorded`. `ScenarioCheckTest.test_an_http_assert_is_checked_and_a_dom_assert_without_an_exchange_is_missing`, `ScenarioCheckTest.test_only_the_4_browser_actions_without_an_exchange_are_excluded`. The old test that pinned the wrong rule is corrected. |
| W07-F7 | high | fixed | `withdraw` revokes K first, then writes `pending` and removes D and C. `RebuildTest.test_a_failed_withdrawal_step_still_revokes_the_publication`. |
| W07-F8 | medium | fixed | The validator checks that a static entry's path matches its endpoint template, that scenario and endpoint ids are unique, and that each scenario and origin reference exists. `ContractTest.test_the_validator_refuses_conflicting_references` (4 cases). |
| W07-F9 | medium | fixed | `standin.parsed` rejects a repeated member, and publish and `load_bundle` decode strict UTF-8. The server and the wall use the same parser. `WallTest.test_publish_and_the_authority_reader_agree_on_valid_json`, `WallTest.test_a_json_body_with_a_repeated_member_is_malformed`. |

## Carried rows of W07

| ID | Result | Evidence |
| --- | --- | --- |
| V07-F3, R07-F1 | not a defect | Same reason as W07-F4. |
| V07-F4, R07-F2 | fixed | See W07-F5. |
| V07-F5, R07-F3 | fixed | See W07-F9. |
| V07-F6, R07-F11 | fixed | See W07-F3. |
| V07-F7, R07-F14 | fixed | See W07-F7. |
| V07-F13, R07-F13 | fixed | See W07-F8. |
| V07-F15 | fixed | See W07-F1. |
| V07-F1, F2, F8 to F12, F14, F16 to F18; R07-F4, F7, F8, F12, F15 | fixed | Fixed in round 2. The W07 report cites the tests. |

## Findings of other reports that name these files

| ID | Sev | Result | Evidence |
| --- | --- | --- | --- |
| W06-F1 | high | fixed (stand-in part) | `standin build` reads each capture and each scenario through `authority.trusted`, with the 64 MiB limit. `EvidenceTest.test_build_refuses_a_capture_or_scenario_without_its_authority_record`. The scenario record in A needs H06: `web_observe.scenario_record` must call `authority.record`. Until H06 lands, `standin build --scenario` refuses. |
| W13-F1 | high | fixed (stand-in part) | Same change as W06-F1 and W07-F2: checked reads of both inputs, and claims bound in A. |
| W06-F8 | low | fixed | `record_problem(data, kind)` calls `web_observe.INVARIANTS[kind]`. `CoverageTest.test_contradictory_step_and_screenshot_records_are_refused`, `CoverageTest.test_build_refuses_a_schema_valid_scenario_that_the_emitter_refuses`. |
| W09-F2 | high | not a defect in these files | The false incident comes from the role scope check in `app_domain.py` (H09). `K/standin/bundle.json` is not in `GATE_RECORDS`, so the scope check counts it against the writer. A NOTE asks H09 to judge `K/standin/**` by its authority record. |
| W12-F1 | high | not a defect in these files | The code maps the scenario JSON `name` to a unit, as the spec says. The fault is the instruction in `SKILL.md` (H12). A refusal of an unknown name in `standin build` would block the board's build, because `cmd_status._run_inputs` passes every run. |
| W12-F2 | high | not a defect in these files | `standin publish` refuses a different secret set and names `--secrets-file`. The missing argument is in `cmd_status.py:346` (H09) and `SKILL.md` (H12). |
| W13-F5 | medium | known limit | Effect: the board does not offer a rebuild after new scenario evidence, so GATE 2 uses the earlier bundle until a manual build. Reason: the fix is in `cmd_status.py` (H09); the stand-in files hold no board logic. |

## Test quality items

- `:1015` the repeated validator assertion is removed from the DOM-assert test.
- `:1103` the assert-row test now checks state, reason and check for each case.
- `:916` the no-step test checks the exact gaps.
- `:1368` the hidden-path test checks A and O too.
- `:1375` the caller-policy test is replaced, because the caller policy is removed.
- `:1381` SIGTERM and per-run marks have tests. Concurrent Seatbelt runs are not tested in a pane.
- `:1198` parser parity and the form request and response split have tests (W07-F9, W07-F5).
- `:1325` target mismatch, duplicate ids and unknown references have tests (W07-F8).

## Cross-unit questions of W07

- Aggregate capture size: known limit. Effect: a build with many inputs keeps all of them in memory. Reason: each input is capped at 64 MiB, and a total cap is a new rule outside the findings of this round.
- `app_domain.halted` C branch, export status of the stand-in generation: for H09 and H11.
