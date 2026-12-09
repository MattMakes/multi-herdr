# Fix report for review unit R12

Counts: 6 fixed, 6 not a defect in this unit, 5 open. The 2 open high
findings (R12-F7, R12-F16) need code outside this unit. The orchestrator
assigned them to T-59, T-64, T-66 and T-67.

| Finding | Severity | Result | Evidence |
| --- | --- | --- | --- |
| R12-F1 | critical | fixed | F00 moved each gate record to the authority root `A` and the GATE 1 decision to the operator root `O`. No role sandbox opens `A` or `O`. Tests: `test_authority.py` `test_a_decision_written_in_c_does_not_approve_gate1`, `test_a_changed_packet_is_refused_by_gate1`, `test_a_role_write_to_a_gate_record_is_a_task_incident`; `intake_roster::no_role_reads_or_writes_the_authority_or_operator_root`. Limit that stays: a role can write the `C` of another task, and that task gets an incident at its next `role-result` (authority.md, Known limits). The fix needs a task-scoped sandbox in `horch spawn`. |
| R12-F2 | high | fixed | F00 moved `K/handoff/package.json`, the spec digests and `K/contract-record.json` to records in `A`. Tests: `test_authority.py` `test_a_changed_handed_off_spec_is_refused_by_contract`, `test_a_changed_spec_is_an_integrity_failure_at_export`, `test_a_changed_contract_is_refused_by_the_writer_brief`. |
| R12-F3 | high | not a defect in this unit | Same defect as R08-F2 in `app_handoff.py`. Owner: F08. |
| R12-F4 | high | not a defect in this unit | Same defect as R07-F1 in `standin.py` and R08 in `app_scan.py`. Owners: F07 (R13-F3 part 2) and F08 (R13-F3 part 3). |
| R12-F5 | high | not a defect in this unit | Same defect as R13-F12 in `gate1.py`. Owner: F03. |
| R12-F6 | high | not a defect in this unit | Same defect as R05-F2 in `cdp.py`. Owner: F05. |
| R12-F7 | high | open | `acquire` and `web capture` cannot make a task from a live origin. Owners by the orchestrator: T-59 (`cmd_acquire.py`, curate) and T-64 (`cmd_web.py`). The role and reference text changes when their notes arrive. |
| R12-F16 | high | open | The sanitizer reads draft provenance in `D` before a scan. Owners by the orchestrator: T-66 (schema and scan of the draft) and T-67 (the scheduler). `SKILL.md` and `process.md` now say that `next` lists `recreate scan` of a draft before its sanitizer. |
| R12-F8 | medium | not a defect in this unit | `standin build` writes `K` before GATE 1. T-65 (F07 unit) changed build to write `D/standin/bundle.json` only, and `standin publish` needs GATE 1. Text: `web-observation.md`, `SKILL.md`, `threat-model.md`, `roles/sanitizer.md`, `roles/writer.md`, ADR 0205. |
| R12-F9 | medium | open | The `Read` deny on the quarantine does not stop `cat` in Bash. A sandbox `denyRead` breaks `recreate`, which reads the quarantine in the controller sandbox. The fix needs a broker for `recreate`, an operator decision. `threat-model.md` states the limit. |
| R12-F10 | medium | open | `spawn.rs` `spawn_only_check` returns early for a caller with an empty `spawn_only`, so any such caller can start `intake-observer`. The fix needs an incoming launch rule in `crates/horch-core/src/roster/teammate.rs` and `crates/horch/src/cmd/spawn.rs`. No fix ticket owns them. NOTE sent to the orchestrator. |
| R12-F11 | medium | fixed | `roles/writer.md` has "Job 3: the scaffold" and `roles/reviewer.md` has "The scaffold unit", with the paths that `app_roles.py` gives the scaffold briefs. Tests: `skills_catalog::the_writer_playbook_gives_the_scaffold_job_the_paths_of_its_brief`, `skills_catalog::the_reviewer_playbook_gives_the_scaffold_review_its_own_write_set`. |
| R12-F12 | medium | fixed | The 5 shared personas select the role file by the brief: a `Role file:` line selects `app-recreate`, no such line selects `skill-intake`. Tests: `intake_roster::each_shared_role_follows_the_role_file_that_its_brief_names`; golden block `the_brief_selects_the_writer_playbook` in `golden_prompts.rs`. |
| R12-F13 | medium | not a defect in this unit | `APP_RECREATE_CHROME` runs any executable. Same root cause as R05-F1 (local executable selection policy in `cdp.py`). Owner: F05. |
| R12-F14 | medium | open | An `http` seam always needs a stand-in bundle. The fix needs an external replay field in the spec schema, read by `app_roles.py` `_http_unit` (F09) and `gate2.py` (F10). NOTE sent to the orchestrator. |
| R12-F15 | low | fixed | `SKILL.md` step 6 and `process.md` "The fix loop" name the writer command that `next` lists, with the plain writer for an empty fix list. Prose only: no test. |
| R13-F16 | consider | fixed | The controller has a `Read` deny on `C/*/runs/*/scripts/**` and Bash denies on `horch tell intake-writer*` and `horch tell intake-reviewer*`. Its persona says that a clean role gets only its brief, which passed the leakage scan. Tests: `intake_roster::the_app_recreator_sends_a_clean_role_only_its_brief`, `intake_roster::the_app_recreator_is_the_offered_controller_of_the_app_base`. Limits in `threat-model.md`: a Bash read and a `horch tell` with an option before the role name are not refused. |

## Test quality

| Item | Result |
| --- | --- |
| `every_shared_role_keeps_its_side_isolated_under_both_bases` duplicated the exact-path test | fixed: it is now `every_shared_role_launches_with_its_side_isolated_under_both_bases` and checks the launched settings and the added directories. |
| The observer write assertion requires the wide grant | open: part of the R12-F1 limit. A task-scoped grant needs `horch spawn`. |
| `only_the_app_recreator_may_spawn_the_intake_observer` checks 2 callers only | open: a test with an unrestricted caller fails until R12-F10 is fixed. |
| Persona checks that only test that a name is present | fixed for the 5 shared personas: the test compares the whole body. The controller test compares whole rules. |
| Launch tests do not run a role under the OS policy | not a defect: macOS Seatbelt does not nest, so a fleet test cannot start a role sandbox. |
| The worker golden covers the harvest writer only | fixed: the new persona test renders each shared role with a recreation brief task. |
| Count assertions pass when a teammate is replaced | fixed: `roster_check_demands_the_subagent_deny_on_every_claude_fleet_pane` and `g58_claude_workers_share_read_only_preapprovals` name `app-recreator` and `intake-observer`. |
| Python suites of other units (parallel roles, audit, stand-in, CDP) | not in this unit: owners F03, F05, F07, F09. |
