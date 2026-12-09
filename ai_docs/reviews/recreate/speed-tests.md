# Wait time inside the `app-recreate` tests

## Summary

- The serial suite ran 1015 tests in 1207 s on commit `34be47730`. All tests passed.
- The suite is CPU bound. It is not a wait problem. `/usr/bin/time -l` shows 939 s user and 160 s system CPU for the process and its children.
- 4873 child starts of `recreate.py` take 1144 s of the 1207 s (95 %). 789 of 1015 tests start at least 1 child.
- One child start costs 0.25 s. About 0.13 s of that is the compile of about 70 library modules from source, because no bytecode cache is used.
- Sleeps take 21.9 s in total. Real Chrome takes 8.1 s. Git takes 6.7 s. Module imports take 0.7 s. No test class has a `setUpClass`.
- 1 correction is `safe`: C1, a warmed bytecode folder for the children. It halves the time of each measured file. The estimate for the full serial suite is a saving of about 600 s.
- 8 corrections are `not safe`. 2 of them are product causes that I report and do not change.

The premise of the ticket was "33 s of CPU time, thus the tests wait". That number counts the parent process only. The children use the CPU, so a parallel runner (ticket `S1.md`) gets at most the core count as a speedup, and C1 helps the parallel run as much as the serial run.

## Method

1. A timing script outside the tree (appendix A) runs the same discovery as `python3 -B -m unittest discover -s tests/skills/app-recreate -p 'test_*.py'`.
2. It records the wall time of each test (from `startTest` to `stopTest`), of each outermost `setUp`, of each `setUpClass` and of each module import.
3. It wraps `subprocess.Popen` and records each child: its kind (`python recreate.py`, `git commit`, `google-chrome`, ...), the test that started it, and the time from start to exit.
4. It wraps `time.sleep` and adds each sleep to the current test. `Popen.wait(timeout=...)` sleeps in a loop, so a wait with a time limit counts as sleep.
5. I ran the full suite 1 time only, in the task worktree on `34be47730`. Each proof after that runs 1 file at a time.
6. The sum of the test times is 1206.8 s. The full wall time is 1207.6 s. The difference, 0.8 s, is the discovery and the module imports.

Run it again from the repository root:

```sh
python3 -B <script> tests/skills/app-recreate 'test_*.py' <out.json>
python3 -B <script> tests/skills/app-recreate test_clean_ids.py <out.json>
```

## Table 1: the 40 slowest tests

The child seconds are the sum of the run time of each child `recreate.py`. A test that runs children at the same time can show more child seconds than test seconds.

