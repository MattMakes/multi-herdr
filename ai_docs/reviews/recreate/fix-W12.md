# Fix W12: skill text, role files, teammates, roster tests, decision records and docs, third fix round

Task T-167 (H12). Branch `fleet/recreate-T167-h12-correct-the-findings-of-the-third`. Test codes: `SC` is
`crates/horch-core/tests/skills_catalog.rs`, `IR` is `crates/horch-core/tests/intake_roster.rs`, `SP` is
`tests/skills/app-recreate/test_schema_patterns.py`, `RR` is `scripts/skill-intake/tests/test_run_recreate_tests.py`,
`G1` is `tests/skills/app-recreate/test_triage_gate1.py`, `HL` is `tests/skills/app-recreate/test_handoff_leakage.py`.
"Red" means that the test failed on the code or text before the change (the run is in the task transcript).

Files outside the Own list of the ticket, with orchestrator approval: `skills/app-recreate/references/export-and-compare.md`,
`scripts/skill-intake/tests/test_run_recreate_tests.py`, `skills/skill-intake/scripts/intakelib/recreate/gate1.py`,
`tests/skills/app-recreate/test_triage_gate1.py`, `tests/skills/app-recreate/test_handoff_leakage.py` (input request of
H08), and 6 schema files in `skills/app-recreate/schemas/`.

## W12 findings

| ID | Severity | Result | Evidence |
| --- | --- | --- | --- |
| W12-F1 | high | fixed | `SKILL.md` Observation and `web-observation.md` "Scenario file": set the JSON `name` to the exact capability id; the file name does not count; example `{"name": "cart", ...}`. `standin.py` binds by `units.get(scenario["name"])`. `SC::a_scenario_binds_to_a_unit_by_its_json_name` (red). |
| W12-F2 | high | fixed | Code H09: the publish row has `--secrets-file <secrets-file>` after a build with secrets (`nva` `test_a_publish_row_after_a_build_with_secrets_asks_for_the_secrets_file`). Text: `SKILL.md` steps 1 and 3 and `web-observation.md` publish: give the same file to build and publish, and put it in place of `<secrets-file>`. `SC::the_stand_in_steps_of_the_skill_give_the_parser_its_required_arguments` (red) pins the text and the `SECRETS_FILE` constant of `cmd_status.py`. |
| W12-F3 | medium | fixed | Code H08 and H09: `cmd_status._drafted` offers an analyst when `app_scan.draft_scan_rejected` is true (`prt` `test_a_rejected_scan_of_the_current_draft_goes_back_to_an_analyst`). Text: `process.md` scan section. |
| W12-F4 | medium | fixed | `roles/reviewer.md` and `roles/writer.md`: different results for 1 id fail the unit; the same result from 2 commands is allowed. This agrees with `gate2._merge` and `process.md`. `SC::the_playbooks_give_the_duplicate_result_rule_of_gate_2` (red). |
| W12-F5 | low | fixed | Code H08: every JSON scan reads `O/public-names.json` (`test_a_damaged_public_names_file_fails_a_generic_scan`). The text of `authority.md` is now true and does not change. |

## Carried rows of W12

