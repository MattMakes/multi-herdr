# Use cases of the validator and the review builder

Area files: `skills/ddd-orchestrate/scripts/lib/validate.mjs` (V) and `skills/ddd-orchestrate/scripts/lib/review.mjs` (R). Line numbers are of the files before the refactor.

"critical: yes" means a wrong result can pass a broken design, lose data in `ddd/`, or set a wrong step status.

| # | use case | command line or caller | inputs | outputs | exit codes | deciding functions | critical |
|---|---|---|---|---|---|---|---|
| U1 | `ddd validate` command | `node scripts/bin/ddd.mjs validate [dir] [--step <name>] [--status] [--strict] [--json] [--no-notes]`, dispatched by `bin/ddd.mjs` to V `main` (default export) | argv, the `ddd/` folder | status table and findings on stdout (text or JSON), usage errors on stderr; writes `manifest.json` when a step goes stale | 0 no errors, 1 errors (or warnings with `--strict`), 2 usage error or missing folder | V `main` 795, V `parseArgs` 756, V `validate` 522, V `renderText` 715, V `renderJson` 706 | yes |
| U2 | Parse the validate arguments | V `main` 795; exported `parseArgs` | argv | `{ dddDir, step, status, strict, json, notes, help }` or a `UsageError` | none (main maps a `UsageError` to 2) | V `parseArgs` 756 | yes |
| U3 | Validate a workspace | V `main` 795; R `runGates` 39 (with `persist: false`) | `dddDir`, `{ step, strict, notes, persist }` | report: `ok`, `errors`, `warnings`, `info`, `steps` rows, `next`, `notes`, `stale`, `staleWritten`, `exitCode`; sets stale steps to `stale` in `manifest.json` when `persist` | throws `ExitError` code 2 for a missing folder | V `validate` 522, V `supersedesResolves` 506, V `parseTs` 68, V `pyIn` 30 | yes |
| U4 | Per-step cross-reference checks | V `validate` 590 through `CHECKS` and `checkOrganise` | the parsed step artifacts | errors and warnings per step | none | V `checkUnderstand` 101, `checkDiscover` 117, `checkDecompose` 157, `checkStrategize` 202, `checkConnect` 234, `checkOrganise` 277, `checkDefine` 319, `checkBalance` 363, `checkContracts` 369, `checkCode` 431, `checkDecisions` 481, `parties` 222, `checkRefs` 86, `checkDupes` 94 | yes |
| U5 | Render the report as text | V `main` 821 | report | status table, `next:` line, notes, findings, `RESULT: OK` or `RESULT: FAIL` | none | V `renderText` 715 | no |
| U6 | Render the report as JSON | V `main` 821 with `--json` | report | `{ ddd_dir, ok, errors, warnings, info, steps }` | none | V `renderJson` 706 | no |
| U7 | Exported helpers `ids`, `parseTs`, `MD_ARTIFACTS`, `STEPS`, `FOLDER` | no other file imports them; used inside V | items and key, a timestamp string | id list, `{ epoch, iso }` or null, the Markdown artifact names per step | none | V `ids` 63, V `parseTs` 68 | yes |
| U8 | `ddd review` command | `node scripts/bin/ddd.mjs review [dir] [-o FILE] [--title TITLE] [--no-diagrams] [--relayout]`, dispatched to R `main` (default export) | argv, the `ddd/` folder | SVG and PNG under `ddd/diagrams/`, `review.html` (or `-o`), a summary on stdout, warnings on stderr | 0 page written, 2 usage error, missing folder or no step artifacts | R `main` 359 | no |
| U9 | Run the gates for the review page | R `buildPage` 234; exported `runGates`, `runContractsGate` | `dddDir` | `{ validate, balance, balanceFinal, contracts, errors }`; the contracts gate runs on a temp copy | none (gate failures go to `errors`) | R `runGates` 39, R `balanceGates` 50, R `runContractsGate` 61 | yes |
| U10 | Render the diagrams | R `main` 389; `bin/ddd.mjs` `reviewHook` 204 after `ddd mark` | `dddDir`, `{ relayout }`, env `DDD_RENDER_FAIL`, Chrome | `{ svg, png, note, warnings, skipped }`, files under `ddd/diagrams/` | throws when `DDD_RENDER_FAIL=1` | R `renderDiagrams` 134, R `decisionFileName` 124 | no |
| U11 | Build the review page | R `main` 396; `bin/ddd.mjs` `reviewHook` 200 after `ddd mark` | `dddDir`, `{ out, title, diagrams }` | `{ path, bytes, warnings, items, gates, sections }`, the HTML file | throws when the folder is missing | R `buildPage` 228, R `inlineDiagrams` 94, R `stepStatus` 179, R `stripHtml` 191, R `tabsHtml` 204, R `qualifyDecisionSvg` 128, R `readLayout` 89 | no |
| U12 | Section order of the page | exported `SECTION_ORDER`; used by R `buildPage` | none | the ordered section ids | none | R `buildPage` 280, 313 | no |

Check: each export of V (`STEPS`, `FOLDER`, `MD_ARTIFACTS`, `ids`, `parseTs`, `validate`, `renderJson`, `renderText`, `parseArgs`, `main`, default) and of R (`SECTION_ORDER`, `runGates`, `runContractsGate`, `renderDiagrams`, `buildPage`, `main`, default) is in 1 row.

## Bugs found

None yet.
