# Fix table of R04 (sandboxed runner and redaction)

Branch: `fleet/recreate-T62-f04-correct-the-review-findings-of-unit`. All tests are in
`tests/skills/app-recreate/test_runner_redact.py`. Each `fixed` test failed on the old code. The CLI tests ran against
the old code in the worktree. The in-process tests (F3, F5, F9) ran in a scratch copy with the old `runner.py`, with
only the old `make_request` signature in the test helper. This host starts Seatbelt directly, so no sandbox test
skipped. No Linux host was available: the Linux rows are argv checks only.

## Findings of R04

| ID | Severity | Status | Evidence |
| --- | --- | --- | --- |
| R04-F1 | critical | fixed | The app can write only `C/runs/<run>/cwd/` and `tmp/`. The supervisor creates `stdout.log` and `stderr.log` before the launch with `O_CREAT`, `O_EXCL` and `O_NOFOLLOW` in the run folder, keeps the file objects, and reads them with `pread` of at most the counted bytes. Tests: `test_the_app_cannot_replace_the_logs_that_the_supervisor_reads` (red: the tail held the target file), `run_w` in `test_reads_outside_the_allowlist_and_outside_writes_are_denied`. |
| R04-F2 | high | fixed | Seatbelt reads are an allowlist: OS folders (`/usr`, `/bin`, `/sbin`, `/System`, `/Library`, `/opt`, `/private/etc`, `/private/var/db`, `/private/var/select`, `/dev`, Xcode), the install folder of `argv[0]`, `C/quarantine`, and the run `cwd/` and `tmp/`. Metadata reads stay open. The install folder is dropped when it is `/`, contains the home folder, or overlaps a state base or a credential path. A deny list (this base, both default state bases, credential paths, `~/.git-credentials`, `~/.config`, `~/.local/state`, `/Library/Keychains`) is applied after it. bwrap no longer binds `/`: it binds the same kind of allowlist. Tests: `test_reads_outside_the_allowlist_and_outside_writes_are_denied` (red: `~/.git-credentials`, `~/.config`, a second state base, the default skill-intake base and a loose temp file were readable), `test_bwrap_argv_binds_an_allowlist_and_no_host_root` (argv only). |
| R04-F3 | high | fixed | The logs open before the launch. After the launch, capture runs in `try` and teardown, drain and reap run in `finally`. A capture `OSError` gives status `capture_error` with the error text. An interrupt propagates after the cleanup. Tests: `test_a_capture_failure_still_tears_down_and_reaps_the_child` (red: ENOSPC propagated and the child lived), `test_an_interrupt_during_capture_tears_down_the_child_and_propagates` (red: the child lived). |
| R04-F4 | high | fixed | macOS: each run has 2 mark files in the supervisor-only run folder. The profile allows `file-read-data` of 1 and denies the other. `sandbox_check` (libSystem, through ctypes) asks the kernel which process has exactly this profile. The kernel keeps a Seatbelt profile across fork, exec and setsid, and a process cannot drop it. The sweep lists every PID with `proc_listallpids` and repeats until no member is left or the grace time ends. A failed or truncated listing is a cleanup failure. Linux: bwrap `--unshare-all` (a PID namespace) and `--die-with-parent`: the namespace ends with bwrap. Tests: `test_a_daemon_with_a_scrubbed_environment_is_swept` (red: the setsid, double-forked daemon with an empty environment survived), `test_a_failed_survivor_scan_fails_cleanup`. |
| R04-F5 | high | fixed | Teardown reads no process environment: `ps -E` and `/proc/*/environ` are gone. Identity is the profile check of F4, and it runs again right before each SIGKILL. A reused PID passes only if the new process has the same per-run profile. Test: `test_cleanup_signals_no_process_outside_the_sandbox_that_carries_the_run_tag` (red: the old sweep sent SIGKILL to an unsandboxed process with the run tag). |
| R04-F6 | high | fixed | The wildcard loopback rule is gone. A plan names `loopback_ports` (at most 16, 1 to 65535) and the CLI takes `--loopback-port N`. Seatbelt allows outbound, inbound and bind on `localhost:N` for those ports only. The operator runs the plan, so the ports are approved with it. Known limit: macOS has no per-run network namespace, so a service of another worker on a declared port is reachable. Test: `test_network_is_denied_and_loopback_opens_only_the_declared_port` (a second local service stays denied). |
| R04-F7 | high | fixed | The redactor scans 3 views: the raw bytes, a percent-decoded view (any case, any byte) and a JSON-unescaped view (`\uXXXX`, surrogate pairs, short escapes). It maps each span back to the original bytes. The percent and JSON spelling lists are gone. Header values: a bare header masks to the end of the line; a header inside a quoted string masks to the closing quote; a quoted JSON key masks the quoted value, with escapes. Tests: `test_declared_secret_in_independent_spellings` (literal, hand-made encodings; red), `test_a_quote_inside_a_header_value_does_not_end_the_mask` (red), `test_randomized_spellings_never_survive` (200 seeds, per-character random encoders; red). |
| R04-F8 | high | fixed | Proved: 4 MiB of `a` with the secret `aaaa` gave no error on the old code. Now overlapping matches of 1 form merge during the scan, matches and decoded escapes share a limit of 1048576 steps, at most 64 declared secrets are accepted, and the scan work (bytes times needles, 64 bytes per call) is checked against 8 GiB before the scan. Measured on this host: 64 MiB with 4 secrets 11.5 s; 1 MiB with 64 secrets 0.4 s; larger work is refused with a typed error. Test: `test_redaction_work_is_bounded` (red). |
| R04-F9 | medium | fixed | Before the launch, the runner starts the exact wrapper and policy around `true`. A failure deletes the new run folder and returns exit 13 with `refused the run policy`. No `run.json` is written, so the status board does not count the plan as used. Test: `test_a_profile_that_the_sandbox_rejects_is_a_refusal_and_runs_nothing` (red: exit 0 and a run record). |
| R04-F10 | medium | fixed | `argv`, `error` and the cleanup error in `run.json` and in the response go through the redactor with the declared secrets. The raw command stays in the plan file on C or on the operator command line. Test: `test_a_declared_secret_in_argv_is_redacted_in_the_record_and_the_response` (red). |
| R04-F11 | medium | fixed | Integers are compared with the bounds before any float conversion. NUL and text that the host cannot encode are refused in `argv` and `workdir` before any path call. Plan and secrets JSON catch `RecursionError`. A lone surrogate in a secret is refused. JSON deeper than 128 levels is refused. Tests: `test_bad_plans_are_refused` (`huge_int`, `nul_workdir`, `deep`; red), `test_bad_arguments_exit_2` (401 digits; red), `test_bad_secrets_and_deep_json_fail_with_a_typed_error` (red). |
| R04-F12 | medium | fixed | JSON input refuses `NaN` and `Infinity` (strict mode: typed error; auto mode: the file is text). `serialize` uses `allow_nan=False` and raises a typed error. Test: `test_strict_json_refuses_a_nonfinite_number_and_auto_reads_it_as_text` (red). |
| R04-F13 | medium | fixed | Suppression publishes no payload: a text or JSON artifact is written empty, the report has `suppressed: true`, and a run tail is empty with `redaction: suppressed`. The fixed fallback message is gone. Tests: `test_suppression_publishes_no_payload_that_holds_a_declared_value` (red), `test_reconstruction_of_a_declared_secret_suppresses_output`. |
| R04-F14 | medium | fixed | A loopback port on a bwrap host is refused before a run folder exists. The record field is `loopback_ports`, the effective policy. Test: `test_a_bwrap_host_refuses_a_loopback_port`. |
| R04-F15 | medium | fixed | A redacted key that is already in the object gets the suffix `#2`, `#3`, and so on. No entry is lost. Test: `test_two_keys_that_redact_to_one_marker_keep_both_entries` (red). |

