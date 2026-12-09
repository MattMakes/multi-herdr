# fix-V00: second fix round of unit V03 (GATE 1, triage, authority, locks)

Tests are in `tests/skills/app-recreate/`. `G` is `test_triage_gate1.py`, `A` is `test_authority.py`, `P` is
`test_triage_precision.py`. Each `fixed` test failed on the base commit `b0864557` (red run kept in the task
transcript), except the rows marked "guard".

## Shared solutions for the 11 unit tasks

- `state.transition(t)`: 1 transition lock per task, file `A/capabilities.lock`. It waits (no refusal), and
  1 thread can take it again. `state.capability_lock` is the same function, so `capabilities` and `curate`
  already hold it. `cmd_graph.locked` opens the same file, so `graph` already waits for it. Rule: take it
  before a unit lock (`A/roles.lock`, `A/handoff.lock`, export locks); never inside one.
- `authority.trusted(t, path) -> Trusted(body, doc, sha256)`: reads once through descriptors anchored at the
  side root (no symlinked parent, no symlinked leaf, size cap), checks C/D/K bytes against A, reads O without a
  record, rejects duplicate keys and non-objects. Use only the returned values.
- GATE 1 approval needs `cycles.graph` true in the packet: a trusted `C/graph.json` whose
  `capability_list_sha256` and node set match the list. The decision binds `graph_sha256` and the operator's
  `packet_sha256`.
- `gate1.require_gate1_approved` now refuses a graph that changed after the approval (exit 2) before these
  graph checks run: `export.py:227-243` (exit 5), `app_handoff.py:220-252`, `app_roles.py:256-279`,
  `gate2.py:1000-1025`. Each check stays. Its owner needs a direct test of it. With orchestrator permission,
  `test_e2e_pipeline.py` now expects exit 2 in 2 `TestIntegrity` tests, and
  `test_dependencies_come_from_the_graph` changes the graph before triage.

## V03 findings

| ID | Result | Evidence |
| --- | --- | --- |
| V03-F1 | fixed | `A::test_a_redirected_parent_folder_is_refused_before_any_read_write_or_removal`, `G::test_the_scan_detail_is_never_written_through_a_redirected_sweep_folder`, `G::test_a_redirected_sweep_folder_is_refused`. `authority.py` walks each parent with `O_DIRECTORY|O_NOFOLLOW` from the side root; triage records the scan detail only after the audit read. |
| V03-F2 | fixed | `G::test_a_missing_or_stale_graph_gives_no_cycles_and_no_approval`, `G::test_a_new_graph_after_triage_or_after_approval_is_refused`, `G::test_generated_capabilities_pass_gate1` (runs `graph`, approves, `status` exits 0). |
| V03-F3 | fixed | `G::test_an_approval_must_name_the_packet_the_operator_reviewed`, `G::test_triage_prints_the_digest_that_the_decision_names`. The digest is compared under the transition lock. |
| V03-F4 | fixed | `G::test_a_stop_needs_no_fresh_assessment`. A stop needs schema, task identity and no earlier stop. |
| V03-F5 | fixed | `G::test_gate1_does_not_certify_a_changed_task_manifest`, `G::test_triage_does_not_run_again_after_a_decision_in_the_operator_root`. `triage` and an approval load `C/task.json` through `authority.trusted`; a stop is written to O and leaves a drifted manifest unrecorded. |
| V03-F6 | fixed (gate side) | `G::test_an_auditor_start_that_wins_the_role_lock_refuses_the_approval`. An approval holds `state.transition` and then `app_roles.locked`. Open part: `app_roles` must refuse an auditor start after a GATE 1 decision (owner of `app_roles.py`). |
| V03-F7 | fixed | `G::test_a_broken_manifest_is_named_in_the_packet_and_the_diagnostic`. `coverage.manifest_errors` in the packet; triage prints the count. |
| V03-F8 | fixed | `G::test_check_refuses_a_corrupt_stored_decision`. O is read with `authority.trusted`; a stored approval needs `task_id` (this task), `decided`, `packet_sha256`, `destination_path`, `capabilities`, `dependency_policy`, `target_language`. |

## First-review findings that V03 did not mark fixed

| ID | Result | Evidence |
| --- | --- | --- |
| R03-F1 | fixed | Same as V03-F5. |
| R03-F4 | fixed (gate side) | `G::test_after_a_build_role_starts_gate1_records_only_a_stop`. After a role other than auditor or observer starts, `gate1` refuses an approval and accepts a stop. V03-F3 and V03-F6 rows cover the rest. |
| R03-F5 | fixed | `G::test_a_sparse_checkout_with_1_marker_is_a_checkout`. 1 marker is enough; a worktree still resolves to its main checkout through `.git`. A separate clone with none of the 3 markers is not detected. |
| R03-F7 | fixed | `P::test_independent_values_in_1_expression_are_not_a_proven_flow`; guard `P::test_a_value_inside_the_network_call_stays_malicious`. A flow needs the value inside the network call arguments; other cases need acknowledgement. |
| R03-F8 | fixed | Same as V03-F7. |
| R03-F9 | fixed | Same as V03-F1. |
| R03-F11 | fixed | `G::test_an_io_error_while_reading_the_decision_is_a_refusal`. |

