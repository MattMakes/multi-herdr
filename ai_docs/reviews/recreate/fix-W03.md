# Fix table for W03 (third fix round, H03)

Branch `fleet/recreate-T158-h03-correct-the-findings-of-the-third`. Test files are in `tests/skills/app-recreate/`. Each `fixed` test failed before its correction (see "Red evidence").

## Findings of W03

| ID | Severity | Result | Evidence |
| --- | --- | --- | --- |
| W03-F1 | high, verified | fixed | `test_triage_precision.py::test_a_quoted_delimiter_or_a_shell_list_ends_the_network_call` (6 cases: quoted `(` in JS and Python, `&&`, `||`, a quoted `\|` then `\|`, an unclosed quote). `app_triage._call_args` honors quotes and backslash escapes, ends a shell command at an unquoted `&`, `\|` or `;`, and ends a command inside a host-language string at the closing quote. An unresolved boundary (unclosed call or quote) gives `unknown`, which needs acknowledgement. `test_a_value_inside_the_network_call_stays_malicious` adds 2 cases that stay malicious: a quoted `(` before `$(env)` and a shell command inside a Python string. |
| W03-F2 | high, verified | fixed | `test_triage_gate1.py::test_a_damaged_task_manifest_does_not_prevent_a_stop` (missing, truncated and changed `C/task.json`; the stop exits 4, and after a restore of the file `gate1 --check` refuses with `stopped`). `cmd_gate1` finds the task with `state.locate` (the folder name, the `contaminated` parent and the authority root), not with the manifest. `gate1.decide` reads the manifest only through `trust_manifest` inside the transition lock. `test_a_stop_needs_a_task_folder_with_an_authority_root` covers a folder with no authority root. |
| W03-F3 | medium, verified | fixed | `test_triage_gate1.py::test_check_refuses_a_corrupt_stored_decision` cases `no graph digest` and `other graph digest`. `graph_sha256` is in `gate1.STORED`, so a stored approval without it is refused. `_graph_bound` always reads the trusted graph and compares it with `graph_sha256`. Known limit: `--check` does not compare `graph_sha256` with the graph digest in the packet. Reason: the approval writes `graph_sha256` only after `gate1._graph` proved that the graph equals the packet graph, only the operator writes O, and the fixtures of 7 test files of other units bind a packet without `cycles`. |
| W03-F4 | medium, inferred | fixed | Reproduced: a sparse Git clone with only `docs/` on disk passed the guard. `test_triage_gate1.py::test_a_sparse_git_checkout_with_no_marker_on_disk_is_a_checkout` and `test_a_git_project_with_no_marker_in_its_head_is_not_a_checkout`. `gate1._tracks_markers` asks `git ls-tree HEAD` (through `export.git`, with its safe config) for the 3 markers in each folder with `.git` at or above the destination. A Git failure counts as a checkout (fail closed). Known limit: a folder without Git metadata that holds 1 marker file, for example its own `teammates/_template.md`, is still refused as a checkout. Reason: without Git metadata no other identity exists, and the refusal fails closed; the message names the folder. |
| W03-F5 | medium, inferred | fixed | Reproduced: a symlink at `<base>/operator`, `<base>/authority` or `<base>/contaminated` was followed. `test_authority.py::test_a_redirected_ancestor_of_a_trust_root_is_refused`. `authority.Place` now holds the state base and the root components; `_parent` opens the base, then each component with `O_NOFOLLOW`. A-entries are read and written through the same anchored path (they used `read_text` and `write_json` before). |
| W03-F6 | low, inferred | fixed | `test_triage_gate1.py::test_a_read_fault_after_the_audit_log_opens_is_a_refusal_at_triage_and_gate1` (EIO injected on the audit file only; triage gives `sweep/audit.jsonl cannot be read`, GATE 1 refuses, no decision is written). Same pattern in `state._read_secret`: `test_authority.py::test_a_read_fault_on_the_clean_id_secret_is_a_refusal`. |

## Carried rows of W03

| ID | Result | Evidence |
| --- | --- | --- |
| V03-F1 | fixed | The remaining ancestor case is W03-F5. |
| V03-F2 | fixed | The stored approval part is W03-F3. |
| V03-F3 | fixed | No change. W03 confirmed it. |
| V03-F4 | fixed | The damaged-manifest part is W03-F2. |
| V03-F5 | fixed | No change. W03 confirmed it. |
| V03-F6 | fixed | No change. W03 confirmed it. |
| V03-F7 | fixed | No change. W03 confirmed it. |
| V03-F8 | fixed | The graph digest part is W03-F3. |
| R03-F1 | fixed | No change. W03 confirmed it. |
| R03-F4 | fixed | The stop part is W03-F2. The delivery part is W11-F4, below. |
| R03-F5 | fixed | The markerless sparse checkout is W03-F4. |
| R03-F7 | fixed | The quoted delimiter and shell list parts are W03-F1. |
| R03-F8 | fixed | No change. W03 confirmed it. |
| R03-F9 | fixed | No change. W03 confirmed it. |
| R03-F11 | fixed | No change. W03 confirmed it. |

