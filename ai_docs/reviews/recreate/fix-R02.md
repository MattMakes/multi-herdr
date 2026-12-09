# Fix report for R02: tokenizer, import graph and capability comparison

Branch `fleet/recreate-T60-f02-correct-the-review-findings-of-unit`. Tests are in `tests/skills/app-recreate/test_compare.py` (class `CompareTest`) and `tests/skills/app-recreate/test_import_graph.py` (classes `ImportGraphTest`, `TokenizerTest`, `ResolveTest`). Each new test failed before its correction, except where the row says otherwise.

| ID | Severity | Result | Evidence |
| --- | --- | --- | --- |
| R02-F1 | high | fixed | The operator chose removal. `recreate compare` has no `--out-selection`, so it writes no file. Test `test_out_selection_is_not_an_option`. |
| R02-F2 | high | fixed | `C/graph.json` has a root key `cycles` (level, members, breaks). The unchanged `app_triage._cycles` reads it. Test `test_gate1_packet_shows_the_cycles_of_the_graph` runs `graph`, then `triage`, on a cyclic fixture. |
| R02-F3 | high | fixed | The selection is removed. The stderr summary names the `only_outside` capabilities. The operator marks them at GATE 1 of the new task, which reads the full `C/capabilities.json`. Tests `test_out_selection_is_not_an_option`, `test_summary_names_the_capabilities_that_are_only_outside`. |
| R02-F4 | high | fixed | A pair from 2 producers (1 list of kind `internal`, 1 not) with different behaviors is `unknown_coverage`, not `changed`. Test `test_outside_and_exported_behaviors_that_differ_are_unknown_coverage`. The end-to-end compare in `test_e2e_pipeline.py` passes with real discovery and export lists, but it does not assert the status. |
| R02-F5 | high | fixed | `cmd_graph._declared_only` keeps each edge that the earlier graph marked `declared`, and removes only import edges. Test `test_a_second_graph_run_keeps_a_declared_cycle_and_its_break`. |
| R02-F6 | high | fixed | `tokenizer._until` reads from its index. Each file has a work limit of 32 per token plus 65536. A file over the limit goes to `files.unread`. Tests `test_many_import_rows_scan_in_linear_time` (40000 rows), `test_unclosed_clauses_hit_the_work_limit`. |
| R02-F7 | medium | fixed | A Rust use tree that nests more than 64 groups raises `ScanLimit`. `graph` puts the file in `files.unread` and analyzes the other files. Tests `test_deep_rust_use_tree_is_a_scan_limit`, `test_a_file_over_the_parse_limit_is_unread_and_the_rest_still_resolve`. |
| R02-F8 | medium | fixed | `graph` refuses a task with a GATE 1 decision. It holds the lock `capabilities.lock` in the authority root. It validates both files before it writes either, writes `capabilities.json` first, and records its SHA-256 in `graph.json` `capability_list_sha256`. Tests `test_graph_refuses_a_task_with_a_gate1_decision`, `test_a_capability_list_that_fails_its_schema_publishes_no_graph`, `test_graph_records_the_digest_of_the_capability_list_it_wrote`. Owners of other units must act: `curate` must take the same lock, and `app_roles` and `gate2` must check the digest (a NOTE went to the orchestrator). |
| R02-F9 | medium | fixed | `graph._read` refuses an absolute path, an empty, `.` or `..` segment, and a NUL. It opens each folder with `O_NOFOLLOW` relative to its parent and reads only a regular file. Test `test_inventory_paths_outside_the_quarantine_are_not_read`. |
| R02-F10 | medium | fixed | The selection file is removed, so no file is replaced. Test `test_out_selection_is_not_an_option`. |
| R02-F11 | medium | fixed | Text in double quotes or backticks keeps its case and spaces. Other text is compared without case and extra spaces. Test `test_quoted_values_keep_their_case_and_spaces`. |
| R02-F12 | medium | fixed | A map entry whose internal id is not in the inside list is refused with exit 2. Test `test_map_to_a_missing_internal_id_is_refused`. |
| R02-F13 | medium | fixed | Input reads stop at 16 MiB. Repeated keys, lone surrogates, parser limits and deep nesting give exit 2. Lists and maps use the same reader. Tests `test_malformed_json_input_is_refused_with_exit_2`, `test_input_over_the_read_cap_is_refused`. |
| R02-F14 | medium | fixed | The lexer marks a `)` that closes an `if`, `while`, `for` or `with` condition. A `/` after it starts a regex. Regex tokens have their own kind `r`. Test `test_regex_after_a_control_condition_is_not_an_import`. |
| R02-F15 | medium | fixed | `from` and `import` accept line breaks before the literal. `require(...)` and `import(...)` need 1 literal and a `)`. Test `test_javascript_imports_accept_line_breaks_and_need_a_literal`. |
| R02-F16 | medium | fixed | A backslash escapes the delimiter in every Python string, raw or not. Test `test_python_raw_string_keeps_an_escaped_delimiter`. |
| R02-F17 | medium | fixed | A shell or Ruby heredoc ends only on a line that holds the word and nothing after it. Shell `<<-` permits tabs before it, and Ruby `<<-` and `<<~` permit spaces and tabs. Tests `test_shell_heredoc_ends_only_at_its_exact_line`, `test_ruby_heredoc_ends_only_at_its_exact_line`. |
| R02-F18 | medium | fixed | A PHP `//` or `#` comment ends at `?>`. Test `test_php_close_tag_ends_a_line_comment`. |
| R02-F19 | medium | fixed | A Ruby percent string with a paired delimiter balances nested pairs and keeps escapes. Test `test_ruby_percent_string_balances_nested_pairs`. |
| R02-F20 | medium | fixed | `from pkg import util, X` resolves `pkg/util.py` and `pkg/__init__.py`. When every name is a submodule, the package module is not added. Test `test_from_import_keeps_the_package_module_for_a_name_it_defines`. |
| R02-F21 | low | fixed | `graph._join` returns `""` for the root folder. `require("..")` from `src/a.js` resolves `index.js`. Test `test_require_of_the_parent_folder_resolves_the_root_index`. |
| R02-F22 | low | fixed | `graph` reads a `go.mod` only when the inventory read it. Test `test_an_unread_go_mod_gives_no_module_mapping`. |
| R02-F23 | low | fixed (in the schemas of this unit) | By the orchestrator's decision, `schema.py` does not change in this pull request. `capability-compare` and `import-graph` give `schema_version` the type integer beside its `const`. `compare.load_list` refuses a version that is not an integer. Tests `test_compare_schema_wants_an_integer_version`, `test_graph_schema_wants_an_integer_version` (both passed at first run, because the schema edit came first) and `test_malformed_json_input_is_refused_with_exit_2` case `version-true` (it failed before). T-59 gave `capability-list.schema.json` the integer type. |