| # | Test | Seconds | `recreate.py` children | Child seconds | Sleep seconds |
| --- | --- | --- | --- | --- | --- |
| 1 | `test_clean_ids.TestNoCapabilityIdOnTheCleanSide.test_no_d_or_k_file_brief_package_or_export_holds_a_capability_id` | 17.5 | 43 | 17.0 | 0.0 |
| 2 | `test_clean_ids.TestNoCapabilityIdOnTheCleanSide.test_the_unit_folders_are_the_clean_ids` | 17.3 | 43 | 17.0 | 0.0 |
| 3 | `test_handoff_leakage.HandoffLeakageTest.test_prose_leaks_are_blocked_and_quarantined` | 16.2 | 58 | 15.9 | 0.0 |
| 4 | `test_clean_ids.TestOperatorViews.test_the_report_shows_the_capability_id_the_clean_id_and_the_title` | 16.1 | 43 | 15.7 | 0.0 |
| 5 | `test_handoff_leakage.HandoffLeakageTest.test_payload_and_scenario_leaks_are_blocked_and_quarantined` | 15.4 | 50 | 15.1 | 0.0 |
| 6 | `test_handoff_leakage.HandoffLeakageTest.test_contract_refusals` | 12.6 | 36 | 12.4 | 0.0 |
| 7 | `test_e2e_pipeline.TestRolePipeline.test_acquire_to_compare_through_every_stage` | 10.6 | 47 | 10.4 | 0.0 |
| 8 | `test_parallel_roles.StatusTest.test_next_follows_the_waves_across_restarts` | 10.4 | 56 | 10.1 | 0.0 |
| 9 | `test_import_graph.ImportGraphTest.test_imports_inside_comments_and_strings_make_no_edges` | 10.3 | 45 | 10.0 | 0.0 |
| 10 | `test_import_graph.ImportGraphTest.test_real_local_imports_resolve_in_every_language_family` | 9.9 | 45 | 9.6 | 0.0 |
| 11 | `test_next_verify_audit.EndStepTest.test_compare_is_the_last_row_after_an_export_only` | 7.8 | 40 | 7.6 | 0.0 |
| 12 | `test_next_verify_audit.EndStepTest.test_report_comes_after_the_last_unit_then_export` | 7.3 | 38 | 7.2 | 0.0 |
| 13 | `test_next_verify_audit.EndStepTest.test_a_new_verify_record_makes_the_report_due_again` | 6.9 | 34 | 6.8 | 0.0 |
| 14 | `test_next_verify_audit.FixLoopTest.test_needs_fix_lists_the_fix_writer_then_a_reviewer_then_verify` | 6.9 | 36 | 6.7 | 0.0 |
| 15 | `test_next_verify_audit.DependencyTest.test_an_upstream_change_stops_its_dependent` | 6.8 | 33 | 6.6 | 0.0 |
| 16 | `test_next_verify_audit.FixLoopTest.test_a_failed_review_after_a_fix_gets_its_own_rounds` | 6.7 | 35 | 6.5 | 0.0 |
| 17 | `test_parallel_roles.StatusTest.test_failed_unit_blocks_only_its_dependents` | 6.7 | 35 | 6.5 | 0.0 |
| 18 | `test_next_verify_audit.EndStepTest.test_a_staged_export_is_an_operator_step` | 6.6 | 34 | 6.5 | 0.0 |
| 19 | `test_next_verify_audit.EndStepTest.test_no_export_when_no_unit_passed` | 6.6 | 34 | 6.4 | 0.0 |
| 20 | `test_next_verify_audit.StandinNextTest.test_the_standin_rows_lead_from_the_captures_to_the_published_bundle` | 6.6 | 33 | 6.4 | 0.0 |
| 21 | `test_next_verify_audit.EndStepTest.test_no_report_while_a_unit_is_not_final` | 6.6 | 34 | 6.4 | 0.0 |
| 22 | `test_handoff_leakage.HandoffLeakageTest.test_scan_time_grows_linearly_with_the_input` | 6.5 | 0 | 0.0 | 0.0 |
| 23 | `test_next_verify_audit.DependencyTest.test_a_dependent_starts_only_after_its_upstream_passed_gate2` | 6.4 | 31 | 6.2 | 0.0 |
| 24 | `test_triage_gate1.TestGate1Decision.test_destination_inside_multi_herdr_is_refused` | 6.4 | 35 | 6.2 | 0.0 |
| 25 | `test_export_incremental.TestDestinationGit.test_write_failure_restores_the_destination` | 6.1 | 19 | 5.9 | 0.0 |
| 26 | `test_next_verify_audit.FreshnessTest.test_a_review_in_the_same_second_as_verify_makes_the_record_stale` | 6.0 | 30 | 5.9 | 0.0 |
| 27 | `test_next_verify_audit.FixLoopTest.test_a_reviewer_that_writes_no_new_review_does_not_settle` | 5.9 | 31 | 5.8 | 0.0 |
| 28 | `test_parallel_roles.DomainTest.test_a_clean_role_that_changes_controller_evidence_halts_the_task` | 5.8 | 29 | 5.7 | 0.0 |
| 29 | `test_parallel_roles.StatusTest.test_a_unit_incident_is_final_and_the_report_follows` | 5.7 | 29 | 5.5 | 0.0 |
| 30 | `test_next_verify_audit.VerifyStepTest.test_a_scaffold_change_needs_a_new_review_and_makes_unit_records_stale` | 5.6 | 28 | 5.4 | 0.0 |
| 31 | `test_next_verify_audit.FreshnessTest.test_a_new_handoff_of_the_spec_makes_the_record_stale` | 5.6 | 28 | 5.4 | 0.0 |
| 32 | `test_next_verify_audit.FixLoopTest.test_an_output_changed_after_the_review_needs_a_new_review` | 5.5 | 29 | 5.4 | 0.0 |
| 33 | `test_next_verify_audit.VerifyStepTest.test_a_passed_unit_has_no_step_and_its_dependents_continue` | 5.5 | 27 | 5.4 | 0.0 |
| 34 | `test_next_verify_audit.FixLoopTest.test_a_fix_writer_that_stopped_is_listed_again_with_the_fix_list` | 5.4 | 28 | 5.3 | 0.0 |
| 35 | `test_next_verify_audit.VerifyStepTest.test_an_unverified_unit_goes_back_to_the_operator` | 5.3 | 27 | 5.1 | 0.0 |
| 36 | `test_parallel_roles.DomainTest.test_out_of_set_write_makes_a_unit_incident_only` | 5.2 | 27 | 5.1 | 0.0 |
| 37 | `test_next_verify_audit.VerifyStepTest.test_status_and_next_list_the_same_steps` | 5.2 | 27 | 5.1 | 0.0 |
| 38 | `test_next_verify_audit.FixLoopTest.test_a_review_changed_after_its_role_ended_is_not_used` | 5.2 | 27 | 5.1 | 0.0 |
| 39 | `test_next_verify_audit.FixLoopTest.test_a_failed_unit_stops_and_blocks_its_dependents` | 5.2 | 27 | 5.1 | 0.0 |
| 40 | `test_scaffold_unit.ScaffoldNextTest.test_capability_units_are_blocked_when_the_scaffold_failed` | 5.2 | 27 | 5.1 | 0.0 |

