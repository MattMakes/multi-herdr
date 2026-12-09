# Fix table for W01 (third review), unit W01

Branch `fleet/recreate-T156-h01-correct-the-findings-of-the-third`. Tests are in `tests/skills/app-recreate/test_acquire_to_capabilities.py` (A) and `tests/skills/app-recreate/test_capability_discovery.py` (D). Each new test failed before its correction. The red run gave 12 failures and 4 errors in 16 tests, and each one showed the defect of its finding.

## New findings of W01

| ID | Severity | Result | Evidence |
| --- | --- | --- | --- |
| W01-F1 | high | fixed | `acquire_app.scan_tree` now takes `capabilities.entry_targets`, so a file that a manifest declares as a command or main module is fingerprinted, whatever its suffix. An unreadable target is an `unread` omission, so coverage is partial. Tests: A `test_a_declared_runnable_file_without_a_code_suffix_is_fingerprinted`, A `test_a_declared_runnable_file_that_cannot_be_read_makes_coverage_partial`. |
| W01-F2 | high | fixed | `acquire_app.clone` reads the object format of the remote with `git ls-remote <url> HEAD` (64 hex means SHA-256) and runs `git init --object-format=<format>`. Test: A `test_a_sha256_git_repository_is_acquired`. |
| W01-F3 | high | fixed | `_zip_directory` derives the physical start of the central directory from the position of its end record, as Python `zipfile` does. It finds a zip64 record by its locator, and refuses a directory that does not fit before its end. Tests: A `test_a_zip_with_a_preamble_is_acquired` (plain and zip64), A `test_a_zip_directory_that_claims_more_bytes_than_precede_it_is_refused`. |
| W01-F4 | medium | fixed | `pom.xml` and `.csproj` dependencies come from the XML tree after the entity check, in any child or attribute order. Test: A `test_xml_dependency_fields_are_read_in_any_order`. The same regex defect in `.csproj` (attribute order, `Version` child) is fixed by the same change. |
| W01-F5 | medium | fixed | Commit `eee4bfbea` (another task of this round) gives the warmup child `allowed_values()` and builds the probe from synthetic values. Tests: A `test_the_warm_child_gets_no_api_key_name`, A `test_the_harness_never_reads_an_api_key_value`, A `test_the_harness_reads_names_before_values`. |
| W01-F6 | medium | fixed | `capabilities.id_map` gives a second tag to each id that 2 names share after the first pass, and refuses with a named error if an id is still shared. Tests: D `test_a_folder_named_like_a_generated_id_keeps_its_own_capability`, D `test_generated_ids_are_unique_for_names_that_chain_collisions`. |
| W01-F7 | medium | fixed | Reproduced with a fake git that stalls with stdout open. `_deadline` kills the process group at `GIT_TIMEOUT` and raises ACQ-04. The same pattern in `cat-file --batch` is fixed too. Tests: A `test_a_stalled_git_tree_read_stops_at_the_deadline`, A `test_a_stalled_git_blob_read_stops_at_the_deadline`. |

## Carried rows (second review and first round)

