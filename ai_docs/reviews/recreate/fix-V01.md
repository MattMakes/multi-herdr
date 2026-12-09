# fix-V01: second fix round of unit V01 (acquisition, state, entry, capability list, curation)

Task T-109 (G01). Branch `fleet/recreate-T109-g01-correct-the-findings-of-the-second`. Tests are in
`tests/skills/app-recreate/`. `A` is `test_acquire_to_capabilities.py`, `D` is `test_capability_discovery.py`,
`G` is `test_triage_gate1.py`. Each `fixed` test failed before its change, except the rows marked "guard".

## Changes that other owners and the skill text must know

- `curate.require_open(t)`: the trusted `C/task.json` and no decision in O. `curate` calls it inside
  `state.transition(t)`.
- `capabilities` keeps a list that has curation history. It does not rebuild that list.
- `curate` op `rules` removes the unauthored rules unknown and the test-evidence unknown. The read-cap unknown
  stays. After `rules`, `compare._covered` can be true.
- `curate` op `add` needs a valid `web-capture` record of this task (schema, `capture_id`, `task_id`), read through
  `authority.trusted`.
- Acquisition refuses (ACQ-04) when the code to fingerprint is over 256 MiB.
- The list names each capability id collision as an unknown.
- Git acquisition is `git init --template=<empty>` plus `git fetch --depth 1 --no-tags` under RLIMIT_FSIZE. A
  stop kills the process group. Tree records are admitted while they stream.
- `acquire_app.fetch` returns `Fetched(skipped, commit, archive_sha256, gitlinks)`. The archive digest names
  the held copy that is extracted.

## V01 findings

| ID | Severity | Result | Evidence |
| --- | --- | --- | --- |
| V01-F1 | high | fixed | G00: `G::test_a_missing_or_stale_graph_gives_no_cycles_and_no_approval`. |
| V01-F2 | high | fixed (curate); NOTE (graph) | D `test_curate_refuses_while_the_operator_root_holds_a_decision`, `test_curate_refuses_after_gate1_is_approved`, `test_curate_trusts_the_operator_decision_and_not_a_changed_task_file`. `cmd_graph.py` must call `curate.require_open` inside the lock (NOTE sent). |
| V01-F3 | high | fixed | D `test_an_id_that_a_renamed_capability_held_is_not_given_again`. Clean ids are recorded before the list. |
| V01-F4 | medium | fixed | D `test_a_capture_that_is_not_a_valid_record_of_this_task_is_refused` (also an unrecorded capture and a capture changed after its record). Curate reads `C/runs/<id>/capture.json` with `authority.trusted`. G06 (T-113) records the capture in A. A web capture can be used by `curate add` only after T-113 lands. |
| V01-F5 | medium | fixed | A `test_a_git_link_without_gitmodules_is_a_submodule_gap`. |
| V01-F6 | medium | fixed | D `test_an_entry_file_that_is_not_source_is_named_as_unplaced`. |
| V01-F7 | medium | fixed | A `test_the_archive_digest_names_the_bytes_that_were_extracted`. |
| V01-F8 | medium | fixed | A `test_an_unsupported_zip_compression_is_a_refusal`, `test_a_deeply_nested_manifest_is_a_manifest_error`. |
| V01-F9 | medium | fixed | D `test_a_broken_manifest_is_a_global_unknown_of_the_list`. The packet part is G00. |
| V01-F10 | low | fixed | D `test_ambiguous_edit_files_are_refused` (`true` and `1.0`). |
| V01-F11 | medium | fixed | D `test_capabilities_again_keeps_the_curated_list`. |
| Test quality | - | fixed | Summary size and id count asserts, non-null tree digest, real Git link fixture, duplicate clean id in curation, real approval, shingle-only truncation (A `test_a_shingle_cap_alone_truncates_at_exactly_the_cap`). |

## R01 findings that V01 did not mark fixed

| ID | Severity | Result | Evidence |
| --- | --- | --- | --- |
| R01-F2 | high | fixed | A `test_a_git_transfer_cannot_write_a_file_over_the_cap`, `test_a_stopped_git_transfer_stops_its_child_processes`, `test_git_tree_records_are_admitted_while_they_stream`; guard `test_a_ref_selects_a_branch_a_tag_or_a_commit`. |
| R01-F3 | high | fixed | A `test_many_small_tar_metadata_entries_count_against_one_budget`, `test_zip_central_records_are_counted_before_the_zip_library_reads_them`. |
| R01-F4 | high | fixed | A `test_code_is_fingerprinted_whatever_its_name_suggests`. |
| R01-F5 | high | fixed | G00, same as V01-F1. |
| R01-F6 | high | fixed | D `test_rules_replace_static_behaviors_and_clear_the_unknown` now asserts empty unknowns. |
| R01-F7 | high | fixed | A `test_a_compound_declaration_takes_the_class_of_its_operators` (exact SPDX ids and exceptions). |
| R01-F8 | medium | fixed (recreate); open (index), owner orchestrator | A `test_fingerprint_bytes_have_one_budget`, `test_code_over_the_fingerprint_text_budget_is_refused_with_a_message`. Acquisition refuses (ACQ-04, exit 3) when the code to fingerprint is over `MAX_TOKEN_TEXT` (256 MiB). Open: `intakelib/index.py` builds a full token list per file. No task of this round owns that shared library. |
| R01-F12 | medium | open (known limit) | The orchestrator chose to keep the id format. A new folder whose name collides with an existing capability id changes that id. The comparison then shows 1 removal and 1 addition, and the operator pairs them with --map or a curate rename. D `test_a_new_folder_that_collides_changes_the_id_and_the_list_says_so` pins this, and the list names each collision as an unknown. |
| R01-F15 | medium | fixed | D `test_a_split_after_rules_asks_for_new_rules_and_updates_the_summary`. |
| R01-F16 | medium | fixed | Same as V01-F2: curate and GATE 1 use `state.transition`. |
| R01-F17 | medium | fixed | A `test_every_manifest_is_listed_whatever_its_role`. |
| R01-F18 | medium | fixed | A `test_a_broken_xml_manifest_makes_coverage_partial`. |
| R01-F19 | medium | fixed | Same as V01-F7. |
| R01-F22 | medium | fixed | A `test_the_harness_reads_names_before_values`. |

## Findings of other reports that name my files

| ID | Result | Evidence |
| --- | --- | --- |
| V02-F2 | not a defect in my files | `capabilities.py` writes both ids. The owner is `compare.py`. |
| V03-F2 | fixed | G00, same as V01-F1. |
| V03-F5 | fixed | G00 for GATE 1. My part is V01-F2: `curate` and `capabilities` use the trusted manifest. |
| V03-F7 | fixed | G00 for the packet. The list part is V01-F9. |
| V08-F6 | not a defect in my files | `acquire` always records the asset manifest. The owner is `app_handoff.py`. |
| V13-F5 | fixed by G06 | `web_observe.py` (T-113) merges the capture coverage. |
| V13-F9 | open | The owner is `cmd_status.py`. |
