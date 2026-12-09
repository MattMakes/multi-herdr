# Fix report of V09 (second fix round, G09)

Branch `fleet/recreate-T116-g09-correct-the-findings-of-the-second`. Test files are in `tests/skills/app-recreate/`: `test_parallel_roles.py` (PR), `test_next_verify_audit.py` (NVA), `test_scaffold_unit.py` (SU), `test_clean_ids.py` (CI). Each named test failed before its correction, or did not exist because the function it calls did not exist.

## Findings of V09

| ID | Status | Evidence |
| --- | --- | --- |
| V09-F1 | fixed | `app_domain._record` writes each incident to `A/incidents/task` or `A/incidents/units/<unit>` and a copy to C. `halted` and `unit_incident` read both folders: a deleted C copy keeps the stop, and a C copy with no A record also stops. Shared names: `app_domain.halted`, `app_domain.unit_incident`, `app_domain.incident_folders`. PR `IncidentAuthorityTest`: `test_a_deleted_c_copy_of_a_task_incident_keeps_the_halt`, `test_a_deleted_c_copy_of_a_unit_incident_keeps_the_unit_stopped`, `test_a_c_incident_with_no_record_in_a_still_halts`. |
| V09-F2 | fixed in my part; requests sent | `spawn`, `brief` and `role_result` take `state.transition(t)` before the roles lock, so a controller publication cannot run between the 2 snapshots of a settlement. An auditor start after a GATE 1 decision in O is refused (`_not_decided`). PR `TransitionLockTest`: `test_spawn_waits_for_the_transition_lock`, `test_role_result_waits_for_the_transition_lock`, `test_an_auditor_start_after_the_gate1_decision_is_refused`. G07 and G08 hold the same lock in stand-in publish and build, handoff and contract (fix-V08.md). GATE 2 and export: requests sent to G10 and G11. |
| V09-F3 | fixed | `cmd_status._stop_state` gives `blocked` to a unit whose upstream is `failed`, `incident` or `blocked`, before its own stage. Independent units go on, and the report follows the board. PR `test_an_upstream_incident_blocks_a_reviewed_dependent_and_the_report_follows`. |
| V09-F4 | fixed | `app_roles._standin_ready` refuses a clean role of a unit whose spec replays an http seam until `K/standin/bundle.json` is published and trusted (`standin_published`). `next` holds back the writer, fix, reviewer and verify steps of that unit. The bundle is a verify input only of a replaying unit. NVA `StandinAdmissionTest`: `test_an_http_writer_waits_for_the_published_standin`, `test_an_http_seam_without_replay_needs_no_standin`. |
| V09-F5 | fixed | `cmd_status._report_bound` needs `final: true` and a build row outcome equal to the board state of each unit, in addition to the time rule. NVA `test_an_interim_report_does_not_stand_for_the_final_report`, `test_a_report_file_that_recreate_did_not_build_does_not_open_the_export`. |
| V09-F6 | fixed | `pre_gate_actions`: capabilities, web capture, curate while the list is empty, graph while the graph does not match the trusted list (`app_triage.graph_matches`), triage while the packet does not bind the current list and graph digests, then the auditor until an auditor ends `done`, then triage again or the GATE 1 step. An auditor `error` is not an audit. No pre-gate step when the manifest says approved. NVA `test_next_lists_each_step_before_gate1`, `test_a_changed_list_offers_the_graph_then_triage_again`, PR `test_gate1_not_approved_has_no_unit_steps`. |
| V09-F7 | fixed | Observer settlement runs `plan_problems`: a missing plan or a plan that `runner.parse_plan` or `runner.make_request` refuses ends the role with an error. A plan is consumed only by a `run.json` that has an authority record, the same `plan_sha256` and a status other than `launch_error`. The operator step shows `plan_sha256` and `loopback_ports`. `next` offers the observer again after an error. PR `ObserverPlanTest` (4 tests), `test_a_run_record_without_an_authority_record_does_not_consume_the_plan`, NVA `test_next_lists_the_observer_for_a_repository_with_an_entry_point`. |
| V09-F8 | fixed | `append_line` refuses a line that takes the role log over `LOG_LIMIT`. The own digests of an end line go to `A/ends/<id>.json` (`ends_path`), not to the log. An error reason is capped at `REASON_MAX`. PR `RoleLogTest`: `test_the_end_line_keeps_the_own_digests_out_of_the_role_log`, `test_an_append_over_the_read_limit_is_refused`. |
| V09-F9 | fixed | `_halted_units` catches a `TaskError` under a halt and returns the halt with an `error` field. PR `test_status_shows_the_halt_when_a_downstream_record_is_broken`. |
| V09-F10 | fixed | `status_paths` resolves only the parent folder. A claim matches the recorded or the resolved path. The status file is read with no link followed, so a symlinked status file ends the claim with an error. PR `StatusPathTest.test_a_symlinked_status_file_ends_the_claim_with_an_error`. |