| ID | Result | Evidence |
| --- | --- | --- |
| V01-F1 to V01-F7, V01-F9 to V01-F11 | fixed | Fixed in the second round, as W01 confirms. No change. |
| V01-F8 | fixed | `_extract_zip` turns `zlib.error`, `lzma.LZMAError` and `EOFError` into an ACQ-01 refusal. Test: A `test_a_damaged_deflate_stream_is_a_refusal`. |
| R01-F2 | known limit | Effect: between 2 disk samples (0.2 s), a git transfer can exceed the total cap by the bytes it writes in that interval, each file at most `file_bytes`. Reason: an exact limit needs a filesystem quota, which the standard library cannot set. The refusal still happens at the next sample. |
| R01-F3 | known limit | Effect: the TAR pre-scan reads metadata headers before it counts entries. Reason: each metadata entry is capped at 1 MiB and all of them share `metadata_budget`, so the parser work is bounded. |
| R01-F4, R01-F5, R01-F6, R01-F7, R01-F16, R01-F17 | fixed | Fixed earlier, as W01 confirms. |
| R01-F8 | known limit | Effect: `index.py` builds per-file token sets before the fingerprint caps apply. Reason: `index.py` belongs to the skill harvest, which this round must not change. The total text is capped by `MAX_TOKEN_TEXT`. |
| R01-F12 | known limit | Effect: a capability id can change between 2 revisions when a new folder collides. Reason: the list states it in an unknown and the operator pairs ids with `--map`. Duplicate ids in 1 revision are fixed by W01-F6. |
| R01-F15 | fixed, with a known limit | After a split, the parent drops its authored Given/when/then behaviors and its authored criteria, and gets the default criteria. Test: D `test_a_split_after_rules_asks_for_new_rules_and_updates_the_summary`. Known limit: the parent keeps its prior summary text with the split note. Reason: the summary is the operator's text, and the review marker asks for a new rules pass. |
| R01-F18 | known limit | Effect: a manifest format with no standard-library parser (for example `go.mod`, `build.gradle`) gives no manifest error when it is broken. Reason: Python has no parser for these formats. The dependency regex reads them as text. |
| R01-F19 | fixed | `cmd_acquire._fetch` catches `FETCH_ERRORS` (adds `ValueError`, `EOFError`, `RecursionError`, `subprocess.SubprocessError`, `zlib.error`, `lzma.LZMAError`). It clears the quarantine and records phase `failed`. Test: A `test_an_unexpected_fetch_error_records_a_failed_task_and_no_source`. |
| R01-F22 | fixed | See W01-F5. |

## Findings of other reports that name my files

| ID | Severity | Result | Evidence |
| --- | --- | --- | --- |
| W06-F4 | high | fixed | `Fingerprints.add` replaces a lone surrogate before it measures and fingerprints the text. Test: A `test_a_lone_surrogate_in_fingerprinted_text_is_replaced`. |
| W06-F3 | high | not in my files; owner H06 | The merge is `web_observe.Scripts._merged`. The orchestrator gave the correction to H06 with the H03 change (`authority.record` refuses over `MAX_BYTES` before a write). |
| W02-F2 | medium | known limit; owner H02 | The clean id is an HMAC of the capability id only. H02 makes compare warn and ask for `--map` when 2 lists have different task ids. The lineage rule is the open operator decision V13-F12. |
| W02-F1 (H03 contract) | high | fixed | `cmd_curate._curated` and `cmd_capabilities._curated` read `C/capabilities.json` with `retry=True`. When `capabilities` keeps a curated list, it records the list again, so the interrupted record is complete. No gate passes `retry`. Test: D `test_curate_and_capabilities_complete_an_interrupted_record`. |

## Test quality

- `test_capability_discovery.py:152` now checks the named unknown of each malformed manifest (`composer.json` and `pom.xml`).
- `test_acquire_to_capabilities.py:491` now checks the digest of the second inventory too.
- The ZIP preamble, the tree deadline and the runnable-file admission now have tests (see above).
- `test_capability_discovery.py:523` keeps its redundant assertion. It cannot fail alone, but it does no harm, and the round forbids weakening a test.

## Cross-unit question

- GATE 1 `graph_sha256` absence (`gate1.py:22`, `:449`) is in the GATE 1 unit, not in mine.

## Totals

fixed 13 new or carried defects (W01-F1 to F7, V01-F8, R01-F15, R01-F19, R01-F22, W06-F4, plus the confirmed fixed rows); known limit 6 (R01-F2, R01-F3, R01-F8, R01-F12, R01-F18, W02-F2); not a defect 0; not reproduced 0; open 0 for a high finding of my files. W06-F3 is with H06. W02-F1 (H03 contract) is fixed.
