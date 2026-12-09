# fix-W04 — Sandboxed runner and redaction (third fix round, T-159)

Test file: `tests/skills/app-recreate/test_runner_redact.py`. Each test named "fixed" failed on the code before the correction and passes after it. The focused file runs 76 tests in this pane with 0 skipped, because a nested `sandbox-exec` starts here.

## New findings of W04

| ID | Severity | Result | Evidence |
| --- | --- | --- | --- |
| W04-F1 | high | fixed | `test_a_plan_run_needs_the_digest_of_the_plan_that_next_showed`. `observe-run --plan` refuses without `--plan-sha256`. `runner.plan_request` refuses when the latest settled digest differs from the digest of the command. The `cmd_status.py` part (put the digest in the argv, read the ports from the checked bytes) belongs to the status unit: NOTE sent. |
| W04-F2 | high | fixed (macOS) | `test_a_second_base_inside_a_static_read_root_is_not_readable` (kernel test, a second base in a patched static root: C, K, A, the base secret and a folder listing are denied, a plain file stays readable). `test_the_state_path_rule_matches_every_root_of_a_task_and_no_system_path` (any host). The profile denies reads of every path that has the shape `/<side>/<task id>` or `/authority/clean-id-secret`. Linux part, known limit: bwrap has no pattern rule, and the Linux static roots are root-owned on a standard host, so a user cannot put a base there without root. |
| W04-F3 | high | fixed | `test_a_deadline_before_3_quiet_scans_fails_cleanup`. A deadline before 3 quiet scans in a row gives a cleanup error, so the cleanup status is `failed`. |
| W04-F4 | medium | fixed | `test_a_run_folder_replaced_while_publication_waits_gets_no_record`. Inside the transition lock, the runner checks the folder identity, writes the record, then reads `run.json` through the pinned folder descriptor and compares its sha256 with the record. A difference removes the record and refuses. Known limit: the logs `stdout.log` and `stderr.log` have no record in A; the bound evidence is the redacted tails in `run.json`. |
| W04-F5 | medium | fixed (cap) | `test_an_output_cap_below_a_wrapper_diagnostic_is_refused`. `max_output_bytes` is 4096 to 67108864 now (runner and schema), so a wrapper diagnostic (at most about 1100 bytes, because the program path is at most PATH_MAX) always fits and is classified. Known limit, reverse case: an app that exits nonzero with stderr that starts with `sandbox-exec: ` gets `launch_error`; the effect is a plan that stays pending (a refusal, not a pass); a positive launch acknowledgement needs a new mechanism. |
| W04-F6 | medium | fixed | `test_a_failed_setup_or_an_interrupt_closes_every_descriptor` (3 cases: `_prepare` fails, `stderr.log` cannot open, interrupt in capture). `Sink.close` closes once; `_run` closes the logs in `finally`; a close error still goes into the record before publication. |
| W04-F7 | medium | fixed | `test_json_with_an_exponent_outside_float_range_is_refused_and_publishes_no_cookie`, `test_json_with_a_nonfinite_number_is_refused_in_auto_and_strict_mode`. Auto mode now refuses JSON that parses but cannot be redacted as JSON (number range, NaN, depth, node count). Only a syntax error falls back to text: `test_text_that_is_not_json_in_a_json_file_is_redacted_as_text`. |
| W04-F8 | medium | fixed (decode) | `test_the_node_limit_stops_a_json_input_before_it_is_decoded`; property `test_the_counted_values_of_json_text_equal_the_decoded_values` (300 seeds plus 4 fixed cases; the count of the text equals the count of `check_shape`). Known limit: the serializer can hold about 3 times the 256 MiB output cap at its peak (chunks, joined text, bytes); the peak has a bound, and a smaller peak needs a streaming writer. |
| W04-F9 | medium | fixed | `test_a_literal_suffixed_key_keeps_its_value_in_every_input_order` (all 24 orders). Unchanged key names are reserved before a suffix is allocated. |
| W04-F10 | low | fixed | `test_json_serialization_stops_at_its_byte_limit` (cap 4: `123\n` passes, `1234\n` refuses). |

## Carried rows of W04

