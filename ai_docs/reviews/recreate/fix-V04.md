# fix-V04: second fix round of unit V04 (sandboxed runner and redaction)

All tests are in `tests/skills/app-recreate/test_runner_redact.py`. Each `fixed` test failed on the base commit
`57eb1496c` before its correction, except the rows marked "guard". The pane of this round is not under Seatbelt
(the probe reports `direct`), so all 61 tests ran here, with 0 skipped, including the real Seatbelt runs.

Run: `python3 -B -m unittest discover -s tests/skills/app-recreate -p test_runner_redact.py -v`

## Changes that other units must know

- `observe-run --plan` reads the role ledger in A. It runs a plan only when the last observer of run
  `<plan stem>` ended `done` with a `plan_sha256`, and the plan bytes have that SHA-256. It reads the plan 1 time
  and parses those bytes. `run.json` has a new required field `plan_sha256` (null for a direct run).
- The runner grants no read of the install tree of the program. A program must be in the static read roots
  (`/usr`, `/bin`, `/opt`, `/Library`, ... on macOS) or in `C/quarantine/`. A program that does not resolve
  before launch is refused with exit 2 and no run folder.
- A wrapper refusal after a passed preflight (stderr starts with `sandbox-exec: ` or `bwrap: `, exit not 0) is
  status `launch_error`. A `launch_error` exits 1.
- `runner.read_under`, `runner.write_under` and every run write use descriptors anchored at the side root. A side
  root that is a symlink is refused. The run folder stays open by descriptor from allocation to publication.
- `redact.check_depth` is now `redact.check_shape`: it also refuses more than `NODE_LIMIT` (4194304) values.
  `redact.serialize` stops at `SERIAL_LIMIT` (256 MiB). `Redactor.json` returns the serialized bytes in
  `Result.encoded`. Declared secrets are found under up to 2 layers of percent and JSON escapes.

## Rows