The 40 tests take 319.5 s, 26 % of the suite. 39 of them spend more than 95 % of their time in child `recreate.py` runs.

## Table 2: the time of each file

| File | Tests | Seconds | Import seconds | `setUp` seconds | `recreate.py` children | Child seconds |
| --- | --- | --- | --- | --- | --- | --- |
| `test_next_verify_audit.py` | 49 | 196.2 | 0.03 | 0.2 | 987 | 190.9 |
| `test_parallel_roles.py` | 50 | 124.8 | 0.00 | 0.3 | 610 | 122.6 |
| `test_e2e_pipeline.py` | 42 | 114.5 | 0.00 | 13.5 | 411 | 108.4 |
| `test_handoff_leakage.py` | 93 | 111.2 | 0.01 | 1.0 | 352 | 120.9 |
| `test_export_incremental.py` | 28 | 100.9 | 0.00 | 1.1 | 452 | 96.9 |
| `test_triage_gate1.py` | 69 | 93.8 | 0.00 | 0.0 | 463 | 89.4 |
| `test_clean_ids.py` | 20 | 76.1 | 0.00 | 6.7 | 198 | 73.2 |
| `test_standin.py` | 108 | 61.2 | 0.00 | 0.2 | 221 | 59.4 |
| `test_scaffold_unit.py` | 20 | 49.4 | 0.00 | 1.1 | 250 | 47.9 |
| `test_gate2_isolation.py` | 58 | 46.0 | 0.21 | 12.1 | 146 | 43.5 |
| `test_web_observe.py` | 81 | 32.9 | 0.01 | 0.3 | 87 | 27.2 |
| `test_runner_redact.py` | 62 | 31.9 | 0.21 | 0.1 | 95 | 29.3 |
| `test_cdp_client.py` | 109 | 31.2 | 0.01 | 0.1 | 23 | 4.4 |
| `test_import_graph.py` | 29 | 30.7 | 0.00 | 0.0 | 129 | 28.6 |
| `test_capability_discovery.py` | 46 | 29.8 | 0.00 | 0.0 | 153 | 30.0 |
| `test_authority.py` | 23 | 27.6 | 0.18 | 6.1 | 122 | 25.8 |
| `test_acquire_to_capabilities.py` | 58 | 20.9 | 0.04 | 0.0 | 74 | 18.6 |
| `test_compare.py` | 18 | 11.7 | 0.00 | 0.0 | 39 | 11.5 |
| `test_copied_text.py` | 27 | 10.6 | 0.00 | 0.1 | 33 | 10.1 |
| `test_triage_precision.py` | 20 | 5.4 | 0.00 | 0.0 | 28 | 5.2 |
| `test_repo_rules.py` | 5 | 0.0 | 0.00 | 0.0 | 0 | 0.0 |
| Sum | 1015 | 1206.8 | 0.72 | 43.2 | 4873 | 1143.8 |

The `setUp` seconds are part of the test seconds. The `setUp` time of `test_e2e_pipeline.py`, `test_gate2_isolation.py`, `test_clean_ids.py` and `test_authority.py` is child `recreate.py` runs too.

## The cost of 1 child start

Measured with 15 runs each, median, while the machine ran other checks:

| Command | Median seconds |
| --- | --- |
| `python3 -I -B -c pass` | 0.011 |
| `python3 -I -B recreate.py --help` | 0.19 to 0.21 |
| the same, with a warmed `-X pycache_prefix` folder | 0.088 |
| import of `cmd_status` only, with a warmed folder | 0.100 |
| import of all 24 `cmd_*` modules, with a warmed folder | 0.108 |

A profile of 1 start shows where the 0.2 s goes:

1. 0.07 to 0.10 s: `compile()` of about 70 library modules from source. `base.py:130` passes `-B` and `recreate.py:14` sets `sys.dont_write_bytecode`. No `__pycache__` exists, so each start compiles each module again.
2. About 0.05 s: 775 `re.compile` calls at module import, in `intakelib/sweep.py`, `intakelib/recreate/tokenizer.py`, `recreate.py` (argparse), `intakelib/supply.py`, `acquire_app.py`, `app_scan.py`, `gate2.py`, `redact.py` and others.
3. About 0.01 s: 71 generated class bodies (`dataclass`, `namedtuple`).
4. The rest: the interpreter start, the import of extension modules and the work of the command.

## Causes and corrections

| ID | Cause | File and line | Tests | Seconds | Correction | Risk to test quality | State |
| --- | --- | --- | --- | --- | --- | --- | --- |
| C1 | Each child `recreate.py` compiles about 70 library modules from source, because the children run with `-B` and no cache exists | `tests/skills/app-recreate/base.py:130`, `skills/app-recreate/scripts/recreate.py:14` | 789 | about 630 (0.13 s x 4873 children) | `base.py` makes a temporary bytecode folder, warms it 1 time per process, and gives children `-X pycache_prefix=<folder>` | Low. The child runs the same source with the same `-I -B` flags. Python checks each cached file against the source size and time. No file is written into `skills/`. The tests that check for stray `.pyc` files pass | safe |
| C2 | Each child imports all 24 command modules and compiles 775 regular expressions at import | `skills/app-recreate/scripts/recreate.py:31` to `:37`, the module-level `re.compile` calls of 10 or more library modules | 789 | about 240 (0.05 s x 4873) | Compile the patterns at first use, in product code. A lazy import of 1 command saves only 0.01 s, because `cmd_status` imports most modules | Product code, not a test file. The change keeps behavior, but it touches 10 or more product modules and needs its own ticket and review | not safe |
| C3 | The fixture state is built through 20 to 58 CLI children per test | `test_next_verify_audit.py:31` (`Gate2NextCase` and its helpers), `test_parallel_roles.py:156` (`cli`, `spawn`), `test_clean_ids.py`, `test_handoff_leakage.py`, `test_e2e_pipeline.py` | 69 | 454.5 child seconds; this time is inside C1 and C2 | Build the fixture once per class and copy it, or call the commands in process | High. The task folder holds absolute paths and a state base secret, so a copy is not the same state. An in-process call shares module state, environment, working folder and `sys.exit` with the test | not safe |
| C4 | Fixed lock-hold windows: the test holds a lock and checks that the child still waits | `test_triage_gate1.py:136` (`HELD_SECONDS = 1.5`, used at `:839` and `:887`); `test_gate2_isolation.py:1015` (`time.sleep(2)`, after T-119) | 5 | 9.5 | A shorter window | A shorter window weakens the proof that the child reached the lock wait before the release | not safe |
| C5 | A product grace time limit always expires in 1 test | `skills/skill-intake/scripts/intakelib/recreate/runner.py:37` (`GRACE = 2.0`), `test_runner_redact.py:532` | 1 | 2.0 | None. This is a product time limit of a refusal | Step 6 forbids a change of it | not safe |
| C6 | A timing test measures that the scan time grows linearly | `test_handoff_leakage.py:657` | 1 | 6.5 | A smaller input | A smaller input makes the linear measure noisy and weak | not safe |
| C7 | Real Chrome starts | `test_cdp_client.py` (8 tests of `LifecycleTest`, 4 of `RealChromeTest`, 2 of `EndpointTest`) | 14 | 8.1 in Chrome processes | None | The tests examine the Chrome boundary | not safe |
| C8 | Deadline and poll sleeps in the CDP client tests and in `cdp.py` | `test_cdp_client.py:281`, `:348`, `:558`, `:695`, `:783`, `:1227`, `:1694`; `cdp.py:1310`, `:1402`, `:1440` | 109 | 8.5 | Shorter sleeps | The tests examine deadlines, a trickle endpoint and lock expiry, so the sleeps are the inputs | not safe |
| C9 | A new git repository for each test | `base.py:43` (`git_repo`) and its callers in `test_acquire_to_capabilities.py`, `test_e2e_pipeline.py`, `test_export_incremental.py` | 118 | 6.7 (615 git children) | 1 repository per class | Tests that write to the repository then share state. The saving is less than 7 s | not safe |

