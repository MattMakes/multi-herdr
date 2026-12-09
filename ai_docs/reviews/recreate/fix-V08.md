# Fix report of V08 (second fix round, G08)

Branch `fleet/recreate-T115-g08-correct-the-findings-of-the-second`. All tests are in
`tests/skills/app-recreate/test_handoff_leakage.py`. Each new test failed before its correction,
except where the row says otherwise.

## Findings of V08

| ID | Status | Evidence |
| --- | --- | --- |
| V08-F1 | fixed | `cmd_contract.run` and `app_handoff.handoff` hold `state.transition(t)` before `handoff.lock`. The contract record stores the digests of the package, context and decision that the validation read (`app_handoff.current`). Tests: `test_contract_holds_the_transition_lock_while_it_validates`, `test_contract_record_names_the_decision_it_checked`, `test_handoff_holds_the_transition_lock`, `test_package_names_the_decision_that_handoff_checked`. |
| V08-F2 | fixed | The package records `decision_sha256` and `context_sha256`. A handoff under a new approval keeps only items whose unit, dependencies and wave match the new plan, and removes the spec of each other item. `generation` refuses a package of another decision. Tests: `test_reapproval_drops_a_unit_that_is_no_longer_built`, `test_reapproval_keeps_a_unit_whose_plan_is_unchanged`, `test_new_language_needs_a_new_handoff`. |
| V08-F3 | fixed | `app_scan._scan_json` validates a spec-shaped document against `app-unit-spec`. An invalid document gets a `schema` block and the generic key-and-value scan. Tests: `test_a_spec_shaped_draft_with_an_unknown_key_is_blocked`, `test_a_spec_shaped_draft_with_a_wrong_field_type_is_blocked`. |
| V08-F4 | fixed in this unit; 1 request sent | `generation` checks `K/context.json` through `authority.trusted` and binds it to the package. `app_roles.contract_state` uses `generation`, so the unit writer admission refuses a changed or missing context. Test: `test_changed_or_missing_context_stops_writer_admission`. The contract writer admission (`app_roles._ready_contract`) does not call `generation`. Request sent to the orchestrator for the owner of `app_roles.py`. |
| V08-F5 | open | The check `app_scan.draft_scan_passed` exists. Its use at sanitizer admission (`app_roles.py`) and at the retry suggestion (`cmd_status._sanitize_again`) is in other units. Request sent to the orchestrator. |
| V08-F6 | fixed | `app_handoff._assets` reads `C/asset-manifest.json` through `authority.trusted` always, and refuses a missing file or an invalid `assets` list. Tests: `test_missing_asset_manifest_is_refused`, `test_malformed_asset_manifest_is_refused`, `test_app_without_assets_crosses_with_no_slots`. |
| V08-F7 | fixed | `cmd_contract._namespaces` refuses a repeated type name across `shared_types` and `interfaces`, a repeated seam id, field, operation or input name. Test: `test_contract_names_are_unique_in_their_namespace` (7 cases). |
| V08-F8 | fixed | `app_handoff._wrong_operands` checks the value of `length` (integer 0 or more), `gte` and `lte` (number), and `type` (JSON type name). The schema validator has no conditional keywords, so the rule is in code. Tests: `test_an_operand_that_its_op_cannot_use_is_rejected` (8 cases), `test_an_operand_of_the_right_type_crosses` (5 cases). The test was written after the code. Its red state was shown by removing the check for 1 run: 8 of 8 subtests failed. |
| V08-F9 | fixed | `app_scan.parse_json` refuses a repeated object key, for scan and for handoff. Test: `test_a_duplicate_member_fails_scan_and_handoff`. |
| V08-F10 | fixed | `app-contract.schema.json` gives `schema_version` the type `integer`. Test: case `boolean-schema-version` of `test_contract_refusals`. |

## First-review findings that V08 did not mark fixed

