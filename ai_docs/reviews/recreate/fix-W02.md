# Fix table for W02 (third review, unit W02)

Code paths use `skills/skill-intake/scripts/intakelib/recreate/`. Tests use `tests/skills/app-recreate/`.

## New findings

| ID | Severity | Result | Evidence |
| --- | --- | --- | --- |
| W02-F1 | high | fixed (graph part) | `test_import_graph.py` `test_a_graph_run_that_stops_before_its_record_does_not_block_the_next_run`. The test stops the A write of `C/graph.json` after C is replaced. Before the fix, the next run refused with "changed after the recreate step". `cmd_graph` now writes its edge partition (imported and declared pairs) to `A/<task>/graph-edges.json` in 1 atomic write before it publishes. A retry reads that record and never reads `C/graph.json`. New record: the reason is that every order of 2 `authority.record` calls leaves a window, and only a single A write is atomic. |
| W02-F1 | high | fixed (authority part, with H03) | H03 writes the A entry with a `previous` key before it replaces the C file. `cmd_graph` reads `C/capabilities.json` with `retry=True`, and it is the only reader in this unit that does. Test: `test_graph_runs_again_after_an_interrupted_capability_list_record`. Before the change, `graph` refused with "the record of C/capabilities.json was interrupted". The interrupted-publication test now stops the final `_write_entry` of `C/graph.json`. |
| W02-F2 | medium | fixed (warning) and known limit | `test_compare.py` `test_2_unrelated_apps_with_1_capability_id_say_that_the_pair_is_not_proven` and `test_a_list_and_its_own_export_pair_without_a_lineage_note`. Compare prints a stderr line when it pairs rows by clean_id across 2 lists with different or absent `task_id`. Known limit: automatic pairing still pairs 2 unrelated apps with 1 capability id. Reason: the lists hold no app identity that survives 2 revisions, and the clean_id comes from `capabilities.py`, which another unit owns. |
| W02-F3 | medium | fixed | `test_a_dense_valid_line_stays_inside_the_lexing_budget` (tokenizer, failed with ScanLimit before) and `test_a_dense_valid_line_is_read_by_the_graph` (dependency and empty unread list). A failed probe costs 1, except the 5 rules whose trigger character repeats inside their own pattern run (JavaScript regex, Swift `#"`, 3 C# `$` rules). Those still cost the rest of the line. The handler part (`find_close`) is not a defect: a single-line quote opener is also its closer, so each scan ends at the next opener of the same character, and the scans are disjoint. |
| W02-F4 | medium | fixed | `test_a_source_file_that_differs_from_its_inventory_record_refuses_the_graph` and `test_graph_refuses_a_quarantine_file_that_changed_after_acquire`. `graph._node_text` compares the sha256 of the bytes it parses with the inventory record. A mismatch raises `SourceChanged`, and `graph` exits 2 and publishes nothing. |
| W02-F5 | medium | fixed | `test_division_after_an_object_literal_is_not_a_regex`. The lexer marks a `{` as an object literal when it follows an operator or an expression keyword. Its `}` then ends a value. Blocks after `)`, `;`, `}`, `=>` and other words stay blocks, and a regex after them is still a regex. |
| W02-F6 | medium | fixed | `test_javascript_import_readers_stop_at_the_statement`. After a closed brace clause, only `from` can follow. `export` with a declaration keyword reads no source. A word after `.` and line breaks is a member. A dynamic import with a second argument keeps its literal. An object key `a:` before a line break does not hide a real `require`. |
| W02-F7 | medium | fixed | `test_python_initializers_come_from_the_root_of_the_module`, `test_a_missing_python_leaf_is_unresolved_beside_its_package`, `test_a_symbol_of_the_own_package_keeps_its_initializer`. An import resolves in the first base where its module or a name exists, and parent initializers come from that base only. A missing leaf is unresolved. An own-package initializer stays when the import takes a symbol from it, and is dropped only when it is inferred. |
| W02-F8 | medium | fixed | `test_ruby_plain_heredoc_accepts_a_lowercase_delimiter`. The uppercase rule now needs the end of the word. A new rule reads `<<word` of any case as a heredoc when it is an operand (after an operator, or spaced after a word). `1<<bits` stays a shift and does not consume lines. |
| W02-F9 | medium | fixed | `test_compare.py` `test_an_escaped_quote_in_prose_does_not_open_a_literal`. Before the fix the status was `unchanged`. A backslash outside a literal now skips the next character. |
| W02-F10 | low | fixed | `test_many_disjoint_cycles_serialize_in_linear_time` (10000 cycles, 3.3 s before, bound 1 s). `_cycle_rows` indexes members by node and groups breaks in 1 pass. |
| W02-F11 | low | open, owner of `skills/app-recreate/references/export-and-compare.md` | The file is not in this unit. I sent the change to the orchestrator: an unknown in either row gives `unknown_coverage`, also when the normalized rules differ. |

## Carried rows (partly fixed in the third review)

| ID | Result | Evidence |
| --- | --- | --- |
| V02-F3 | fixed | Carried to W02-F5. |
| V02-F4 | fixed | Carried to W02-F6. |
| V02-F5 | fixed | Carried to W02-F7. |
| V02-F7 | fixed | Carried to W02-F8. |
| V02-F8 | fixed | Carried to W02-F9. |
| R02-F6 | fixed | Carried to W02-F3. |
| R02-F11 | fixed | Carried to W02-F9. |
| R02-F14 | fixed | Carried to W02-F5. |
| R02-F15 | fixed | Carried to W02-F6. |
| R02-F20 | fixed | Carried to W02-F7. |

## Test quality items

| Item | Result |
| --- | --- |
| `test_import_graph.py` nested comment openers without a close | fixed: the input now ends with `*/`. |
| `test_import_graph.py:349` cannot catch W02-F1 | fixed: the new interrupted-publication test covers it. |
| No test for a source snapshot mismatch | fixed: 2 W02-F4 tests. |
| `test_compare.py:299` uses disjoint IDs | fixed: the new W02-F2 test uses 1 shared id `api`. |
| `test_compare.py:243` map side can pass through map validation | fixed: each decoder case on both sides asserts "is not valid JSON". |
| `test_compare.py:313` and `test_e2e_pipeline.py` `--map` | known limit: the export producer is not in this unit. `test_e2e_pipeline.py` is not in my files. |

## Other reports

W01 and W13 have no open finding in these files. Their rows that name these files are `fixed`.