## First-review findings that V09 did not mark fixed

| ID | Status | Evidence |
| --- | --- | --- |
| R09-F1 | fixed in my part; requests sent | Incident state is in A (V09-F1). The report binding is V09-F5. `next` reads each `C/runs/r-*/run.json` only through `authority.trusted`. G04 records it with `authority.record` under `state.transition`. Each path with an A record is checked by `app_domain.gate_writes` at every settlement. The orchestrator sent the request to record `C/report.*` to the owner of `app_report.py`. |
| R09-F2 | open, owner horch core | Needs per-role write roots in `horch spawn`, which has no such option. The operator decides it after this pull request. Residual risk, see below. |
| R09-F3 | fixed | The reviewer start line holds `inputs` (spec and contract digests, `review_inputs`). `review_bound` is the 1 selector: the last reviewer end must be `done`, its inputs current and its report and tree digests equal. A later reviewer error unbinds the earlier review. NVA `ReviewBindingTest`: `test_a_revised_spec_needs_a_new_review`, `test_a_later_reviewer_error_unbinds_the_earlier_review`. |
| R09-F4 | fixed | A missing authority entry of a K input (the handoff spec, the contract record, the stand-in bundle of a replaying unit) makes `fresh_record` false. An upstream verify record stays an ordering input, because the scaffold has no record while `K/out` is empty; `current_pass` checks each upstream pass. The stand-in bundle is an input only of a replaying unit. NVA `test_a_removed_input_record_makes_the_pass_stale`. |
| R09-F5 | fixed | `require_free` refuses a clean role on a unit that is a direct upstream or dependent of a running clean role (exit 14). NVA `DependencyClashTest.test_an_upstream_role_waits_while_a_dependent_reads_its_output`. A reviewed dependent with a stopped upstream is V09-F3. |
| R09-F6 | fixed in my part; request sent | `spawn` and `brief` refuse on a task or unit incident. `status` shows the halt first (V09-F9). G08 (T-115) adds `app_handoff.not_halted`, which refuses the handoff and the contract when `app_domain.halted(task)` is true (test in `test_handoff_leakage.py`). Stand-in publish (G07) does not yet refuse under `app_domain.halted(t)`. Request sent to the orchestrator for G07. |
| R09-F10 | fixed | See V09-F7. PR `test_a_changed_plan_is_not_offered`, `test_a_failed_latest_attempt_is_not_offered`, `ObserverPlanTest.test_a_run_record_of_other_plan_bytes_does_not_consume_the_plan`. |
| R09-F12 | open, owners of `domain.py` and `authority.py` | `domain.snapshot` checks a file and opens it in 2 steps, and `os.walk` hides read errors. `authority.check` protects only the last path component. Both files are outside my unit. |
| R09-F15 | fixed | `_outside_k` maps the shell-quoted K path back to K before it looks for outside paths. NVA `ApostropheTest.test_a_k_root_with_an_apostrophe_gets_a_clean_brief`. |