Totals: 1 row is `safe`, 8 rows are `not safe`.

Top 5 causes by seconds:

1. C1: about 630 s.
2. C3: 454.5 child seconds, inside C1 and C2.
3. C2: about 240 s.
4. C4: 9.5 s.
5. C8: 8.5 s.

## Proof of C1

The proof ran in a scratch worktree on `6f4eb0c48`, the tip of `fleet/recreate` at that time. That commit has more tests in `test_compare.py` (30) than `34be47730` (18). The machine ran other finish checks at the same time (load average 6 to 11), so I ran 2 files with before and after runs interleaved.

| File | Before (s) | After (s) |
| --- | --- | --- |
| `test_compare.py`, run 1 | 25.2 | 13.0 |
| `test_compare.py`, run 2 | 21.2 | 10.3 |
| `test_clean_ids.py`, run 1 | 51.0 | 24.2 |
| `test_clean_ids.py`, run 2 | 41.4 | 22.0 |
| `test_import_graph.py` | 32.0 | 29.4 |
| `test_next_verify_audit.py` | 254.3 | 103.5 |

- The mean child time in the interleaved runs is 0.249 s before (530 children) and 0.119 s after (534 children).
- All tests of these files pass after the change. `test_repo_rules.py` (5 tests), `test_acquire_to_capabilities.py` (58 tests) and `test_gate2_isolation.py` (58 tests) also pass after the change. These 3 files check that no `.pyc` file or `__pycache__` folder appears in `skills/`.
- After the runs, no `__pycache__` folder exists in the tree, and no `recreate-pyc-*` folder stays in `$TMPDIR`.
- The estimate for the full serial suite is 0.13 s x about 4700 children = about 600 s. 11 launch lines start a child `recreate.py` without `run_recreate`, so they keep the old cost. They are listed below.

The diff, against `tests/skills/app-recreate/base.py` on `6f4eb0c48`. The file is the same on `34be47730`:

```diff
diff --git a/tests/skills/app-recreate/base.py b/tests/skills/app-recreate/base.py
index 40a8d2c25..715c0133e 100644
--- a/tests/skills/app-recreate/base.py
+++ b/tests/skills/app-recreate/base.py
@@ -1,7 +1,9 @@
 from __future__ import annotations
 
+import atexit
 import json
 import os
+import shutil
 import subprocess
 import sys
 import tempfile
@@ -17,9 +19,17 @@ RECREATE = APP_SKILL / "scripts" / "recreate.py"
 INTAKE_SCRIPTS = SKILLS / "skill-intake" / "scripts"
 FLEET_ENV = ("HORCH_ROLE", "HORCH_RECORD_ID", "HERDR_PANE_ID", "HC_TERMINAL_ID", "HORCH_RUN_ID")
 GIT_ID = ("-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid", "-c", "commit.gpgsign=false")
+BYTECODE = Path(tempfile.mkdtemp(prefix="recreate-pyc-"))
+CHILD_PYTHON = (sys.executable, "-X", f"pycache_prefix={BYTECODE}")
+WARM = ("import importlib, pathlib, sys\n"
+        "sys.path.insert(0, sys.argv[1])\n"
+        "for p in sorted(pathlib.Path(sys.argv[1], 'intakelib', 'recreate').glob('[!_]*.py')):\n"
+        "    importlib.import_module('intakelib.recreate.' + p.stem)\n")
 
 if str(INTAKE_SCRIPTS) not in sys.path:
     sys.path.insert(0, str(INTAKE_SCRIPTS))
+atexit.register(shutil.rmtree, BYTECODE, True)
+subprocess.run([*CHILD_PYTHON, "-I", "-c", WARM, str(INTAKE_SCRIPTS)], check=True, capture_output=True, timeout=120)
 
 
 def write_files(root: Path, files: dict[str, str | bytes]) -> Path:
@@ -127,7 +137,7 @@ class RecreateTestCase(unittest.TestCase):
         full_env = self.child_env()
         full_env.update(env or {})
         return subprocess.run(
-            [sys.executable, "-I", "-B", str(script), *args],
+            [*CHILD_PYTHON, "-I", "-B", str(script), *args],
             capture_output=True,
             text=True,
             env=full_env,
```