| ID | Status | Evidence |
| --- | --- | --- |
| V04-F1 | fixed | `LaunchTests.test_a_run_folder_replaced_during_the_run_gets_no_operator_write` (the run folder is swapped for a symlink to D during launch; before: `run.json` was written in D), `LaunchTests.test_a_replaced_task_root_gets_no_operator_write` (C is swapped for a symlink to D; before: `write_under` wrote in D). The run folder and `C/runs` stay open by descriptor; marks, logs and `run.json` use `dir_fd`; a changed folder identity at publication is a refusal; refusal cleanup uses `rmtree(dir_fd=)`. |
| V04-F2 | fixed | `PlanTests.test_a_program_outside_the_static_reads_gets_no_read_grant` (before: the profile granted the whole tree that held a second recreate base), `PlanTests.test_bwrap_argv_binds_an_allowlist_and_masks_hidden_paths_in_it` (before: no `--tmpfs` or `/dev/null` mask). The derived grant is deleted, not narrowed. The same install-tree grant is in `gate2.runtime_reads`; a NOTE asks its owner. |
| V04-F3 | fixed | `PlanTests.test_a_plan_needs_a_settled_observer_and_its_settled_bytes` (before: a plan with no settled observer ran, and a plan changed after settlement ran with its new port). The run uses the bytes whose digest A records, and `run.json` records that digest. A service of another process on an approved port stays reachable by design: spec story 208 permits loopback for a local app server. A NOTE asks the `cmd_status` owner to print the plan ports in the operator action. |
| V04-F4 | fixed | `SweepTests.test_a_successor_born_after_the_pid_list_is_still_swept` (before: the first empty scan returned success and the successor stayed), `SweepTests.test_a_live_process_whose_membership_is_unknown_fails_cleanup` (before: a query error counted as outside). Cleanup now needs 3 empty scans in a row, and an unknown answer for a live process is a cleanup error. On this host `sandbox_check` gave no -1 for any of 1103 processes. |
| V04-F5 | fixed | `LaunchTests.test_a_selector_failure_before_launch_runs_nothing` (before: the child started and the `OSError` escaped), `LaunchTests.test_a_log_close_failure_is_a_capture_error_in_the_record` (before: status `exited`). The selector is made before launch. Logs are raw descriptors written with `os.write`, so no buffered flush exists; a close error is `capture_error`. |
| V04-F6 | fixed | `RedactTests.test_json_serialization_stops_at_its_byte_limit`, `RedactTests.test_a_json_value_with_too_many_nodes_is_refused_before_the_walk` (before: no refusal). `serialize` counts `iterencode` chunks; `check_shape` counts values before the walk. `artifact` serializes 1 time, not 2. |
| V04-F7 | fixed | `RedactTests.test_many_keys_that_redact_to_one_marker_take_linear_work` (10000 keys: 3.65 s before, under 0.3 s after), guard `RedactTests.test_a_literal_suffixed_key_keeps_its_name_and_value`. Each key keeps its next suffix, and each probe is a budget step. |
| V04-F8 | fixed | guard: the 5 tests that read a PID that the app wrote are `skipUnless(SEATBELT)`: timeout teardown, new-session grandchild, scrubbed daemon, capture failure, interrupt. `kill_later` is used only by them. A Linux lifetime fixture needs a Linux host with bwrap (cross-unit question of V04). |
| V04-F9 | fixed | `RedactTests.test_auto_reads_json_with_an_exponent_outside_float_range_as_text` (before: exit 2 in auto mode). `parse_float` refuses an infinite value, so auto falls back to text and strict gives the typed error. |
| R04-F2 | fixed | Same as V04-F2. |
| R04-F3 | fixed | Same as V04-F5. |
| R04-F4 | fixed | Same as V04-F4. |
| R04-F5 | fixed | `LaunchTests.test_the_leader_is_not_reaped_before_the_group_signals` (before: the leader had return code 0 when `SIGTERM` went to its group). No `poll` or `wait` runs before teardown: exit is read with kqueue `NOTE_EXIT` on macOS and `waitid(WNOWAIT)` on Linux, so the group ID cannot be reused. Residual limit, not closed: between the membership check and `kill` of a non-child member, the PID can be reused only after a full PID wrap in microseconds. macOS has no PID descriptor to close it. |
| R04-F6 | fixed | Same as V04-F3. |
| R04-F7 | fixed | `RedactTests.test_a_declared_secret_under_2_encoding_layers_does_not_survive` (before: 5 of 5 forms survived) and 3 new nested encoders in `test_randomized_spellings_never_survive` (seeds 0 to 199; before: seeds 5, 51, 101 and 153 failed). Mixed-case hex stays outside the guarantee: no encoder writes it. |
| R04-F8 | fixed | Same as V04-F6 and V04-F7. |
| R04-F9 | fixed | `LaunchTests.test_a_wrapper_refusal_after_a_passed_preflight_is_a_launch_error` (before: status `exited`, exit 0), `LaunchTests.test_a_missing_program_is_refused_before_a_run_folder_exists` (before: a run started). Consumption by filename in `cmd_status.py:395` stays; a NOTE asks its owner to compare `plan_sha256` and skip `launch_error`. |
| TQ-1 (`:823`) | not a defect | The reviewer asks to keep the empty-payload assertion. The extra checks cost nothing and stay. |
| TQ-2 (`:491`) | not a defect | The reviewer names the log inode, content and write checks as the independent evidence. No change. |
| TQ-3 (`:293`) | fixed | The bwrap test now also checks the hidden-path masks and their order. Kernel enforcement on Linux needs a Linux host (cross-unit question). |
| TQ-4 (`:285`, `:406`) | fixed | `SweepTests.test_a_live_process_whose_membership_is_unknown_fails_cleanup` covers a per-PID query failure. |
| TQ-5 (`:637`) | fixed | `test_a_wrapper_refusal_after_a_passed_preflight_is_a_launch_error` covers a launch refusal after a passed preflight. |
| TQ-6 (`:921`) | fixed | The JSON loop now checks `form` too, and the generator has 3 encoders of 2 layers. |
| TQ-7 (`:147`) | not a defect | `intakelib/schema.py` supports no cross-field keyword (its `KNOWN` set has no `if`, `oneOf` or `dependentRequired`). `assert_valid_run` checks mode, plan, `plan_sha256` and the stream cap for every record. |
| V09-F7 | open | The part in my files is done: `runner.parse_plan` is public for the settlement check. The settlement check is in `app_roles.py`; a NOTE asks its owner. |
| R09-F1 (request of G09) | fixed | `LaunchTests.test_run_json_has_an_authority_record_and_a_change_is_refused` (before: `authority.check` refused because no record existed). The runner writes `C/runs/<run-id>/run.json` with `authority.record` under `state.transition(t)`. It records no other run file: `run.json` is the only run file that `next` reads (`cmd_status._consumed_after`), and no gate reads a file of an observe-run folder. |
| V13-F11 | fixed | Same test as V04-F3. The operator command binds to the A digest and `run.json` records `plan_sha256`. The scheduler side (consume by digest) is the NOTE to the `cmd_status` owner. |

Counts: 23 fixed, 3 not a defect, 1 open. No `high` row is open.