### Residual risk of R09-F2

1. While roles A and B run at the same time on 1 side, A can change or add a file in the write set of B. Both settle when B lists that file.
2. B's reviewer reviews the tree as it is: the review is bound to the tree digest (`review_bound`), so A's change is reviewed as B's output. Any later change makes the review stale.
3. GATE 2 records the digest of each unit file in A and runs the copied-text check on it. A change after the verify makes the record stale (`fresh_record`, `upstream_passed`).

## Findings of other reports that name my files

| ID | Status | Evidence |
| --- | --- | --- |
| V01-F1 | fixed | GATE 1 binds `graph_sha256` (G00). `app_roles.plan` refuses a graph of another list. `next` offers graph and triage again for a changed list. PR `test_the_plan_refuses_a_graph_of_another_list_without_the_gate1_binding`, NVA `test_a_changed_list_offers_the_graph_then_triage_again`. |
| V01-F3 | open, owner of `curate.py` | The cause is in `curate.py` and `state.py`. `app_roles.plan` refuses 2 build rows with 1 clean ID (CI `test_2_build_capabilities_with_1_clean_id_are_refused`). That check stays. |
| V02-F2 | fixed by G02 | `compare` pairs rows by clean ID. The `next` row keeps `recreate compare <C>/capabilities.json <dest>/capabilities.json` with no `--map`. No change in `cmd_status.py`. |
| V03-F2 | fixed | Same as V01-F1. |
| V03-F6 | fixed | Auditor admission takes `state.transition` and refuses after a GATE 1 decision. PR `test_an_auditor_start_after_the_gate1_decision_is_refused`. |
| V04-F3 | fixed | The operator step carries `plan_sha256` and `loopback_ports`. PR `ObserverPlanTest.test_the_operator_step_shows_the_ports_and_the_digest_of_the_plan`. |
| V07-F1 | fixed by G07 | Build writes no D draft after a leak. `next` offers the stand-in sanitizer only for a D draft (`standin_actions`). |
| V07-F7 | fixed | G07 removes the bundle and its record at build start. `standin_published` needs a trusted bundle, so replaying units wait. NVA `test_an_http_writer_waits_for_the_published_standin`. |
| V08-F1 | fixed by G08 | fix-V08.md. |
| V08-F2 | fixed | G08 fixes the package. `_ready_contract` refuses a generation with `refused`. |
| V08-F3 | fixed by G08 | fix-V08.md. |
| V08-F4 | fixed | `_context` checks `K/context.json` through authority for the contract writer and each unit role. NVA `test_a_changed_context_refuses_each_clean_role`. |
| V08-F5 | fixed | `_scanned` refuses a unit sanitizer without `app_scan.draft_scan_passed`, and `next` lists the scan before the sanitizer. NVA `test_a_sanitizer_needs_a_passed_scan_of_the_current_draft`. |
| V10-F1 | fixed | Same as V09-F1. |
| V10-F2 | fixed | Same as R09-F3. |
| V10-F4 | fixed | `current_pass` needs a current pass of each upstream, recursively, with no unit incident. `upstream_passed` compares only path and sha256. NVA `test_a_pass_is_current_only_while_each_upstream_pass_is_current`, `test_an_upstream_change_stops_its_dependent`. |
| V10-F8 | open, owner of `app_report.py` | `next` repeats the report step while a report row differs from the board (V09-F5). `app_report` must use the same freshness and add `gate2.BLOCKED` to `STOPPED`. Request sent. |
| R10-F18 | fixed (request of G10) | `app_roles._line_range` refuses a fix entry without exactly 2 integer line numbers with first <= second. The schema has no `maxItems`. NVA `test_a_fix_entry_needs_exactly_2_ordered_line_numbers`. |
| R10-F15 | open, owner G10 (T-117) | Request of G10: `cmd_status` must read `C/report.json` and `C/report.md` through authority and refuse a pair whose `generation` is not in the line `Generation: <id>.` of `report.md`. It needs the G10 `app_report` records, which land after this unit. The orchestrator gave the change to G10. |
| V11-F5 | fixed | Same as V10-F4. Export calls `fresh_record`. `current_pass` is a shared name for G11. |
| V12-F1 | fixed by G07 | Same as V07-F1. |
| V12-F2 | fixed in my part; G07 and G10 | The verify record of a unit holds only the replay rows of that unit (G10). `next` lists the `missing` steps and `gaps` of those rows with the close action. NVA `ReplayGapTest.test_the_verify_step_lists_each_missing_replay_step`. |
| V12-F3 | fixed | Same as V09-F6. Triage runs before the first auditor, and an auditor error is not an audit. NVA `test_next_lists_each_step_before_gate1`. |
| V12-F4 | open, owner of `references/authority.md` (T-121) | The text must state the scope of cross-task detection. I may not edit that file. |
| V12-F8 | open, owner of `SKILL.md` | Skill text. |
| V13-F1 | fixed | Same as V09-F1. |
| V13-F3 | fixed | Same as R09-F3, plus `fresh_record` for the contract record. |
| V13-F4 | fixed | Same as V10-F4. |
| V13-F8 | fixed | `next` shows each `missing` step and gap of a replay row with the close action, and does not show excluded steps. NVA `ReplayGapTest.test_the_verify_step_lists_each_missing_replay_step`. |
| V13-F9 | fixed | `next` offers `curate --edits <edits.json>` while the list is empty, graph while the graph is not current, and triage while the packet is not current. NVA `test_next_lists_a_web_capture_before_the_graph_of_a_web_task`, `test_a_changed_list_offers_the_graph_then_triage_again`. |
| V13-F10 | fixed by G02 | Same as V02-F2. |
| V13-F11 | fixed | Same as V04-F3 and V09-F7. |
| V13-F14 | fixed in my part | The staged export step takes the destination from O, and `integration-failed` offers the export again. NVA `test_a_staged_export_names_the_destination_of_the_operator`, `test_an_integration_failure_offers_the_export_again`. The tree and rollback parts are in `export.py` (G11). |

