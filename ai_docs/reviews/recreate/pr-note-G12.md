## What changes

- The `app-recreate` skill text, role files and controller persona describe the final code: triage before the auditor, `packet_sha256` in the GATE 1 decision, a stop without a current packet, incidents in the authority root, the scan admission of the sanitizer, the operator files `O/public-names.json` and `O/toolchains.json`, the `RECREATE_RESULTS` result lines, the 7th GATE 2 check `standin-replay`, scenario `units`, a stand-in build that writes no draft on a leak, the trusted Chrome installs, and `observe-run` without the install tree of the program.
- `references/export-and-compare.md` describes the `--dest` rule, the `retained` list, the recorded manifest and compare by `clean_id`.
- Every pattern in `skills/app-recreate/schemas/` that ended with `$` ends with `$(?!\n)`, so no value with a final newline passes. The `changed_files` and fix-file path patterns also refuse a newline inside a segment. `tests/skills/app-recreate/test_schema_patterns.py` checks both.
- New tests in `skills_catalog.rs` tie the skill text to the bundled code: each command span with a flag names `--task`, the stand-in steps carry the required arguments, the writer closeout uses the brief prefix of `app_domain.out_prefix`, the playbooks give the results protocol of `gate2.RESULTS_ENV`, the stand-in instruction names the replay opt-out, the process table lists every GATE 2 check, and `web sourcemap` takes no task.
- `intake_roster.rs` matches whole controller instructions, and checks that only the app brief generator writes the marker that selects the app role file.
- Decision records 0201, 0203, 0205, 0206 and 0208, the 2 specs, `GLOSSARY.md`, `skills/README.md` and `CHANGELOG.md` agree with the code.

## Why

The second review found that the skill text and the role files gave instructions that the code no longer follows: an auditor before its scanner input, stand-in commands that the parser refuses, a scaffold closeout path that `role-result` refuses, a replay instruction for every HTTP unit, and a reversed waiting condition. The tests passed because no test read the text against the code. The schema validator uses `re.search`, so a pattern that ends with `$` accepted 1 final newline.

## Gotchas

- A new `recreate` command that needs a task must be added to `TASK_COMMANDS` in `skills_catalog.rs`.
- The skill text tests read constants from the bundled Python. A change of `RESULTS_ENV`, the GATE 2 check names, `out_prefix`, the replay predicate or the sourcemap parser fails a test until the skill text agrees.
- Plain-mode handoff still has no approval of the current draft bytes. A later change adds an operator approval file.
