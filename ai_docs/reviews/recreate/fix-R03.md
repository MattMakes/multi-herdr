# Fix table of R03 (triage, GATE 1 and the audit log)

Branch: `fleet/recreate-T61-f03-correct-the-review-findings-of-unit`. All tests are in
`tests/skills/app-recreate/test_triage_gate1.py` (TG) or `tests/skills/app-recreate/test_triage_precision.py` (TP).
Each `fixed` test failed before the correction, except where the row says that F00 already corrected the code.

## Findings of R03

| ID | Severity | Status | Evidence |
| --- | --- | --- | --- |
| R03-F1 | high | fixed | F00 moved the decision to O and binds the packet and the capability list through A. This task makes the stop in O outrank `task.json` in C, and triage refuses when O holds a decision. Tests: TG `test_a_stop_in_the_operator_root_outranks_the_task_manifest` (red before), TG `test_triage_does_not_run_again_after_a_decision_in_the_operator_root` (red before), TG `test_a_packet_replaced_after_the_decision_is_refused` (passed on F00). Known limit (authority.md): the controller sandbox can write A. |
| R03-F2 | high | fixed | `gate1 --decision` refuses when `C/sweep/audit.jsonl` is added, changed, removed or unreadable after triage. `gate1 --check` and every build consumer refuse when the log changes after the decision: the log is frozen at the decision. Tests: TG `test_a_packet_older_than_the_audit_log_is_refused` (4 cases), TG `test_check_refuses_an_audit_log_changed_after_the_decision`. |
| R03-F3 | high | fixed | F00 compares the SHA-256 of `C/capabilities.json` with `capability_list.sha256` of the packet at the decision and at use. Test: TG `test_a_capability_edit_that_keeps_every_id_is_refused` (passed on F00; it changes a summary and a dependency and keeps every id). |
| R03-F4 | high | fixed | triage and `gate1 --decision` take `A/gate1.lock` (non-blocking, refusal when held) and load the task again inside the lock. The digest is of the exact packet bytes that `load_packet` validated (F00). O is the one authoritative decision; `task.json` is a display copy, so a stop between the 2 writes leaves a valid decision, and triage refuses to run again. The gate closes when the phase leaves `awaiting-operator` and `gate1-approved`. Tests: TG `test_a_stop_that_commits_first_wins_over_a_later_approval`, TG `test_a_held_transition_lock_refuses_triage_and_gate1`, TG `test_triage_does_not_run_again_after_a_decision_in_the_operator_root`. |
| R03-F5 | medium | fixed | The destination check adds each checkout found above the destination, and compares existing paths by `st_dev` and `st_ino`. Tests: TG `test_destination_inside_another_checkout_is_refused`, TG `test_destination_spelled_in_another_case_is_refused` (ran on this case-insensitive volume, no skip). |
| R03-F6 | medium | fixed | `gate1 --decision` refuses a packet that lists an id of `capabilities.RESERVED_IDS` (`scaffold`, `standin`); `entry-points` stays allowed. T-59 reserves the ids at generation and curation. Tests: TG `test_a_reserved_capability_id_is_refused_before_approval`, TG `test_the_entry_points_capability_is_not_reserved`. |
| R03-F7 | medium | fixed | The environment classifier splits a line into statements at `;` outside quotes, and keeps the spawn window of the line. Independent statements give a high finding to acknowledge; a flow between statements stays malicious. Tests: TP `test_independent_statements_on_1_line_are_not_a_proven_flow`, TP `test_a_flow_between_statements_on_1_line_stays_malicious`. |
| R03-F8 | medium | fixed | The packet has a `coverage` section: unread files, missing submodules, skipped files, unscanned files and the task-wide unknowns of the capability list, with `complete`. triage prints "the assessment is incomplete" on stderr. Tests: TP `test_empty_submodule_folder_is_a_coverage_gap`, TP `test_complete_coverage_is_shown_in_the_packet`, TG `test_an_oversized_file_is_listed_and_the_coverage_is_incomplete`. |
| R03-F9 | medium | fixed | The audit reader opens `sweep` with `O_DIRECTORY` and `O_NOFOLLOW`, then the log beneath it with `O_NOFOLLOW` and `O_NONBLOCK`. `app_audit.digest` uses the same reader; gate1 uses it. Tests: TG `test_a_pipe_as_the_audit_log_is_refused_at_once` (it blocked for 120 s before), TG `test_a_redirected_sweep_folder_is_refused`. `app_roles.audit_digest(t)`, which `next`, `status` and role spawn use, calls `app_audit.digest(t.c)` and returns "unreadable" on `app_audit.AuditError`. Test: TG `test_a_sweep_folder_redirected_to_an_empty_folder_is_unreadable` (red before: the old function returned no digest). |
| R03-F10 | medium | fixed | Type checks before membership tests, a refusal of a repeated key, a split on LF only, and escaped unknown key names. Tests: TG `test_container_values_get_the_line_diagnostic`, TG `test_a_repeated_key_is_refused`, TG `test_a_unicode_line_separator_inside_a_value_keeps_1_row`, TG `test_an_unknown_key_name_is_escaped_in_the_diagnostic`. |
| R03-F11 | medium | fixed | Duplicate keys are found in 1 pass. `RecursionError` is a refusal. The byte limit and the file type are checked on the descriptor that supplies the data (`O_NOFOLLOW`, `O_NONBLOCK`). Tests: TG `test_many_distinct_keys_are_checked_in_linear_time`, TG `test_a_deeply_nested_decision_is_a_refusal`, TG `test_a_decision_file_that_is_a_pipe_is_refused_at_once`. |
| R03-F12 | low | fixed | The JSON and stderr `malicious` totals add the malicious auditor findings. Test: TG `test_an_audit_only_malicious_abort_counts_the_auditor`. |
| R03-F13 | low | fixed | Each identifier pattern of `gate1-decision.schema.json` ends with `$(?!\n)`. Test: TG `test_identifier_values_with_a_final_newline_are_refused`. |