| ID | Result | Evidence |
| --- | --- | --- |
| V04-F1 | fixed | See W04-F4. |
| V04-F2 | no change needed | W04 status fixed; the remaining part is W04-F2. |
| V04-F3 | fixed | See W04-F1. |
| V04-F4 | fixed | See W04-F3. |
| V04-F5 | fixed | W04 status fixed; the descriptor part is W04-F6. |
| V04-F6 | fixed | See W04-F8 and W04-F10; the serializer peak is a known limit in W04-F8. |
| V04-F7 | fixed | See W04-F9. |
| V04-F8 | known limit | The tests that read child PIDs stay Seatbelt-only. Effect: process lifetime under bwrap has no test. Reason: no Linux host with bwrap is available in this run. |
| V04-F9 | no change needed | W04 status fixed; W04-F7 is its consequence. |
| R04-F2 | fixed (macOS) | See W04-F2. |
| R04-F3 | fixed | The interrupt case now also checks descriptors: `test_a_failed_setup_or_an_interrupt_closes_every_descriptor`. |
| R04-F4 | fixed | See W04-F3. |
| R04-F5 | known limit | A PID can be reused between the membership check and SIGKILL in `_kill`. Effect: a different process with a reused PID can get SIGKILL in that interval of a few microseconds. Reason: macOS has no pidfd, so a signal by PID is the only call. |
| R04-F6 | fixed | The approval part is W04-F1. A different service on an approved port stays the v1 limit of `references/threat-model.md`. |
| R04-F7 | fixed | `test_a_declared_secret_in_mixed_case_hex_does_not_survive`; the randomized test has a new encoder `hex_mixed`. The redactor searches hex forms in a lower-case copy of each view. |
| R04-F8 | fixed | See W04-F8. |
| R04-F9 | fixed | See W04-F5. |

## Findings of other reports that name these files

| ID | Result | Evidence |
| --- | --- | --- |
| W07-F1 | fixed (runner part) | `test_cleanup_with_paths_that_another_run_shares_kills_no_other_run` (kernel test: before the correction the second run got SIGKILL), `test_the_sweep_needs_2_mark_files_of_1_run_folder`. `runner._sweep` runs only with 2 regular files named `mark-deny` and `mark-allow` in 1 real folder; other marks give no sweep and cleanup status `failed`. The caller part (unique marks, SIGTERM in `standin test`, process group of a caller-sandbox run) is in `cmd_standin.py`, owner: the stand-in unit. NOTE sent. |
| V13-F11 | no change needed | W13 status fixed. W04-F1 adds the digest to the command. |

## Test quality items of W04

| Item | Result |
| --- | --- |
| `:446` close mock | fixed: the mock closes the real descriptor, and the test checks that no descriptor stays open. |
| `:480`, `:501` | fixed: the new publication-time test replaces the folder after the identity check. |
| `:527`, `:532` | fixed: the deadline path has `test_a_deadline_before_3_quiet_scans_fails_cleanup`. |
| `:725`, `:726` | fixed: the second assertion reads `run.json` on disk. |
| `:876` | fixed: the app writes a marker outside the run folder, and the test checks that the marker does not exist. |
| `:1057`–`:1059` | fixed: the loop that could not fail is replaced by a check of the `suppressed` count. |
| `:1115`, `:1122` | fixed: exact byte boundary and a no-decode check. |
| `:1145` | fixed: all input orders. |
| `:345`, `:367` | fixed: a kernel test puts a second base inside a static root. |
| `:401` | fixed: a long diagnostic at the minimum cap is still a launch error. |
| `test_environment_is_scrubbed` (from H07) | fixed: the app is `/usr/bin/env`, so the test reads the received environment; a Python app adds `LC_CTYPE` to its own environment under `env -i` (PEP 538). The allowed set is unchanged, and the `__CF_USER_TEXT_ENCODING` exception is removed. |
| `:385`, `:882`, `:1134`, `:1215` | not changed: these assertions can fail; the report names no defect in them. |

## Changes that other units and the skill text must know

- `observe-run --plan` needs `--plan-sha256 <digest>`. `--plan-sha256` without `--plan` refuses.
- `max_output_bytes` is 4096 to 67108864. `app_roles._check_plan` refuses a smaller plan at the role end, because it calls `runner.make_request`.
- `redact` in auto mode refuses JSON that parses but cannot be redacted as JSON.
- `runner.teardown` sweeps only with the 2 mark files of 1 run folder.
- `runner.STATE_REGEX` depends on the format of `task.new_id`. A test pins it.

## New mechanisms

- `--plan-sha256` on `observe-run`: W04-F1 (high) needs the operator command to carry the approved plan version.
- 1 Seatbelt deny rule with a path pattern: W04-F2 (high) needs a rule for a base that the runner does not know.
- A contract check of the marks in `runner._sweep`: W07-F1 (high).

No new record, file format, lock or command.

## Counts

fixed 24 rows (4 of them name a known limit for a part: W04-F2 Linux, W04-F4 logs, W04-F5 reverse case, W04-F8 serializer peak), not a defect 0, not reproduced 0, known limit 2 rows (V04-F8, R04-F5), no change needed 3, open 0.

## Check

`run_recreate_tests.py`: PASS, 22 files, 1197 tests. `scripts/skill-intake/tests`: 424 tests OK. `intake_roster::` 17 passed, `skills_catalog::` 45 passed. Comment lint and dead-code lint pass. Complexity: 0 findings.
