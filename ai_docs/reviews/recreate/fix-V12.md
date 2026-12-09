# fix-V12: second fix round of unit V12 (skill text, role files, teammates, roster tests, decision records, docs)

Task T-119 (G12). Branch `fleet/recreate-T119-g12-correct-the-findings-of-the-second`. Test codes: `SC` is
`crates/horch-core/tests/skills_catalog.rs`, `IR` is `crates/horch-core/tests/intake_roster.rs`, `SP` is
`tests/skills/app-recreate/test_schema_patterns.py`. The code findings of this report were corrected by the other
units of this round. This unit corrected the text, which must agree with that code, and added tests that tie the text
to the code. Each `SC` test marked "red" failed on the base `5eaaa951e` with the old skill text (run kept in the task
transcript). A "guard" test passed on the base, because the base was already correct.

## Changes that other units and the skill text must know

- The skill text now describes: triage before the auditor; `packet_sha256` in the GATE 1 decision; a stop without a
  current packet; incidents in `A`; the sanitizer scan admission; `O/public-names.json` and `O/toolchains.json`
  (operator files); the result lines of `RECREATE_RESULTS`; the 7th check `standin-replay`; scenario `units`; the
  stand-in build that writes no draft on a leak; the trusted Chrome installs; `observe-run` without the install tree.
- Every pattern in `skills/app-recreate/schemas/` that ended with `$` now ends with `$(?!\n)` (71 patterns, 17 files).
  `changed_files` of `unit-report` and `file` of `unit-fixes` also refuse a newline inside a path segment.
- `SC::each_recreate_command_with_flags_in_the_skill_text_names_its_task` fails when a command span with a flag
  omits `--task`. A new command that needs a task must be added to `TASK_COMMANDS` of that test.
- `SC` tests read constants from the bundled Python (`RESULTS_ENV`, the GATE 2 check names, `out_prefix`, the replay
  predicate, the sourcemap parser). A change of those constants fails the test until the skill text agrees.

## V12 findings

| ID | Severity | Result | Evidence |
| --- | --- | --- | --- |
| V12-F1 | high | fixed | Code G07: `W::test_a_rejected_build_keeps_its_bytes_in_c_and_writes_no_draft`. Text: `web-observation.md` (build writes no draft on a leak, rejected bytes in `C/standin/rejected-bundle.json`), `threat-model.md`, ADR 0205, spec section 7. |
| V12-F2 | high | fixed | Code G07: `Sc::test_a_scenario_names_the_unit_of_its_capability`, `Rep::test_a_capture_without_a_scenario_record_is_incomplete`. Code G10: `Rpl::test_incomplete_scenario_of_another_unit_does_not_stop_this_unit`, `Rpl::test_bundle_without_scenarios_does_not_pass_the_replay`. Text: `SKILL.md` Observation, `process.md` "Stand-in replay", `web-observation.md` (units, checks, excluded browser steps, gaps), ADR 0203, spec sections 7 and 8. |
| V12-F3 | high | fixed | Code G09: NVA `test_next_lists_each_step_before_gate1`. Text: `SKILL.md` steps 3 and 4 (triage, then the auditor, an auditor error is not an audit, then triage again), `roles/auditor.md` (G13). Test: `SC::the_pipeline_runs_triage_before_the_auditor` (red). |
| V12-F4 | medium | fixed (scope statement); grant part open | `references/authority.md` "Known limits" and ADR 0206 state the 3 cases of cross-task detection: a recorded file is refused at the next gate or `role-result`; an unrecorded file is found only between the start and the end of a role of that task; a write before any role of that task is not found. Per-task write roots need `horch spawn` (same as R09-F2, open, owner horch core, operator decision). Prose: no test. |
| V12-F5 | medium | fixed | Code G00: `G::test_a_stop_needs_no_fresh_assessment`. Text: `process.md` gate1 section (a stop needs no current packet; the refusals apply to an approval; a recorded stop is final). |
| V12-F6 | medium | fixed | GATE 2 serves the stand-in inside `bwrap` on Linux (G10 `Lin::test_bwrap_run_serves_the_stand_in_inside_its_network_namespace`). Text: the Linux limit of `standin test` is in `process.md` (G13) and `web-observation.md`; a reviewer who cannot run a command does not report a pass (`roles/reviewer.md`). Standalone `standin test` on Linux refuses without `--no-sandbox` (fails closed, G07). |
| V12-F7 | medium | fixed | `process.md`: the waiting condition is correct, the check table has the 7th check `standin-replay`, and the scaffold command starts in `K/out/`. Test: `SC::the_process_reference_lists_every_gate_2_check` (red), which reads the check names from `gate2.py`. |
| V12-F8 | low | fixed | `SKILL.md` stand-in steps have `--task C` and the inputs, and tell the controller to run the entry from `next`. `web-observation.md` marks `--capture` or `--scenario` as required. Tests: `SC::the_stand_in_steps_of_the_skill_give_the_parser_its_required_arguments` (red), `SC::each_recreate_command_with_flags_in_the_skill_text_names_its_task` (red). |
| V12-F9 | low | fixed | `web-observation.md` limits the task and `--secrets-file` statements to capture, scenario, HAR and bundle. Test: `SC::the_web_reference_gives_the_sourcemap_command_no_task_and_no_secrets` (red), which reads the sourcemap parser of `cmd_web.py`. |
| V12-F10 | low | fixed | G13 restored the "Functions" section of `references/authority.md` (commit `8ec23ebed`): `record`, `check`, `trusted`, `recorded`, the refusal conditions and the 3 rules for a step. Prose: no test. |