## Cross-unit findings and requests assigned to this unit

| ID | Status | Evidence |
| --- | --- | --- |
| R13-F9 | fixed with T-60 | T-60 writes a root `cycles` list of `{level, members, breaks}` for files and units. `app_triage._cycles` reads it with no change. Test: TG `test_dependency_cycles_of_files_and_units_come_from_the_graph` binds a graph.json of the T-60 shape. T-60 tests the real `graph` command that writes the root key. |
| R13-F12 | fixed | Same correction as R03-F2. Tests: TG `test_a_packet_older_than_the_audit_log_is_refused`, TG `test_check_refuses_an_audit_log_changed_after_the_decision`. |
| R01-F10 (request of T-59) | fixed | `gate1._approve` refuses a packet that lists an id of `capabilities.RESERVED_IDS`. Tests: TG `test_a_reserved_capability_id_is_refused_before_approval`, TG `test_the_entry_points_capability_is_not_reserved`. |
| task.json record (request of T-59) | fixed by T-59, tested here | T-59 changed the phase writes of triage and gate1 to `cmd_acquire.set_phase`. Test: TG `test_task_json_keeps_its_authority_record_after_triage_and_gate1` (approval and stop). |
| R13-F5 (request of T-60) | fixed | `gate1._approve` refuses a capability marked build that depends on a capability marked later or never, and names both. It reads `units.nodes` of `C/graph.json` through `authority.check`. With no graph.json, there is no check. Tests: TG `test_a_build_capability_that_depends_on_one_not_built_is_refused`, TG `test_the_unit_dependencies_are_read_through_the_authority_record`. |
| R09-F1 detail (request of T-67) | fixed | triage writes `C/sweep/app-triage.json` through `authority.record`. Tests: TG `test_the_scan_detail_is_a_trusted_file`, TG `test_a_changed_scan_detail_is_a_task_incident` (both red before). |
| R09-F1 acquire.jsonl (request of T-67) | fixed | `recreate/cmd_acquire.py` records `C/sweep/acquire.jsonl` with the bytes of each `write_findings` call, at a refusal and after a normal acquire. Tests: TG `test_a_changed_acquire_log_is_a_task_incident`, TG `test_a_refused_acquire_records_its_log` (both red before). |
| R09-F7 (request of T-67) | fixed | `gate1.decide` and `gate1 --check` compare `app_roles.audit_digest(t)` with `audit.sha256` of the packet. An approval is refused while `app_roles.workers(t)` holds a running auditor; a stop stays possible. Tests: TG `test_an_approval_while_an_auditor_runs_is_refused` (red before), TG `test_a_packet_older_than_the_audit_log_is_refused`. |

