# Fix table of W10 (third review), unit GATE 2, copied-text check and the report

Branch `fleet/recreate-T165-h10-correct-the-findings-of-the-third`. Test files are under `tests/skills/app-recreate/`. `G` is `test_gate2_isolation.py`. W10-F2 and W13-F2 need the H06 commit `bb1e32837` (field `scripts[].originals`). H06 lands before H10.

## Findings of W10

| ID | Severity | Result | Evidence |
| --- | --- | --- | --- |
| W10-F1 | high | fixed | `G` `test_dependency_through_an_excluded_capability_waits_only_for_build_units`, `test_dependency_on_an_excluded_capability_alone_does_not_wait`. GATE 2 builds its `Graph` from `app_roles.plan(t, decision)["deps"]`, the same projected graph as role admission. Order, block propagation and upstream pins use it. `read_graph` and its 4 helpers are deleted. The 2 graph refusal tests now assert the plan reader's refusal text. |
| W10-F2 | high | fixed | `G` `test_source_map_original_kept_on_c_completes_the_copied_text_check`, `test_copy_of_a_source_map_original_is_caught`, `test_changed_source_map_original_leaves_the_copied_text_check_unverified`. `gate2._capture_sources` adds each `scripts[].originals` row of an authority-recorded capture as a digest-checked reference, with the suffix of its `name`. A malformed `originals` value counts as a gap. |
| W10-F3 | high | fixed | Verified: before the fix, the line `{"id": "b1", "result": "fail", "result": "pass"}` gave no problem and the unit passed. `G` `test_line_that_repeats_a_member_fails`, `test_line_that_is_not_utf_8_fails`. Each result line goes through `app_scan.parse_json` (strict UTF-8, no repeated member, no lone surrogate). |
| W10-F4 | medium | fixed | `G` `test_mode_only_edit_of_the_scaffold_makes_a_dependent_wait`, `test_scaffold_with_an_unreadable_folder_makes_a_dependent_wait`. `scaffold_ready` compares the full rows (path, sha256, mode) and refuses a scaffold tree with a traversal problem. |
| W10-F5 | medium | fixed | `G` `ReportFreshnessTest`: `test_upstream_edit_makes_the_dependent_pass_pending`, `test_upstream_mode_edit_makes_the_dependent_pass_pending`, `test_unreadable_folder_makes_the_pass_pending`, `test_upstream_review_that_no_reviewer_wrote_makes_the_dependent_pass_pending`, control `test_pass_shows_while_the_chain_is_current`. New predicate `gate2.Passes(t, layer).current(unit)`: a passed record, mode-aware rows, no traversal problem (`gate2.unit_rows`), no unit incident, a bound review, a fresh record, and the same for each dependency. The report shows a board pass only when this predicate holds. The tests give the report a board that says passed, so they prove the report does not trust the board alone. |
| W10-F6 | medium | fixed in part; known limit for the rest | `G` `test_clean_tree_over_the_file_count_limit_keeps_1_overflow_row`, `test_repeated_reference_text_fills_the_index_budget`. The walk stops at `TREE_FILES` and keeps 1 overflow row. `copied_text.Index.keys()` counts every posting, so repeated reference text fills the budget. Known limit: a unit with many large upstream trees can hold up to 256 MiB for each tree in memory. Reason: the cap is per tree; a shared cap needs 1 budget across all pinned trees, and the size of the approved plan bounds the count of trees. |
| W10-F7 | medium | fixed | Verified: before the fix, `K`, `K/units` and `K/units/<unit>/out` passed the toolchain check. `G` `test_toolchain_folder_that_is_wide_or_near_a_hidden_folder_is_refused` now also sends these 3 paths. `toolchain_roots` refuses a folder that holds or is inside a state base (`t.base` and `state.default_base()`). The sandbox read and deny lists do not change. |

## Rows of W10 that carry over

| ID | W10 status | Result | Evidence |
| --- | --- | --- | --- |
| V10-F1 | partly fixed | fixed by H09 (reader); H10 fixtures follow | The reader is `app_domain.unit_incident` and `app_domain.halted` (not an H10 file). H09 makes them read only `incident_folders()[0]`. H10 changed `G` `test_unit_incident_fails_the_unit`, `test_task_incident_skips_the_test_commands` and `test_report_shows_a_unit_incident_that_gate2_did_not_verify` to write the authority record, so no test pins the C-only behavior. NOTE sent to the orchestrator. |
| V10-F4 | partly fixed | fixed | Same correction as W10-F1. |
| V10-F8 | partly fixed | fixed | Same correction as W10-F5. |
| R10-F3 | partly fixed | fixed | Same correction as W10-F3. |
| R10-F7 | fixed, no test | known limit | Effect: no test runs a native bwrap sandbox, so Linux mounts and the in-namespace loopback are not proved. Reason: this macOS host has no bwrap. The test is renamed to `test_bwrap_argv_wraps_the_stand_in_launcher_and_the_launcher_serves_the_bundle`, so its name states what it runs. |
| R10-F11 | partly fixed | fixed in part; known limit | Same as W10-F6. |

## Test quality items of W10

