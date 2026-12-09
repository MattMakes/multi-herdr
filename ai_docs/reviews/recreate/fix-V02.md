# Fix V02: tokenizer, import graph and capability comparison

Second fix round for report V02. Each row has 1 status: `fixed` (the test that failed before the fix), `not a defect` (the reason and the evidence), or `open` (why, and who must act). Test files: `test_import_graph.py` (IG) and `test_compare.py` (CO) in `tests/skills/app-recreate/`.

## Findings of report V02

| ID | Severity | Status | Evidence |
| --- | --- | --- | --- |
| V02-F1 | high | fixed | G00 made GATE 1 refuse a graph that does not match the capability list (`gate1._graph`), tested by `test_a_missing_or_stale_graph_gives_no_cycles_and_no_approval` in `test_triage_gate1.py`. `cmd_graph.run` now takes `state.transition` and reads the GATE 1 state under it: IG `test_graph_reads_the_gate1_state_under_the_transition_lock`. After a curate, the operator runs `graph`, then `triage`, then approves. |
| V02-F2 | high | fixed | `compare` matches each outside row to an inside row by `clean_id`. `--map` overrides 1 outside `capability_id`. A row without `clean_id` gives exit 2. CO `test_an_outside_list_matches_its_export_by_clean_id`, `test_the_same_capability_id_with_another_clean_id_does_not_match`, `test_a_row_without_a_clean_id_is_refused`, `test_two_rows_with_one_clean_id_are_refused`, `test_2_revisions_of_1_app_in_1_state_base_match_by_clean_id`, `test_2_different_apps_match_only_through_the_map`. |
| V02-F3 | medium | fixed | The lexer keeps the last significant token and its member flag. A newline between `if` and `(` keeps the control context. `.if(`, `.return` and a line break before `/` give division. IG `test_regex_context_reads_significant_tokens`. |
| V02-F4 | medium | fixed | An interpolated template is token kind `t`, not a literal. `require` accepts a line break before `(`. `from` counts only at the end of an `import` or `export` clause. IG `test_javascript_module_operands_must_be_fixed_text`, `test_javascript_from_needs_an_import_or_export_clause`. |
| V02-F5 | medium | fixed | A Python import depends on each existing package initializer on its module path, except a package that contains the importer. IG `test_from_import_keeps_the_package_module_for_a_name_it_defines`, `test_python_imports_depend_on_each_package_initializer_on_the_path`, `test_a_separately_owned_initializer_comes_in_an_earlier_wave`. |
| V02-F6 | medium | fixed | A single-line string ends only at an unescaped newline. IG `test_continued_python_string_hides_its_body`. |
| V02-F7 | medium | fixed | Shell `<<<` is 1 operator. Ruby `<<~` and `<<-` accept a lowercase delimiter. IG `test_shell_here_string_is_not_a_heredoc`, `test_ruby_heredoc_accepts_a_lowercase_delimiter`. |
| V02-F8 | medium | fixed | The literal split honors backslash escapes and runs in linear time. CO `test_escaped_quotes_stay_inside_the_literal`, `test_many_escaped_quotes_split_in_linear_time`. |
| V02-F9 | medium | fixed | Duplicate ids are counted with 1 `Counter` pass. 40,000 rows load in 0.74 s; the old check alone took 8.8 s. CO `test_a_large_list_with_unique_ids_loads_in_linear_time`. |
| V02-F10 | low | fixed | Inputs open with `O_NONBLOCK` and must be regular files. CO `test_a_named_pipe_input_is_refused_without_a_wait`. |
| V02-F11 | low | fixed | `compare` checks ids with `fullmatch`. The id and digest patterns of `capability-compare.schema.json` and `import-graph.schema.json` end with `$(?!\n)`. CO `test_an_id_with_a_final_newline_is_refused`, `test_compare_schema_wants_an_integer_version`, IG `test_graph_schema_wants_an_integer_version`. A central fix in `schema.validate` failed the complexity limit and is reverted. The other schema owners get the per-schema pattern change from the orchestrator. |

## First-review findings that V02 did not mark fixed