## Cross-unit finding

| ID | Status | Evidence |
| --- | --- | --- |
| R13-F13 | fixed | Same correction as R04-F1. Test: `test_the_app_cannot_replace_the_logs_that_the_supervisor_reads`. |

## Test quality items of R04

| Item | Status | Evidence |
| --- | --- | --- |
| Probe skip filters both cases | fixed | `test_probe_agrees_with_a_direct_seatbelt_start` runs in a direct and a nested pane and compares the probe with an independent `sandbox-exec` start. |
| Marker outside the write root | fixed | The disabled-sandbox test writes `ran.txt` in the run `cwd/` and checks that C has no `ran.txt`. |
| Probe passes, real policy fails | fixed | R04-F9 test. |
| Bad plans skipped without a sandbox | fixed | `PlanTests` needs no sandbox. Zero-valued flags: `test_a_plan_run_refuses_every_run_flag_even_when_its_value_is_zero` (red: `--timeout 0` ran the plan). Same plan twice: `test_two_workers_running_the_same_plan_get_separate_runs`. |
| Evidence replacement, other state base, environment reads | fixed | R04-F1, R04-F2 and R04-F5 tests. |
| Daemon, cancellation, collector failure, scan failure, stderr limit, exact limit | fixed | R04-F3 and R04-F4 tests, `test_a_stderr_flood_alone_stops_the_run`, `test_output_of_exactly_the_limit_is_not_truncated`. |
| Network: Linux record only, 1 service | fixed | R04-F6 and R04-F14 tests. |
| Redaction oracle mirrors production; zip without length check | fixed | Literal encodings and random per-character encoders; each zip has a length assertion first. |
| Path cases: symlinks, in-place | fixed | Parent and final symlinks in `test_paths_outside_contaminated_and_short_secrets_are_refused`, `test_output_onto_a_final_symlink_replaces_the_link_and_not_its_target`, `test_in_place_redaction_replaces_the_input`. |
| Schema is its own oracle | fixed | `assert_valid_run` compares the printed record with the file, checks the mode and plan pair, bytes against the cap and the log size. The schema adds a bytes maximum, `redaction`, `capture_error` and `loopback_ports`. The local validator has no conditional keywords, so the mode and plan pair is a test check, not a schema rule. |

## Requests to other units

Sent to the orchestrator: `roles/observer.md`, `app_roles._observer_section` and `references/threat-model.md` still name `allow_loopback` and the old read and write policy.