## First-review findings that V12 did not mark fixed

| ID | V12 status | Result | Evidence |
| --- | --- | --- | --- |
| R12-F3 | partly fixed | open, owner G14 | `app_handoff._not_sanitized` checks the sanitizer only in fleet mode. Plain mode has no role ledger, so no record approves the current draft bytes. The orchestrator decided the design: `O/<task>/draft-approvals.json` with `{"approved": [{"unit", "sha256"}]}`, read with the rules of `O/public-names.json`. Task G14 (ticket `fix2/G14.md`) makes the change after this task lands. No change to `app_handoff.py` here. |
| R12-F4 | partly fixed | fixed | G07 and G08: a public name is exempt only as the exact whole name in `O/public-names.json`, and in the stand-in only for an endpoint of a matching `http-route` item. Tests: `Ref::test_a_public_name_clears_only_the_exact_whole_name`, `Ref::test_a_public_name_clears_only_the_routes_of_its_unit`, `test_approval_is_for_the_exact_whole_name`. Text: `threat-model.md` leakage scan, `roles/analyst.md`, `roles/sanitizer.md`, `teammates/app-recreator.md`. |
| R12-F9 | not fixed | open | Open by operator decision. The limit is documented in `threat-model.md`. |
| R12-F10 | not fixed | open | Open by operator decision. The limit is documented in `threat-model.md`. |
| R12-F11 | partly fixed | fixed | `roles/writer.md` Finish names `units/<unit>/out/<file>` for a unit and `out/<file>` for the scaffold. Test: `SC::the_writer_finish_step_gives_each_job_the_changed_files_prefix_of_its_brief` (red), which pins `app_domain.out_prefix`. |
| R12-F13 | partly fixed | fixed | Code G05: `ChromeNameTest.test_the_trusted_installs_are_the_google_chrome_install_paths`, `test_a_chrome_name_outside_the_trusted_installs_is_refused`. Text: `threat-model.md` Chrome section (the trusted installs, the `ps` check, the 2 known limits), `web-observation.md` Endpoint, ADR 0201, `external-imports.md`. |
| R12-F14 | partly fixed | fixed | Code G09: the brief uses `app_roles.replayed` (NVA `test_an_http_seam_without_replay_needs_no_standin`); G10 `Lin::test_http_seam_with_replay_none_needs_no_stand_in`. Text: `roles/writer.md`, `roles/reviewer.md`, `process.md` and `web-observation.md` name the replay opt-out. Test: `SC::the_stand_in_test_instruction_applies_only_to_a_replayed_seam` (red), which pins the predicate of `app_roles.py`. |
| R12-F15 | fixed, no test | fixed | `SC::the_fix_loop_tells_the_controller_to_run_the_writer_command_of_next` (guard). |
| R12-F16 | partly fixed | fixed (admission); staging in C: not a defect | Code G09: `_scanned` refuses a unit sanitizer without a passed scan of the current draft bytes (NVA `test_a_sanitizer_needs_a_passed_scan_of_the_current_draft`), and `next` lists the scan again after a change. The stand-in build writes no draft on a leak (G07). Staging in C is not needed: D is the declared write root of the analyst, a contaminated role, and the only role that reads D is the sanitizer, which cannot start before the scan of the current bytes passed. Text: `process.md` scan and role table. |