How the correction works:

1. The warm child runs without `-B`. It imports every `intakelib.recreate` module, so Python writes the bytecode of these modules and of each standard library module that they import into the folder.
2. `-X pycache_prefix` moves every cache lookup into the folder, the standard library too. Thus the warm step must import the standard library modules as well. Only 2 imports in the library sit inside a function (`opaque.py` imports `sweep`, `cdp.py` imports `fcntl`), so the warm step covers almost all of them.
3. `-X` is not an environment variable, so `-I` does not remove it.
4. The parent makes 1 folder per process. Under the parallel runner of `S1.md`, each file process warms its own folder in about 0.3 s.

Rules for the worker that applies C1:

- Do not use `compileall -j0` to warm the folder. Its worker processes do not get `-X pycache_prefix` and write `__pycache__` folders into `skills/skill-intake/scripts/`. I made this mistake 1 time in the scratch worktree and deleted the 3 folders.
- A stray `__pycache__` folder in `skills/skill-intake/scripts/` makes the children read cached bytecode even with `-B`. It hides the cost of C1: with stray caches, `test_clean_ids.py` took 22.5 s, and without them 69.9 s. Check that no such folder exists before a before-and-after measure.

These launch lines start a child `recreate.py` directly and do not use `run_recreate`. They can take `*CHILD_PYTHON` in place of `sys.executable` in a later step. I did not measure or prove them:

- `test_capability_discovery.py:580`
- `test_gate2_isolation.py:216` and `:1012` (after T-119)
- `test_handoff_leakage.py:681`
- `test_parallel_roles.py:161`
- `test_runner_redact.py:44`, `:544` and `:907`
- `test_standin.py:212`
- `test_triage_gate1.py:827`

Do not change `test_runner_redact.py:177`. It starts the child behind a sandbox prefix, and the sandbox can refuse reads of the bytecode folder.

## Appendix A: the timing script

