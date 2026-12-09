# Fix table for W08 (third review): unit specs, leakage scanner, handoff and shared contract

Branch `fleet/recreate-T163-h08-correct-the-findings-of-the-third`. Python paths are relative to `skills/skill-intake/scripts/intakelib/recreate/`. All tests are in `tests/skills/app-recreate/test_handoff_leakage.py`. Run 1 file with `python3 -B -m unittest discover -s tests/skills/app-recreate -p test_handoff_leakage.py`.

## New findings of W08

| ID | Severity | Result | Evidence |
| --- | --- | --- | --- |
| W08-F1 | high | fixed | `app_scan.source_paths` classifies a root name by its original spelling, and a component trie replaces the 8-word windows. Tests: `test_prose_leaks_are_blocked_and_quarantined` cases `camel-case-top-name`, `long-spaced-path`, `long-spaced-top-name`, and the seeded property `test_any_listed_path_in_prose_is_found` (300 seeds; a failure prints seed, path and text). All 3 cases failed before the change. |
| W08-F2 | high | fixed | The restore tries every file and names each one that fails. The next handoff repairs any partial state: a retained item whose spec fails its record or its sha256 leaves the package by name, and a package that fails its record starts a new package by name. Tests: `test_the_next_handoff_repairs_a_persistent_write_failure`, `test_the_next_handoff_repairs_an_interrupted_publication`, `test_a_restore_error_does_not_stop_the_restore_of_the_other_files`, `test_a_package_that_fails_its_record_starts_a_new_package`. All 4 failed before the change. Limit: between a failed publication and the next handoff, the gates refuse the set (fail closed). I did not add the generation pointer of the report, because the readers in `app_roles.py`, `cmd_status.py`, `gate2.py` and the skill text name the fixed paths `K/handoff/<unit>/spec.json` and `K/context.json`. |
| W08-F3 | medium | fixed | `app_scan._scan_json` validates every `D/drafts/<unit>/spec.json` against `app-unit-spec.schema.json`, with or without the spec shape. The schema finding and the leakage findings are separate. Tests: `test_a_draft_spec_without_a_shape_field_fails_its_scan` (failed before), `test_another_draft_file_gets_the_generic_scan`. |
| W08-F4 | medium | fixed | `HandoffRun.carry` checks each retained item with `_item_problem` before the new generation. A broken unit leaves the package, its spec is removed, and the command names it with "hand off its draft again". Test: `test_a_missing_retained_spec_leaves_the_package_by_name` (failed before). |
| W08-F5 | medium | fixed | `Decoder.next_round` applies `normal` (NFKC, no format characters) to each URL, HTML and Base64 result. The budget applies to the decoded form before and after normalization. Tests: prose cases `percent-fullwidth-identifier` and `entity-zero-width-identifier` (both failed before). |
| W08-F6 | medium | fixed | Reproduced: for slash text that matches no source path, the old scan took 0.095 s at inventory depth 8 and 1.744 s at depth 64. The trie walk only goes on while the text follows a listed path. Tests: `test_path_scan_time_of_other_text_does_not_grow_with_the_inventory_depth` (failed before: 0.086 s against 1.640 s), `test_path_scan_time_grows_at_most_linearly_with_the_inventory_depth`. Limit: text that repeats a listed deep prefix costs text components times the inventory depth. |

## Rows of W08 that the report carried

| ID | Result | Evidence |
| --- | --- | --- |
| V08-F1 | fixed | Confirmed by W08. Tests unchanged. |
| V08-F2 | fixed | Confirmed by W08. The retained-spec part is W08-F4. |
| V08-F3 | fixed | The remaining part is W08-F3. |
| V08-F4 | fixed | Confirmed by W08. |
| V08-F5 | fixed | Confirmed by W08. |
| V08-F6 | fixed | Confirmed by W08. |
| V08-F7 | fixed | Confirmed by W08. |
| V08-F8 | fixed | Confirmed by W08. |
| V08-F9 | fixed | Confirmed by W08. |
| V08-F10 | fixed | Confirmed by W08. |
| R08-F3 | fixed | Confirmed by W08. |
| R08-F4 | fixed | Confirmed by W08. |
| R08-F6 | fixed | The remaining part is W08-F1. |
| R08-F8 | fixed | The remaining part is W08-F2. |
| R08-F13 | fixed | Confirmed by W08. |
| R08-F15 | fixed | Confirmed by W08. |
| R08-F16 | fixed | The remaining part is W08-F5. |

## Findings of other reports that name W08 files

| ID | Severity | Result | Evidence |
| --- | --- | --- | --- |
| W01-F1 | high | not a defect in W08 files | `app_scan.coverage_problem` reads the trusted `C/fingerprints.json` coverage record. The omission comes from `acquire_app._print_policy`, which does not fingerprint an extensionless runnable file. The W01 owner corrects the coverage record. A scanner check cannot see that a file is runnable. |
| W06-F2 | high | not a defect in W08 files | Same reader as W01-F1. `web_observe.py` writes `complete: true` with known gaps. The W06 owner corrects the record. |
| W09-F10 | medium | fixed in W08 files | New `app_scan.draft_scan_rejected(task, unit) -> bool`: True when 1 file of `D/drafts/<unit>/` has a scan record of its current bytes with `passed` false. Test: `test_only_a_current_failed_scan_is_a_rejection`. `cmd_status._drafted` uses it in H09 (owner opus-hardening-44, told with the commit). |
| W12-F3 | medium | fixed in W08 files | Same function as W09-F10, by request of H09. |
| W10-F3 | high | not a defect in W08 files | `app_scan.parse_json` already refuses repeated members, invalid UTF-8, lone surrogates and non-finite numbers. Tests: `test_a_duplicate_member_fails_scan_and_handoff`, the `BAD_JSON` cases. `gate2.py` must call it (W10 owner). |
| W12-F5 | low | fixed | A generic JSON scan now reads `O/public-names.json` through `_scan_for`, so a damaged file fails every scan, as `references/authority.md` says. Test: `test_a_damaged_public_names_file_fails_a_generic_scan` (failed before). No text change is necessary. |
| R13-F15 | carried by W13 | known limit | Effect: a plain English word that is also a source folder name or capability id passes in prose. Reason: the wall blocks code-shaped names only, because a block on plain words refuses most clean text. |
| V13-F6 | carried by W13 | known limit | Same effect and reason as R13-F15, for a simple ID such as `cart` in a stand-in bundle. |

## Test quality items of W08

- Persistent error, interrupted publication and missing retained spec: covered by the W08-F2 and W08-F4 tests.
- Growth with inventory depth, camel-case root names, paths longer than 8 words, normalization after a decode: covered by the W08-F1, W08-F5 and W08-F6 tests.
- A draft `spec.json` that loses a shape marker: covered by the W08-F3 test.
- The report names no assertion that cannot fail.

## Counts

31 rows: fixed 26 (6 new, 17 carried, W09-F10, W12-F3, W12-F5), not a defect 3, not reproduced 0, known limit 2, open 0.