| Item | Result |
| --- | --- |
| `:744` asserted a note in the transient `Check.notes` | fixed: `test_record_keeps_200_scenarios_and_the_totals_of_201` asserts the saved `doc()` notes and counts. |
| `:788` name implied a native run | fixed: renamed (see R10-F7). |
| `:1495` no repeated member or encoding case | fixed: see W10-F3. |
| `:1552`-`:1583` no bounded retention | fixed: see W10-F6. |
| `:1727` no K path | fixed: see W10-F7. |
| `:1348`, `:1222` substitute the board | fixed in part: `ReportFreshnessTest` proves the report checks real records and files itself. The board derivation stays covered by `test_next_verify_audit.py`. |
| `:106`, `:186` fixtures write pass rows without an assertion | not a defect: these fixtures test the result transport and the executable mode. The reviewer verdict, not GATE 2, judges whether a test asserts the behavior. |
| `:1180` lock test has no 2 concurrent publishers | known limit: the test proves verify holds the lock at read and write; `state.transition` is 1 lock for both writers. |
| `test_copied_text.py:497`, `:708` | known limit: the 18 suffixes test dispatch to the shared matcher, not language-specific tokens. A test for each language is new scope. |

## Findings of other reports that name H10 files

| ID | Severity | Result | Evidence |
| --- | --- | --- | --- |
| W06-F1 | high | not a defect (H10 files) | GATE 2 reads the replay input only through `authority.trusted(t, K/standin/bundle.json)` (`gate2.load_standin`). The unbound C reads are in `standin.py:216-255` and `web_observe.py:1832` (H06, H07). |
| W07-F2 | high | not a defect (H10 files) | GATE 2 checks the published, authority-recorded bundle. The binding of units and loss fields to the build is a publish contract of `standin.py` (H07). |
| W07-F6 | high | not a defect (H10 files) | GATE 2 consumes the replay status. The `browser-action` exclusion of an `assert` step is in `standin.py:1039` (H07). |
| W07-F7 | high | not a defect (H10 files) | GATE 2 trusts only the authority record of the K bundle. The withdraw order is in `standin.withdraw` (H07). The pending build record is on C, so a GATE 2 read of it is not trusted. |
| W09-F1 | high | fixed (gate2 part) | `gate2.Passes` requires `app_roles.review_bound` (test `test_upstream_review_that_no_reviewer_wrote_makes_the_dependent_pass_pending`). H09 makes `app_roles.current_pass` call `gate2.Passes`. |
| W09-F5 | medium | fixed (gate2 part) | See W10-F4. The `app_roles` part is H09. |
| W09-F9 | medium | fixed (gate2 part) | `gate2.Passes` evaluates each unit 1 time for each command and memoizes it (`Passes.seen`). `pin_upstream` uses 1 `Passes` for all ancestors. Test: `test_shared_upstream_is_evaluated_1_time`. The `app_roles` part is H09. |
| W11-F7 | high | fixed (gate2 part) | `G` `test_launch_with_a_bundle_serves_the_stand_in_to_the_seatbelt_run`. `gate2._launch` starts the stand-in server for a Seatbelt run when the `Exec` has a bundle. The export call `export.py:1268` must pass `bundle=gate2.load_standin(t)` for a web unit, and the web contract integration test is export work: H11. |
| W11-F8 | high | fixed | `G` `test_gate2_and_export_read_the_same_mode` (modes 0654, 0744, 0611, 0700). 1 function `gate2.git_mode` (owner bit) for GATE 2, `export._bounded` and the fixture `test_e2e_pipeline.py:69`. `export._git_mode` is deleted. |
| W12-F4 | medium | open | The code agrees with `references/process.md:271-277`: identical results merge, different results fail. The owner of `roles/reviewer.md:56-59` and `roles/writer.md:60-66` must align the text. NOTE sent. |
| W13-F1 | high | not a defect (H10 files) | Same as W06-F1. |
| W13-F2 | high | fixed | Same as W10-F2. |
| W13-F5 | medium | not a defect (H10 files) | GATE 2 filters the published bundle by unit (`gate2.unit_scenarios`). The rebuild offer is in `cmd_status.py` and `standin.py`. |
| W13-F7 | medium | open | GATE 2 uses `app_roles.review_bound`, which compares `app_roles.review_inputs`. The owner of `app_roles.py` (H09) must add the scaffold, upstream and stand-in digests to `review_inputs`. |
| W13-F8 | medium | fixed (gate2 part) | `scaffold_ready`, `Passes` and the upstream pin compare mode rows. `gate2.git_mode` is the 1 mode rule. The `app_roles.current_pass` part is H09. |

## Counts

- fixed: 21 (including 7 "fixed (gate2 part)" and 2 "fixed in part")
- not a defect: 7
- not reproduced: 0
- known limit: 4 (W10-F6 rest, R10-F11 rest, R10-F7, 2 test-quality rows counted in the test table)
- open: 2 (W12-F4, W13-F7), both medium, each with its owner

## New mechanisms

- `gate2.Passes(t, layer).current(unit)` and `gate2.unit_rows`: 1 pass predicate, asked for by W09-F1, W10-F5 and W13-F8. H09 makes `app_roles.current_pass` use it.
- `gate2.git_mode`: 1 mode rule for GATE 2 and export, asked for by W11-F8.