## Test quality items of R03

| Item | Status | Evidence |
| --- | --- | --- |
| Filtered `all` that passes on an empty set | fixed | TG `test_never_acceptable_threats_abort_on_malicious_intent` asserts at least 1 malicious finding, then the class set. |
| Property test keeps 1 result per file | fixed | TG `test_environment_flow_property` asserts exactly 1 SCR-04 per generated file. |
| No same-line independent statements case | fixed | R03-F7 tests. |
| Role order of 8 categories and order inside 1 category | fixed | TP `test_findings_follow_the_role_order_then_file_then_line`. |
| Per-package licence rows of the packet | fixed | TP `test_licence_and_notice_files_are_manifests_in_the_report` compares `licence.files` and `licence.notices` of the packet with the inventory. |
| Graph cycle presentation | fixed | R13-F9 row. |
| GATE 1 view of submodule coverage | fixed | R03-F8 tests. |
| Change and addition in 1 quarantine test; no removal, special file or oversized case | fixed | TG `test_each_quarantine_change_after_acquire_aborts_on_its_own` (4 cases, each asserts the exact integrity line), TG `test_an_oversized_file_is_listed_and_the_coverage_is_incomplete`. I did not add an unreadable-tree case. |
| Generated capabilities not used at the gate | fixed | TG `test_generated_capabilities_pass_gate1`. |
| No reserved id or same-id edit case | fixed | R03-F6 and R03-F3 tests. |
| Second checkout and parallel transitions | fixed | R03-F5 and R03-F4 tests. |
| `allowed_dependencies` persistence | fixed | TG `test_operator_target_language_and_dependency_policy` asserts the policy and the list in the decision. |
| Packet replacement and deeply nested decision | fixed | TG `test_a_packet_replaced_after_the_decision_is_refused`, TG `test_a_deeply_nested_decision_is_a_refusal`. |
| Audit reader cases (stale packet, audit-only counts, file type, duplicate keys, containers, Unicode separators) | fixed | R03-F2, F9, F10 and F12 tests. |
| Schema and writer agree on an incomplete contract | not a defect | The `coverage` and `cycles` tests assert the packet values against the inventory, the capability list and the graph, not only the schema. |

## Text for the last text task

For `skills/app-recreate/references/process.md`, section GATE 1:

- `triage` and `gate1 --decision` take the lock `A/gate1.lock`. When another step holds it, the command exits 2 and names the task.
- `triage` refuses when `O/gate1-decision.json` exists, also when `task.json` says otherwise.
- `C/sweep/audit.jsonl` must be a regular file in a plain `C/sweep` folder. A symlink, a FIFO or a redirected folder stops `triage` with exit 2.
- A repeated key in an audit line is a malformed line.
- The packet has a `coverage` section: `complete`, `unread`, `submodules`, `skipped`, `unscanned` and the task-wide `unknowns` of `capabilities.json`. When `complete` is false, `triage` prints "the assessment is incomplete".
- The `malicious` total of `triage` counts the scanner findings and the malicious auditor findings.
- `gate1 --decision` refuses when `C/sweep/audit.jsonl` differs from `audit.sha256` of the packet. Run `triage` again.
- `gate1 --decision` refuses a packet that lists the capability id `scaffold` or `standin`.
- `gate1 --decision` refuses a capability marked build that depends, in `units.nodes` of `C/graph.json`, on a capability marked later or never.
- A stop in `O/gate1-decision.json` closes GATE 1.
- `gate1 --decision` refuses an approval while an auditor role runs. A stop stays possible.
- `C/sweep/app-triage.json` and `C/sweep/acquire.jsonl` are trusted files with a record in A.
- A destination inside any multi-herdr checkout, also one found above the destination, or a case alias of a forbidden folder, is refused.

For `skills/app-recreate/references/authority.md`, section GATE 1, list of approval conditions:

- `C/sweep/audit.jsonl` has the SHA-256 that the packet holds in `audit.sha256`, or is absent when the packet holds null. A change to the log after the decision voids the approval.