| ID | V02 status | Status | Evidence |
| --- | --- | --- | --- |
| R02-F6 | partly fixed | fixed | The lexer has a budget of 32 units per character plus 65,536. Each rule attempt charges its match length, or the rest of the line when it fails. Nested comments use 1 linear scan. The Rust path, Rust group, dotted-name and line-skip readers charge the parse budget. IG `test_unclosed_javascript_regex_starts_hit_the_work_limit`, `test_nested_comment_openers_scan_in_linear_time`, `test_rust_use_trees_charge_the_parse_budget`. On the old code, the first 2 tests did not end in 10 minutes. |
| R02-F8 | partly fixed | fixed | Same as V02-F1. |
| R02-F9 | partly fixed | fixed | `graph.analyze` takes an `anchor`. `cmd_graph` passes the task folder `C`, and each folder below it opens with `O_NOFOLLOW`. IG `test_a_linked_quarantine_folder_is_not_read`, `test_a_linked_ancestor_below_the_anchor_is_not_read`. |
| R02-F11 | partly fixed | fixed | Same as V02-F8. |
| R02-F14 | partly fixed | fixed | Same as V02-F3. |
| R02-F15 | partly fixed | fixed | Same as V02-F4. |
| R02-F16 | partly fixed | fixed | Same as V02-F6. |
| R02-F20 | partly fixed | fixed | Same as V02-F5. |

## Findings of other reports that name these files

| ID | Status | Evidence |
| --- | --- | --- |
| V01-F1 | fixed | The GATE 1 part is G00. The graph part is V02-F1. |
| V01-F2 | fixed | `cmd_graph.run` checks the phase inside `state.transition`. IG `test_graph_reads_the_gate1_state_under_the_transition_lock`. `cmd_curate.py` is not in this unit. |
| V03-F2 | fixed | G00 binds `graph_sha256` in the approval. `cmd_graph` uses the same transition lock as triage, curate and approval. |
| V13-F10 | fixed | Same as V02-F2. The `next` command form does not change: `recreate compare <C>/capabilities.json <dest>/capabilities.json`. |

## Test quality items of report V02

| Item | Status | Evidence |
| --- | --- | --- |
| TQ1: closed-manifest test only checks the flag at start | fixed | IG `test_graph_reads_the_gate1_state_under_the_transition_lock` changes the decision while `graph` waits for the lock. |
| TQ2: absolute-path row can pass on a missing file | fixed | The row now names an existing file that holds an import. IG `test_inventory_paths_outside_the_quarantine_are_not_read`. |
| TQ3: no test for a redirected quarantine ancestor | fixed | Same as R02-F9. |
| TQ4: test expects the initializer to be dropped | fixed | Same as V02-F5. |
| TQ5: no bound for lexing and Rust groups | fixed | Same as R02-F6. |
| TQ5b: no bound for overlapping cycle components | not a defect | `_components` is Kosaraju, O(V+E). Components are disjoint, and `_breaks` searches each component only on its own edges, so the total is O(V+E). |
| TQ6: real-artifact comparison cannot catch V02-F2 | fixed | CO `test_2_revisions_of_1_app_in_1_state_base_match_by_clean_id` and `test_2_different_apps_match_only_through_the_map` compare lists that `recreate capabilities` writes. `test_e2e_pipeline.py` is not in this unit. |
| TQ7: map decoder cases fail on the map shape, and the byte limit is tested for the list only | fixed | CO `test_map_input_errors_are_refused_by_the_decoder` and the map case in `test_input_over_the_read_cap_is_refused`. These pass on the old code too: the map shares the reader. |

## Defects found in this round

| ID | Status | Evidence |
| --- | --- | --- |
| G02-N1 | fixed | `from . import x` gave no reference, because `_dotted` read the word `import` as the module name. IG `test_python_relative_import_of_the_own_package`. |
| G02-N2 | fixed | `gate1.py` read `app_triage.GRAPH`, `DECISION` and `AWAITING` at import time. An import of `curate`, `cmd_graph` or 4 other modules alone failed on a cycle. `gate1.py` and `cmd_gate1.py` now read the names at call time. IG `test_each_recreate_module_imports_alone`. |

## Counts

- fixed: 32
- not a defect: 1
- open: 0
