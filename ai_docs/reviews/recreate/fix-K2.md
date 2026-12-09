# fix-K2: stand-in checked endpoints, request target, stop signal, manual rebuild

Branch: `fleet/recreate-T191-k2-corrections-after-the-verification-of`. Tests are in `tests/skills/app-recreate/`.

| Item | Result | Evidence |
| --- | --- | --- |
| W07-F2 | fixed | The build record claim of each replay step now holds the endpoint templates that its origin, method and path match (`standin._step_claim`). Publish refuses a draft whose step calls another endpoint, with no rename map. A changed identifier in the same template still publishes. Tests: `test_standin.EvidenceTest.test_publish_refuses_a_checked_step_that_calls_another_endpoint` (subtests `/api/config` and `/api/unrecorded`, both failed before), `test_standin.EvidenceTest.test_publish_accepts_a_sanitizer_change_of_an_identifier_in_the_target`. |
| X04-F1 | fixed | `standin.request_target` is the 1 reader of a request target: it splits path and query and collapses a leading run of slashes, as `http.server` does. Build (`split_url`, `Exchange.path`), validation (`_path`, `_query_only`) and replay and serve (`Store.control`, `Store._route`, `Handler._target`, `_resource_of`) call it. The schema refuses a target that starts with `//`. Test: `test_standin.ContractTest.test_a_target_with_a_leading_double_slash_builds_and_replays` (failed before with the uncaught `SchemaFailure`). |
| W07-F1 | fixed | `cmd_standin.Stop` replaces `_interrupt_once`. `_run_child` holds SIGTERM while `_start` runs, and `_end_children` holds it while the cleanup runs. Each then raises the held stop. The child handle is in the cleanup list before any stop can raise. Test: `test_standin.IsolationTest.test_sigterm_while_the_test_command_starts_or_ends_leaves_no_child`, subtests `after-start` (SIGTERM after the child starts, before `_start` returns) and `before-teardown` (SIGTERM at the start of the cleanup block). Both subtests failed before with a live child and exit 143. |
| X03-F1 | fixed | `standin.build` refuses under `state.transition`, before it withdraws a bundle, while a role is active, with the role names and exit 2. `standin.active_roles(workers)` is the 1 predicate: `cmd_status.standin_actions` calls it for the board. `references/web-observation.md` tells the controller to wait until the active roles settle. Tests: `test_standin.RebuildTest.test_a_build_while_a_role_runs_is_refused_and_changes_nothing`, `test_next_verify_audit.StandinAdmissionTest.test_a_manual_build_while_an_independent_writer_runs_is_refused_and_no_incident` (both failed before: the build exited 0). |

## Changes that other units must know

- `test_next_verify_audit.StandinAdmissionTest.test_a_publication_while_an_independent_writer_runs_is_no_incident` now spawns the writer after build and sanitize. A build while the writer runs is now refused. Publish still runs while the writer runs.
- A build record that an earlier version wrote has the old claims digest. Publish refuses its draft until `standin build` runs again.
- `skills/app-recreate/roles/sanitizer.md` already says to keep the steps of each scenario. It does not name the endpoint template. No change is necessary for the refusal.