## Findings of other reports that name my files

| ID | Result | Evidence |
| --- | --- | --- |
| V02-F5 | fixed by G02 | `IG::test_python_imports_depend_on_each_package_initializer_on_the_path`, `test_a_separately_owned_initializer_comes_in_an_earlier_wave`. No text in my files states the old rule. |
| V04-F1 | fixed by G04 | `LaunchTests.test_a_run_folder_replaced_during_the_run_gets_no_operator_write`, `test_a_replaced_task_root_gets_no_operator_write`. The observer still writes `C/runs/` by design; the broker now holds the run folder by descriptor. Text: `threat-model.md` and `roles/observer.md` (no install tree, `launch_error`, the observer-bound plan digest). |
| V09-F6 | fixed by G09 | NVA `test_next_lists_each_step_before_gate1`. Text: `SKILL.md` steps 3 and 4. |
| V10-F1 | fixed by G09 and G10 | PR `IncidentAuthorityTest`, `In::test_unit_incident_in_the_authority_root_fails_the_unit`. Text: `process.md` role-result and the `domain-snapshot` row, `authority.md`, ADR 0206, `GLOSSARY.md`. |

## Test quality items of V12

| Item | Result | Evidence |
| --- | --- | --- |
| TQ1: authority tests and the missing project gate | not a defect | An observation of what ran. The gate runs at the land step. |
| TQ2: roster asserts that check only for a string | fixed | `IR::the_app_recreator_is_the_offered_controller_of_the_app_base` and `IR::the_app_recreator_cannot_write_the_operator_root` now match whole instructions (observe-run, export, verify, GATE 1, public names). A live role sandbox cannot be observed in a unit test: the launch settings tests stay the seam. |
| TQ3: brief marker and persona selection | fixed | `IR::only_the_app_brief_generator_writes_the_marker_that_selects_the_app_role_file`: the marker of the shared personas is the one that `app_roles.py` writes, the role file folder is `app-recreate/roles`, and no harvest script writes it. |
| TQ4: scaffold asserts allow the closeout conflict | fixed | Same as R12-F11. |
| TQ5: stand-in tests | fixed by G07 | See fix-V07 "Test quality items" (rejected bytes in D, scenario evidence). |
| TQ6: Chrome override, replay opt-out, scan order | fixed by G05, G09, G10 | `test_a_chrome_name_outside_the_trusted_installs_is_refused`, `test_an_http_seam_without_replay_needs_no_standin`, `test_a_sanitizer_needs_a_passed_scan_of_the_current_draft`. |
| TQ7: no test for R12-F15 | fixed | Same as R12-F15. |

## Requests from other units (input folder)

| Request | Result |
| --- | --- |
| for-G12-schema-patterns (V02-F11) | fixed: 71 patterns in 17 schemas. `SP::test_no_schema_pattern_accepts_a_final_newline` and `SP::test_the_unit_report_refuses_a_clean_id_with_a_final_newline` (both red before the change), `SP::test_the_unit_report_refuses_a_changed_file_with_a_final_newline` (red: `[^/]+` matched a newline). |
| G00 item 11, G01 item 5, G04, G05, G06 item 4, G07, G08, G09, G10 items 3 and toolchains | fixed in the skill text, see the list at the top. |
| G11 part 2 (V13-F14, `cmd_status.py`) | fixed by G09 before this round: `test_a_staged_export_names_the_destination_of_the_operator`, `test_an_integration_failure_offers_the_export_again` (commit `ea5078943`). |
| G11 part 3 (V13-F14, `export-and-compare.md`) | fixed: `tree/` holds new and generated files, `retained` names the rest, the manifest is recorded in A, the `--dest` rule, `.git/index.lock`, earlier metadata, the current-pass refusal, compare by `clean_id`. Prose: no test. |
| G11 part 1 (V13-F12, lineage id) | open: operator decision. |
| CHANGELOG lines (T-130 close frame, parallel runner) | done. |
| `app_roles.plan_deps`, `state.write_valid` | no mention in the repository. |

## Counts

Rows: 37. fixed: 32 (V12-F4 with its grant part open as R09-F2). not a defect: 1 (TQ1). open: 4 (R12-F3 design
decision, R12-F9 and R12-F10 operator decision, V13-F12 operator decision). No `high` finding of V12 is open. R12-F3
was `high` in the first review. It is open with the owner G14, by decision of the orchestrator.