## Test quality items of V09

| Item | Result |
| --- | --- |
| PR latest-error case not isolated; consumed-plan tests seed a path only | fixed: `test_a_changed_plan_is_not_offered` and `test_a_failed_latest_attempt_is_not_offered` are separate. Run records carry `plan_sha256` and an A record. |
| NVA identical re-record; edited or removed inputs uncovered | fixed: `test_a_removed_input_record_makes_the_pass_stale`, `ReviewBindingTest`, `DependencyClashTest`, `test_a_pass_is_current_only_while_each_upstream_pass_is_current`. |
| NVA seeded report and manifest | fixed: `test_an_interim_report_does_not_stand_for_the_final_report`, `test_a_report_file_that_recreate_did_not_build_does_not_open_the_export`. |
| NVA stand-in actions filtered to the stand-in unit; auditor without its inputs | fixed: `StandinAdmissionTest` checks the writer and reviewer of the HTTP unit. `test_next_lists_each_step_before_gate1` runs triage before the auditor. |
| PR incident authority and publication in flight | fixed: `IncidentAuthorityTest`, `TransitionLockTest`. Real sandbox enforcement is R09-F2 (open, core). |
| PR replaced status path, journal limit, apostrophe | fixed: `StatusPathTest`, `RoleLogTest`, `ApostropheTest`. |
| CI scan skips symlink targets | fixed: CI `test_the_scan_reads_symlink_targets_and_folder_names`. The 3 integration tests still need a real GATE 2 sandbox; the land step runs them outside the pane sandbox. |