| ID | Status | Evidence |
| --- | --- | --- |
| R08-F3 | fixed | Same correction as V08-F1. |
| R08-F4 | fixed | A `public_contract` name is exempt only when the operator lists the exact whole name in `O/public-names.json` (`{"public_names": [...]}`, 1 to 500 unique strings of 1 to 200 characters). The file is read through `authority.trusted`, with no link followed. A damaged file is a `public-names` block, not an empty list. Provenance checks stay mandatory. `cmd_contract` uses the same rule. Tests: `test_an_operator_approved_public_name_may_appear_in_payload_and_prose`, `test_a_declared_public_name_without_approval_is_blocked`, `test_approval_is_for_the_exact_whole_name`, `test_a_damaged_public_names_file_is_a_refusal`, `test_a_linked_public_names_file_is_a_refusal`, `test_contract_exempts_only_an_approved_public_name`, `test_public_contract_names_do_not_exempt_parts_or_provenance`. |
| R08-F6 | fixed | The path run pattern adds each punctuation character of the inventoried paths. A window is also tested with its edge punctuation removed. Paths have no component limit. A top-level name without an extension is in the wall when it is code-shaped. Cases of `test_prose_leaks_are_blocked_and_quarantined`: `apostrophe-path`, `quoted-apostrophe-path`, `quoted-path`, `extensionless-top-name`, `deep-path`. `Makefile` in the inventory and in the spec text stays allowed. |
| R08-F8 | fixed | `publish` builds the context first, refuses a target that is not a plain file before any write, and restores the previous spec, context and package bytes when a write fails. Readers that need a consistent pair take `state.transition` (request for `gate2.py`). Tests: `test_a_folder_at_the_context_path_publishes_nothing`, `test_a_write_failure_restores_the_previous_set`, `test_context_rejection_keeps_the_previous_set` (now checks the reason and the spec bytes). |
| R08-F13 | fixed in this unit; 1 request sent | The record binds the generation that the validation used (V08-F1). `export._contract` does not check the generation. Request sent for `export.py`. |
| R08-F15 | fixed | Same correction as V08-F3. |
| R08-F16 | fixed | `decoded_forms` applies URL, HTML and Base64 decoding in up to 3 composed rounds, with 1 byte budget and no repeated form. Cases: `percent-encoded-entity-fence`, `base64-of-percent-identifier`. `test_scan_time_grows_linearly_with_the_input` times the encoded shape. |

## Findings of other reports that name files of this unit

| ID | Status | Evidence |
| --- | --- | --- |
| V03-F2 | fixed | `app_handoff._current_graph` reads `C/capabilities.json` and `C/graph.json` once each through `authority.trusted`, under `state.transition`. The test decisions carry `graph_sha256`. Tests: `test_handoff_checks_the_graph_of_the_current_list` (direct test of the own check), `test_graph_of_another_capability_list_is_refused` (the GATE 1 binding), `test_changed_graph_is_refused`. |
| V06-F2 | not a defect in this unit | `app_scan.coverage_problem` refuses any coverage that is not complete (`test_incomplete_fingerprint_coverage_is_refused`). The defect is that `web_observe.py` does not write the gaps into that record. Request sent for `web_observe.py`. |
| V09-F2 | fixed | `handoff` holds `state.transition` from the first check to the last write. Test: `test_handoff_holds_the_transition_lock`. |
| V09-F9 | fixed in this unit; 1 request sent | `generation` returns a `refused` key and does not raise. Test: `test_generation_of_a_tampered_package_is_a_refusal_not_an_error`. The halt order in `cmd_status.py` is another unit. |
| V10-F2 | not a defect in this unit | Each package item records the `sha256` of its spec (`test_package_records_the_sha256_of_each_spec`), and a changed spec gives a new package digest. The defect is that `gate2.py` binds the review to the spec id only. Request sent for `gate2.py`. |
| V10-F3 | fixed in this unit; 1 request sent | Publication is under `state.transition` and restores on failure. `gate2.py` must read the package and the spec under the same lock. Request sent. |
| V13-F3 | fixed in this unit; 2 requests sent | The part in this unit: `app_handoff.generation` binds the package, context and decision, and the contract record stores it (V08-F1, V08-F2 tests). The rest is in `gate2.py` and `export.py`. Requests sent. |
| R09-F6 | fixed | `app_handoff.approval` refuses a task where `app_domain.halted` is true. `handoff` and `contract` call it inside `state.transition`, before any write to K. Test: `test_a_halted_task_publishes_nothing`. |
| V13-F5 | not a defect in this unit | Same evidence as V06-F2. |
| V13-F6 | fixed in this unit; 1 request sent | The wall names now hold each code-shaped capability id of `C/capabilities.json` and each code-shaped folder name of the inventory. Cases: `capability-id`, `source-folder-name`. The stand-in part is in `standin.py`. Request sent for G07. |

## Test quality items of V08

- Context absence test: unchanged, the new admission test covers the context.
- Previous-set test: it now checks the reason `context would leak` and the bytes of the spec, context and package.
- Public-name success case: it now needs an operator approval.
- Duplicate members and spec-shaped invalid JSON: new tests.
- Fleet cases that seed the ledger: open. The digest that `role-result` writes is in `app_roles.py`.
- Generation test: it now compares with digests computed from the files, not with the helper.
- Timing test: it now times 3 shapes.
- Replay test: not a defect in this unit. The runtime use of `replay` is in `standin.py`.

## Counts

27 rows:

- fixed: 23 (6 of them with the rest of the work requested from another unit)
- not a defect in this unit: 3 (V06-F2, V13-F5, V10-F2)
- open: 1 (V08-F5, medium, the work is in `app_roles.py` and `cmd_status.py`)
