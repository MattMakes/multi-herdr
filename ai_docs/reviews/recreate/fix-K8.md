# K8: fix report for W07-F1 (the stop signal of `standin test`)

Files: `skills/skill-intake/scripts/intakelib/recreate/cmd_standin.py`, `tests/skills/app-recreate/test_standin.py`.

| Item | Result | Evidence |
| --- | --- | --- |
| 1. W07-F1: a stop at cleanup entry skips the teardown and returns 143 while the child runs | fixed | The handler `Stop.handle` only sets `arrived`. It never raises. `_wait` polls the child every 0.05 s and leaves when `arrived` is set. `_run_child` has 1 `finally` from before `_start` to after `proc.wait()`, and it does not start a child after a stop. A second stop during the teardown only sets `arrived` again. `_end_children` raises `TaskError` (exit 2) with "could not confirm that the process group of the test command is gone" when `runner.teardown` reports `failed`. `_test` prints the "stopped" line and returns 143 only after the cleanup returned. The `held`/`pending` flags, `hold()` and the module-global `STOP` are removed. The `Stop` object is now a field of `TestRun`. Tests: `IsolationTest.test_sigterm_while_the_test_command_starts_or_ends_leaves_no_child`, `IsolationTest.test_a_teardown_that_cannot_confirm_the_group_is_gone_is_an_error`. |
| 2. Tests: a stop at each point, and the same rule for each other handler that raises | fixed | `test_sigterm_while_the_test_command_starts_or_ends_leaves_no_child` sends the stop at 6 points: `before-start`, `while-start` (after `Popen`, before the cleanup list holds the child), `running`, `cleanup-entry` (the reviewer case, with the in-process `FakeChild`), `inside-cleanup`, and 2 stops in a row at `while-start`, `cleanup-entry` and `inside-cleanup`. Each case asserts exit 143, 1 teardown for each started child, and a reaped child. Before the fix, the 3 `cleanup-entry` cases failed with 0 teardown calls, and the unconfirmed case returned 143 and 124. Other handlers: SIGINT used the default handler, which raises `KeyboardInterrupt`; `standin test` now records SIGINT with the same `Stop` (also 143), and the `cleanup-entry` SIGINT case covers it. `standin serve` used `_interrupt`, which raised; a second SIGTERM in `server_close` escaped as a traceback. `serve` now runs `serve_forever` in a thread and waits on the same `Stop`. Test: `IsolationTest.test_two_stops_while_serve_runs_and_closes_end_it_with_exit_zero` (red before: `KeyboardInterrupt` out of `_serve`). `standin.py` has no signal handler. Stress: the 4 stop tests passed 10 of 10 runs. |

## Known limits

- A stop that arrives before `_test` installs the handler (during the bundle load and the argument checks) uses the default action and ends the command. No child exists at that time.
- When the teardown cannot confirm that the group is gone, the command does not wait for the child, because the wait can block. It exits 2 with the reason.
- The same unconfirmed-cleanup refusal now applies to a run that ends without a stop. Before, that run returned the exit code of the test command and ignored the teardown report.
- SIGKILL to `standin test` cannot be handled. The child runs in its own session and can survive it.

## Change for the skill text (not in the Own list)

`skills/app-recreate/references/web-observation.md`, lines 166 to 168, now say:

```
  seconds), 143 when `standin test` itself gets SIGTERM, and 2 for a bad
  bundle, a command that does not exist or a host where `sandbox-exec` cannot
  start.
```

They must say:

```
  seconds), 143 when `standin test` itself gets SIGTERM or SIGINT, and 2 for
  a bad bundle, a command that does not exist, a host where `sandbox-exec`
  cannot start, or a cleanup that cannot confirm that the process group of
  the test command is gone.
```