| ID | W12 status | Result | Evidence |
| --- | --- | --- | --- |
| V12-F1 | fixed | fixed | No change. |
| V12-F2 | fixed | fixed | The rest is W12-F1. |
| V12-F3 | partly fixed | fixed | `gate1._roles_running` refuses an approval when the last ended auditor in the role log of A is not `done`, and names the auditor run. A task with no auditor run can still be approved (plain or manual path). `G1::test_an_approval_after_a_failed_auditor_is_refused_until_an_auditor_ends_done` (red: GATE 1 approved), with a retry that ends `done` and approves; `G1::test_an_approval_while_an_auditor_runs_is_refused` covers a `done` auditor. Text: `SKILL.md` step 4, `process.md` gate1 list. |
| V12-F4 | fixed, no test | known limit | Effect: a write to another task with no record in A is found only while a role of that task runs. Reason: per-task write roots need `horch spawn` (R09-F2, owner horch core). The prose in `authority.md` states the 3 cases. |
| V12-F5 | fixed | fixed | No change. |
| V12-F6 | partly fixed | known limit | Effect: in a fleet pane, a writer or a reviewer cannot run a replayed web test, because the pane sandbox has no network; the unit cannot get a passing review there. Reason: the role sandbox of horch has no local port (owner horch core). Text: `process.md` "Stand-in replay", `web-observation.md` `standin test`, `roles/reviewer.md` and `roles/writer.md` say to add `--no-sandbox` in a pane, name the limit, and never report an unrun test as passed. |
| V12-F7 | fixed | fixed | No change. |
| V12-F8 | partly fixed | fixed | `SKILL.md` step 1 is `--scenario FILE [--scenario FILE]...`; `web-observation.md` says to repeat the flag. `SC::the_stand_in_steps_of_the_skill_give_the_parser_its_required_arguments` (red) also pins `action="append"` of the parser; `SC::no_recreate_doc_gives_1_flag_several_values` (red) refuses `--flag VALUE...` in every recreate doc. |
| V12-F9 | fixed | fixed | No change. |
| V12-F10 | fixed, no test | fixed | `authority.md` "Functions" now also gives the 3-step record, `previous`, `retry=True` and the 256 MiB limit (H03). No test: the section is prose about functions whose behavior `test_authority.py` tests. |
| R12-F3 | partly fixed | fixed | `fix-V14.md` (G14): plain-mode handoff needs the exact draft digest in `O/draft-approvals.json`. |
| R12-F4 | fixed | fixed | No change. |
| R12-F9 | not fixed | known limit | Operator decision. `threat-model.md` states the limit. |
| R12-F10 | not fixed | known limit | Operator decision. `threat-model.md` states the limit. |
| R12-F11 | fixed | fixed | No change. |
| R12-F13 | fixed | fixed | No change. |
| R12-F14 | fixed | fixed | No change. |
| R12-F15 | fixed | fixed | No change. |
| R12-F16 | partly fixed | not a defect | The wall is between D and K (spec lines 34, 106, 254). Code evidence: the teammate sandboxes of `intake-writer` and `intake-reviewer` deny reads of `app-recreate/drafts`; `app_roles._clean_reads` names only K paths; the only readers of `D/drafts` and `D/standin` are `app_handoff` (`_not_sanitized`: a done sanitizer that ended on the exact bytes, then `check_leaks` with `app_scan.scan_spec`), `standin._checked_draft` (sanitizer digest of the exact bytes, then the scan), `app_scan` (scan) and `cmd_status` (board); no step of `gate2` or `export` reads D. The raw bytes that `app_handoff.quarantine` keeps stay in `D/quarantine-cr/`, inside D. `process.md` "Cross the wall and build" now states the contract: D holds unchecked drafts. |

## Findings of other reports that name my files

| ID | Severity | Result | Evidence |
| --- | --- | --- | --- |
| W01-F2 | high | fixed | Code H01: `A test_a_sha256_git_repository_is_acquired`. Text: `SKILL.md` step 1 names `git ls-remote` and `git init` with the object format. |
| W01-F5 | medium | fixed | Commit `eee4bfbea` in `base.py` (tests in `fix-W01.md`). No change in this round. |
| W02-F7 | medium | fixed | Code H02. No text in my files states the resolver rule. |
| W05-F2 | medium | fixed | Code H05: `CliTest.test_browser_text_in_an_error_is_redacted_bounded_and_printable`. The redaction contract of `docs/specs/recreate.md` stays. |
| W05-F9 | medium | fixed | `run_recreate_tests.py` refuses `--timeout` that is not above 0 and at most 86400 s; `nan` fails the same comparison. `RR::test_a_timeout_that_is_not_finite_or_is_too_large_is_refused_before_any_test` (red: 5 of 6 values passed). Text: `docs/testing-and-gates.md`. |
| W05-F10 | medium | fixed, 1 part known limit | SIGTERM raises `SystemExit(143)` in the main thread, so the `finally` path ends each test process group and removes the folders; a second SIGTERM is ignored during cleanup. `RR::test_sigterm_ends_each_test_process_group_and_removes_the_folders` (red: 2 processes lived). Known limit: a test that starts its own session leaves the group of its file, and the runner cannot end it; each such fixture ends its own children. |
| W06-F2 | high | fixed | Code H06. Text: `web-observation.md` capture paragraph (missing or invalid HAR body, invalid map URL, `events_lost`, `originals`). |
| W07-F6 | high | fixed | Code H07. Text: `web-observation.md` checks (a DOM `assert` without an exchange is `missing`), spec section on replay. |
| W10-F7 | medium | fixed | Code H10. Text: `process.md` toolchain list (the state base of the task or the fleet base, with K). |
| W11-F7 | high | fixed | Code H10 and H11. `roles/writer.md` already gives `RECREATE_STANDIN_URL`; no text change. |
| W11-F11 | medium | known limit | Owner H11, see `fix-W11.md`. Spec section 302 stays as the target. |
| W02-F11 | low | fixed | `export-and-compare.md` Compare: an unknown in either row gives `unknown_coverage`, also when the normalized behaviors differ (`test_compare.py` line 193). |
| W11-F12 | low | fixed | `export-and-compare.md`: the stale-pass rule, `integration.excluded`, the record and asset rows, exit 5 for outside bytes, the scaffold refusal, the checks under the transition and the index lock, and the manifest note of a failed check (text of H11). |
| W13-F4 | high | fixed | Code H03 and H11. ADR 0206 Consequences: `gate1` writes a stop under `state.transition`, and `export` holds it from its second check of O until it publishes. |