### Schemas of other units with a const of 0, 1, true or false and no type

A Python equality check lets `true` pass for `1` and `false` pass for `0`. A string const is not affected.

- `skills/app-recreate/schemas/app-contract.schema.json` line 9: `schema_version`
- `skills/app-recreate/schemas/app-report.schema.json` line 9: `schema_version`
- `skills/app-recreate/schemas/app-triage.schema.json` line 10: `schema_version`
- `skills/app-recreate/schemas/capability-edits.schema.json` line 8: `schema_version`
- `skills/app-recreate/schemas/export-manifest.schema.json` line 10: `schema_version`
- `skills/app-recreate/schemas/scenario.schema.json` line 42: `redacted` (`true`)
- `skills/app-recreate/schemas/web-capture.schema.json` lines 106, 149 and 210: `redacted` (`true`). Line 226: `body_redacted` (`false`)
- `skills/skill-intake/schemas/preflight.schema.json` line 37: `const: true`

Follow-up for skill-intake, not for this pull request: `skills/skill-intake/scripts/intakelib/schema.py` must compare `const` and `enum` with strict JSON equality.

| ID | Severity | Result | Evidence |
| --- | --- | --- | --- |
| R02-F24 | low | fixed | `#include` permits block comments before `<...>` or `"..."`. Test `test_c_include_after_a_comment`. |
| R13-F5 | should fix | open | `C/graph.json` `units.nodes` is the 1 source, and it now records the digest of its capability list. The readers `app_roles.plan`, `gate2.read_graph`, `export.py`, `app_handoff.py` and the GATE 1 rule are in other units. Their owners must act (a NOTE went to the orchestrator). |
| R13-F9 | should fix | fixed | Same correction and test as R02-F2. |
| R13-F10 | should fix | fixed | The selection is removed, by the operator's choice. Test `test_out_selection_is_not_an_option`. |

Also changed at the request of T-59 (R01-F6): a pair with unknowns on either side is `unknown_coverage`, even when the behaviors differ. Test `test_unauthored_rules_on_either_side_are_unknown_coverage`.

## Test quality items

- The reordered compare run now asserts the exit codes.
- The fake-pattern cases in `CASES` stay. The new `TokenizerTest` cases assert the exact reference list, so they also find an unresolved false reference.
- A declared cycle rerun, a GATE 1 packet from a real graph, a malformed inventory path, a symbolic link, and a file over the parse limit now have tests.
- Not done: no test runs 2 `graph` processes at the same time. No test runs a strongly connected component with overlapping cycles.

## Not proven

The tokenizer is still a coarse scanner. No fuzz pass ran on it. I recommend an adversarial pass over the lexer rules of each language.