## Test quality items of W03

| ID | Result | Evidence |
| --- | --- | --- |
| TQ1 (`test_triage_gate1.py:857`) | fixed | `test_triage_curate_and_graph_wait_for_the_transition_lock` now asserts exit 0 and a stdout line for triage, graph and curate. This exposed a hidden crash: the fixture graph of `bind_graph` had no `units.edges`, and `graph` raised `KeyError`. The fixture now has `edges: []`. |
| TQ2 (`:947`) | fixed | `test_a_stop_needs_no_fresh_assessment` asserts the stop record and the diagnostic `GATE 1 is stopped, not approved`. |
| TQ3 (`:257`) | fixed | `test_never_acceptable_threats_abort_on_malicious_intent` binds a graph, asserts the packet has it, and asserts the refusal `GATE 1 is closed (gate1 'abort'`. |
| TQ4 (`:463`, `:1061`) | fixed | The sparse Git and restored-decision cases are the new tests of W03-F3 and W03-F4. |
| TQ5 (`test_authority.py:75`) | not a defect | The test checks path placement only, as W03 says. A live sandbox measurement needs a role sandbox, which a worker pane cannot start (Seatbelt does not nest). |

## Findings of other reports that name W03 files

| ID | Result | Evidence |
| --- | --- | --- |
| W02-F1 | fixed (authority part) | Reproduced: a stop after the C replace and before the A write left the file refused. `authority.record` writes in 3 steps: the A entry with the new digest and the optional key `previous` (the digest of the file that verified before), the C file, the A entry without `previous`. Tests: `test_authority.py::test_a_stop_between_the_writes_of_a_record_leaves_a_file_that_a_retry_reads` (stop at each of the 3 writes, then a retry record), `test_a_gate_reader_refuses_an_interrupted_record_and_names_the_retry`, `test_triage_gate1.py::test_a_gate_refuses_an_interrupted_record_of_the_capability_list`. New mechanism: 1 optional key in the existing A entry. Reason: a retry alone does not recover, because `graph` and `curate` read `C/capabilities.json` through `authority.check` before they write it. Rule (orchestrator): `check` and `trusted` refuse a record with `previous` unless the caller passes `retry=True`. Callers that must pass it are in `cmd_graph.py` and `cmd_curate.py` (other units; NOTE sent). |
| W02-F4 | not a defect in W03 files | Triage verifies the current quarantine bytes against the inventory at triage time (`app_triage.verify_quarantine`). Which bytes the graph parsed is decided in `graph.py` (W02 unit). |
| W04-F2 | fixed (state part) | `test_authority.py::test_a_state_base_inside_a_static_read_root_of_the_runner_is_refused`. `state.create` refuses a base inside any path of `runner.MAC_READ` or `runner.LINUX_READ` (real paths). Known limit: a base that an older version made inside such a root is not refused at load. Reason: the check runs at creation, as W04 proposed; such a base needs a move by the operator. |
| W04-F4 | known limit | Effect: a run folder replaced while `runner._write_record` waits for the transition lock can receive `run.json`, and the logs stay in the original folder. Reason: the correction needs `runner.py` to pass its pinned folder descriptor to the write, and `runner.py` is not a W03 file; I did not add an API that no caller uses. NOTE sent. |
| W06-F3 | fixed (authority part) | `test_authority.py::test_a_record_larger_than_the_reader_limit_keeps_the_last_trusted_file`. `authority.record` refuses a body over `MAX_BYTES` before any write, so the last trusted file stays readable. The task-wide limit of the merged fingerprint record is in `web_observe.py` (W06 unit). |
| W07-F9 | not a defect in W03 files | `authority.trusted` refuses repeated keys and invalid UTF-8, so GATE 2 fails closed on such a bundle; no wrong pass. Parser parity before publication is in `standin.py` (W07 unit). |
| W11-F4 | not a defect in W03 files | `gate1.decide` writes the stop inside `state.transition`. The race is in `export.py`: it must hold `state.transition` from its recheck of O through delivery (W11 unit). NOTE sent. |
| W13-F4 | not a defect in W03 files | Same cause and owner as W11-F4. |

## Red evidence

- W03-F1: 6 of 6 new cases returned `(True, 'critical', False)` before the correction.
- W03-F2: `missing` exited 2 with `not an intake task (no task.json)`; `truncated` exited 1 with a `JSONDecodeError` traceback.
- W03-F3: `no graph digest` exited 0 with `GATE 1 approved`.
- W03-F4: the sparse clone destination exited 0 with `GATE 1 approved`.
- W03-F5: all 3 redirected ancestors were read without a refusal.
- W03-F6: `OSError: [Errno 5]` escaped from `app_triage.run`.
- W02-F1: a stop at the second write gave `changed after the recreate step` on every later read.
- W06-F3: the oversized record was written without a refusal.
- W04-F2: `state.create` made the base inside the patched read root.

## Counts

34 rows: 28 fixed, 5 not a defect, 0 not reproduced, 1 known limit (W04-F4), 0 open. 3 fixed rows carry a known limit part (W03-F3, W03-F4, W04-F2).