```python
import json
import os
import subprocess
import sys
import threading
import time
import unittest
from collections import defaultdict
from pathlib import Path

CURRENT = ["<startup>"]
STATS = defaultdict(lambda: {"sleep": 0.0, "sleep_n": 0, "procs": defaultdict(lambda: [0, 0.0]), "setup": 0.0})
LOCK = threading.Lock()

_sleep = time.sleep


def timed_sleep(s):
    t0 = time.perf_counter()
    try:
        _sleep(s)
    finally:
        with LOCK:
            st = STATS[CURRENT[0]]
            st["sleep"] += time.perf_counter() - t0
            st["sleep_n"] += 1


time.sleep = timed_sleep


def kind_of(args):
    if isinstance(args, (str, bytes)):
        argv = [args if isinstance(args, str) else args.decode()]
    else:
        argv = [os.fspath(a) if not isinstance(a, bytes) else a.decode() for a in args]
    if not argv:
        return "?"
    base = os.path.basename(argv[0])
    if base.startswith("python") or argv[0] == sys.executable:
        rest = [a for a in argv[1:] if not a.startswith("-") or a == "-c" or a == "-m"]
        if rest and rest[0] == "-c":
            return "python -c"
        if rest and rest[0] == "-m":
            return "python -m " + (rest[1] if len(rest) > 1 else "")
        return "python " + (os.path.basename(rest[0]) if rest else "")
    if base == "git":
        sub = [a for a in argv[1:] if not a.startswith("-") and "=" not in a]
        return "git " + (sub[0] if sub else "")
    return base


_init = subprocess.Popen.__init__
_wait = subprocess.Popen.wait
_poll = subprocess.Popen.poll


def rec(self):
    if getattr(self, "_s2_done", True):
        return
    if self.returncode is None:
        return
    self._s2_done = True
    with LOCK:
        cell = STATS[self._s2_owner]["procs"][self._s2_kind]
        cell[0] += 1
        cell[1] += time.perf_counter() - self._s2_t0


def p_init(self, args, *a, **k):
    self._s2_done = True
    _init(self, args, *a, **k)
    self._s2_t0 = time.perf_counter()
    self._s2_kind = kind_of(args)
    self._s2_owner = CURRENT[0]
    self._s2_done = False


def p_wait(self, *a, **k):
    try:
        return _wait(self, *a, **k)
    finally:
        rec(self)


def p_poll(self, *a, **k):
    try:
        return _poll(self, *a, **k)
    finally:
        rec(self)


subprocess.Popen.__init__ = p_init
subprocess.Popen.wait = p_wait
subprocess.Popen.poll = p_poll

IMPORTS = {}
CLASS_SETUP = {}
WRAPPED = set()
SETUP_WRAPPED = set()
DEPTH = [0]


class Loader(unittest.TestLoader):
    def _get_module_from_name(self, name):
        CURRENT[0] = f"<import {name}>"
        t0 = time.perf_counter()
        try:
            return super()._get_module_from_name(name)
        finally:
            IMPORTS[name] = time.perf_counter() - t0


def wrap_class(cls):
    if cls in WRAPPED:
        return
    WRAPPED.add(cls)
    for klass in cls.__mro__:
        if "setUp" in klass.__dict__ and klass not in SETUP_WRAPPED and klass is not unittest.TestCase:
            SETUP_WRAPPED.add(klass)
            orig_setup = klass.__dict__["setUp"]

            def setUp(self, _o=orig_setup):
                DEPTH[0] += 1
                t0 = time.perf_counter()
                try:
                    _o(self)
                finally:
                    DEPTH[0] -= 1
                    if DEPTH[0] == 0:
                        with LOCK:
                            STATS[self.id()]["setup"] += time.perf_counter() - t0

            klass.setUp = setUp
    orig_scu = cls.__dict__.get("setUpClass")
    if orig_scu is not None:
        func = orig_scu.__func__

        def setUpClass(klass, _f=func, _c=cls):
            key = f"<setUpClass {_c.__module__}.{_c.__qualname__}>"
            CURRENT[0] = key
            t0 = time.perf_counter()
            try:
                _f(klass)
            finally:
                CLASS_SETUP[key] = time.perf_counter() - t0

        cls.setUpClass = classmethod(setUpClass)


def walk(suite):
    for t in suite:
        if isinstance(t, unittest.TestSuite):
            yield from walk(t)
        else:
            yield t


class Result(unittest.TextTestResult):
    def __init__(self, *a, **k):
        super().__init__(*a, **k)
        self.times = {}
        self.outcome = {}

    def startTest(self, test):
        CURRENT[0] = test.id()
        self._t0 = time.perf_counter()
        super().startTest(test)

    def stopTest(self, test):
        self.times[test.id()] = time.perf_counter() - self._t0
        super().stopTest(test)
        CURRENT[0] = f"<between after {test.id()}>"

    def addError(self, test, err):
        self.outcome[test.id()] = "error"
        super().addError(test, err)

    def addFailure(self, test, err):
        self.outcome[test.id()] = "fail"
        super().addFailure(test, err)

    def addSkip(self, test, reason):
        self.outcome[test.id()] = "skip"
        super().addSkip(test, reason)


def main():
    start_dir, pattern, out = sys.argv[1], sys.argv[2], sys.argv[3]
    t_all = time.perf_counter()
    loader = Loader()
    suite = loader.discover(start_dir, pattern=pattern)
    for t in walk(suite):
        wrap_class(type(t))
    runner = unittest.TextTestRunner(resultclass=Result, verbosity=1, stream=sys.stderr)
    res = runner.run(suite)
    wall = time.perf_counter() - t_all
    data = {
        "wall": wall,
        "tests_run": res.testsRun,
        "failures": len(res.failures),
        "errors": len(res.errors),
        "imports": IMPORTS,
        "class_setup": CLASS_SETUP,
        "tests": res.times,
        "outcome": res.outcome,
        "stats": {k: {"sleep": v["sleep"], "sleep_n": v["sleep_n"], "setup": v["setup"],
                      "procs": {pk: pv for pk, pv in v["procs"].items()}} for k, v in STATS.items()},
        "fail_ids": [t.id() for t, _ in res.failures + res.errors],
    }
    Path(out).write_text(json.dumps(data, indent=1))
    print(f"wall {wall:.1f}s tests {res.testsRun}", file=sys.stderr)


main()
```

After C1, `kind_of` names the child `python recreate-pyc-<random>`, because it reads the `-X` value as the script. Count both names when you compare.