## Test quality items of V03

| Item | Result |
| --- | --- |
| Incident test rewrote `findings` to an empty list | fixed: `G::test_a_changed_scan_detail_is_a_task_incident` changes a fact field and asserts the change. |
| Graph fixtures without capability digest; generated list never planned | fixed: `bind_graph` binds `capability_list_sha256`; `G::test_generated_capabilities_pass_gate1` runs `graph` and `status`. |
| No concurrent graph, curate, auditor or refreshed-packet test | fixed: `G::test_gate1_waits_for_the_transition_lock_and_judges_the_list_after_it`, `G::test_triage_curate_and_graph_wait_for_the_transition_lock`, `G::test_the_transition_lock_is_reentrant_in_a_thread_and_exclusive_across_threads`, the V03-F3 and V03-F6 tests. |
| Redirect test did not check that data stays inside | fixed: V03-F1 tests. |
| No post-open I/O error or corrupt O test | fixed: R03-F11 and V03-F8 tests. |
| Stop with stale evidence, changed manifest, sparse checkout, 1 expression, manifest errors | fixed: tests named above. |
| `A::test_role_ledger_and_snapshots_are_in_a` checks paths without a role sandbox | not a defect here: a worker pane runs under Seatbelt, which cannot start a second sandbox. The land step runs the sandbox tests of the roles unit. |

## Findings of other reports that name my files

| ID | Result | Evidence or owner |
| --- | --- | --- |
| V01-F1 | fixed | Same as V03-F2. |
| V01-F2 | fixed (lock); open (phase) | `curate` and `graph` now wait for the transition lock (`G::test_triage_curate_and_graph_wait_for_the_transition_lock`), and `gate1` judges the list after the wait. Open: `cmd_curate.py` and `cmd_graph.py` check the phase before the lock; their owners move the check inside `state.transition`. |
| V01-F3 | fixed (state and gate); open (curate) | `G::test_2_capabilities_with_1_clean_id_are_refused`: `state.record_clean_ids` refuses a shared clean id and GATE 1 refuses the packet. Open: `curate.py` must give a reused id its own clean id and call `state.shared_clean_ids` before it publishes. |
| V01-F9 | fixed (packet); open (list) | Packet part as V03-F7. Open: `capabilities.py:285` does not copy `manifest_errors` into the list (owner of capabilities). |
| V02-F1 | fixed | Same as V03-F2 and V01-F2. |
| V06-F1 | fixed (my part); owner action | The part in `authority.py` is the missing task lock: `state.transition` (`G::test_the_transition_lock_is_reentrant_in_a_thread_and_exclusive_across_threads`). `web_observe.py` must hold it around read, merge and commit of `C/fingerprints.json` (owner of web observation). |
| V08-F1 | fixed (my part); owner action | `gate1 --decision` now holds `state.transition` (`G::test_gate1_waits_for_the_transition_lock_and_judges_the_list_after_it`), and `authority.trusted` returns the checked decision bytes. `cmd_contract.py` must hold `state.transition` from validation to commit and bind `authority.trusted(t, gate1.decision_path(t)).sha256` (owner of contract). |
| V08-F2 | fixed (gate side); open (handoff) | Re-approval after a build role starts is refused (R03-F4 row). Open: `app_handoff.py` must bind each generation to its approval (owner of handoff). |
| V08-F9 | open | `app_scan.py` must reject duplicate keys; `authority.trusted` uses the rule that it can share (owner of scan). |
| V09-F2 | fixed (my part); owner action | The part in `authority.py:60` is the missing shared lock: `state.transition`. `authority.record` cannot take it itself, because a caller that holds `roles.lock` would then invert the lock order. Settlement and publication must hold `state.transition` (owners of `app_domain.py`, `app_roles.py`, `app_handoff.py`). |
| V09-F6 | open | `cmd_status.py` order of sweep, triage and auditor (owner of status). Medium. |
| V12-F3 | not a defect in my files; owner action | `app_triage.py:656` writes the sweep during triage, as the spec says. The defect is the order in `cmd_status.py:438` and `SKILL.md:118` (owners of status and skill text). |
| V12-F5 | fixed | Same as V03-F4. |
| V13-F2 | not a defect in my files | `app_triage.py:656` only scans the quarantine; the verification index is in `gate2.py` (owner of GATE 2). |
| V13-F9 | open | `cmd_status.py` must read `cycles.graph` of the packet and offer `graph` then `triage` (owner of status). |
| V13-F14 | open | `export.py:1217` must use the destination of O and refuse another one without operator authority (owner of export). `gate1.check_destination` is unchanged. |

## Counts

Finding rows: 31. fixed: 25 (8 of them name an owner action in a file of another unit). not a defect: 2
(V12-F3, V13-F2). open: 4 (V09-F6, V13-F9, V13-F14, V08-F9), all `medium` or a part outside my files. No
`high` finding is open in my files.