## Test quality of W12

| Item | Result | Evidence |
| --- | --- | --- |
| `SP` constants that cannot fail | fixed | `SP` now builds witnesses from each shipped pattern (`re._parser`, every branch, 0 and 1 repetitions) and checks: each witness matches; each guarded pattern refuses the witness plus a final newline, and the same pattern with a plain `$` accepts it; no pattern accepts a newline or a carriage return at any place. The property found 9 schema lines in 6 files (row H12-N1). |
| `SC` 1607 pins the invalid spelling | fixed | See V12-F8. |
| `SC` 1644 does not check duplicates | fixed | See W12-F4. |
| `IR` 584 does not render both briefs | known limit | Effect: no Rust test renders a brief. Reason: a brief needs a Python task fixture; `test_next_verify_audit.py` renders the writer brief. |
| `test_gate2_isolation.py:788` Linux | known limit | Owner H10 (R10-F7): no bwrap on this host. |
| No GATE 1 test after an auditor error | fixed | See V12-F3. |
| No failed-scan return test | fixed | H09 `prt` test, see W12-F3. |
| V12-F4 and V12-F10 prose | known limit | Prose about tested functions; see the rows. |

## Input requests of the round

| Request | Result |
| --- | --- |
| from-H02 (W02-F11, W02-F2) | done: `export-and-compare.md` compare section. |
| from-H03 | done: `authority.md` Functions, ADR 0206. |
| from-H04 | done: `roles/observer.md` 4096 to 67108864; `threat-model.md`, `teammates/app-recreator.md`, `teammates/README.md` show `--plan-sha256 <digest>`; `IR` pins it. |
| from-H05 | done: `web-observation.md` session-check, `chrome_state`, `teardown`, browser stop. |
| from-H07 | done: `standin test` in a pane, `missing` steps, sanitizer wire data only (`roles/sanitizer.md`, `web-observation.md`, spec). |
| from-H08 timing | fixed: `HL` `scan_seconds` and `path_scan_seconds` use `time.process_time`; the bounds stay. 10 of 10 runs of the 3 timing tests passed while the full runner ran (1357 tests). |
| from-H10 text | done: `process.md` incident lines, `domain-snapshot` row; W12-F4. |
| from-H11 text (W11-F12) | done: `export-and-compare.md`. |
| W13-F5 (board) | text: `SKILL.md` tells the controller to run `standin build` after a new scenario. The known limit stays with H07 and H09. |

## New finding of this round

| ID | Result | Evidence |
| --- | --- | --- |
| H12-N1 | fixed | 9 patterns accepted a newline or a carriage return: `gate1-decision` `destination_path`; `asset-manifest` `slot_id`; `observation-run` `plan` and `workdir`; `standin-bundle` `template` and 2 `target`; `unit-fixes` `file`; `unit-verify` `path`. Each is 1 line, and each now refuses both characters. `SP::test_no_schema_pattern_accepts_a_newline_or_a_carriage_return_at_any_place` (red: 26 failing witnesses). |

## Counts

Rows: 5 W12 findings, 19 carried rows, 14 rows of other reports, 1 new finding (39 finding rows).

- fixed: 33 (W12-F1 to W12-F5; V12-F1, F2, F3, F5, F7, F8, F9, F10; R12-F3, F4, F11, F13, F14, F15; W01-F2, W01-F5, W02-F7, W02-F11, W05-F2, W05-F9, W05-F10, W06-F2, W07-F6, W10-F7, W11-F7, W11-F12, W13-F4; H12-N1)
- not a defect: 1 (R12-F16)
- not reproduced: 0
- known limit: 5 (V12-F4, V12-F6, R12-F9, R12-F10, W11-F11), plus a known-limit part in the fixed row W05-F10
- open: 0

New mechanisms: none. The SIGTERM handler reuses the existing cancellation path. The GATE 1 check reuses the role log in A and the predicate of `cmd_status._audited`.
