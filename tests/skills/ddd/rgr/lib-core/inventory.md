# Inventory: CLI entry, manifest, workspace loader, JSON schema checker

Area files:

- `skills/ddd-orchestrate/scripts/bin/ddd.mjs` (B)
- `skills/ddd-orchestrate/scripts/lib/manifest.mjs` (M)
- `skills/ddd-orchestrate/scripts/lib/workspace.mjs` (W)
- `skills/ddd-orchestrate/scripts/lib/jsonschema.mjs` (J)

Line numbers are those of the files before the refactor.

## Commands

| # | Command line | Inputs | Outputs | Exit codes | Deciding functions | Critical |
|---|---|---|---|---|---|---|
| U1 | `ddd` | none | usage on stderr | 2 | `main` B:227 | no |
| U2 | `ddd --help`, `ddd -h` | none | usage on stdout | 0 | `main` B:227, `usageText` B:54 | no |
| U3 | `ddd <unknown words>` | argv | `ddd: unknown command '<w1 w2>'` and usage on stderr | 2 | `main` B:227, `findCommand` B:62 | yes: a wrong match runs the wrong command |
| U4 | `ddd init [--dir ddd] --project <slug> [flags]` | flags of `INIT_SPEC` B:144 | `ddd/manifest.json` created or updated, `ddd/glossary.md` created once; stdout `created|updated <file>` and `mode=.. depth=.. scale_target={..}` | 0; 1 when a new manifest has no `--project` or `--from-understand` is unreadable; 2 on a usage error | `runInit` B:175, `parseArgs` B:71, `convert` B:133, `initWorkspace` M:31 | yes: it writes the manifest |
| U5 | `ddd mark [--dir ddd] <step> <status> [flags]` | step in `STEPS`, status in `STATUSES`, flags of `MARK_SPEC` B:161 | manifest step entry: `status`, `updated`, `mode`, `artifacts`, `open_questions`, `note`; stdout `<step>: <status> (N open questions), N artifacts`; then the review page hook on stderr | 0; 1 when `manifest.json` is missing; 2 on a usage error | `runMark` B:183, `parseArgs` B:71, `markStep` M:109, `walkArtifacts` M:151, `stepFolder` M:147, `reviewHook` B:192 | yes: it sets the step status |
| U6 | `ddd stamp <step.json> [...]` | JSON files | each file gets `produced_at`; stdout `<file>: produced_at=<ts>` | 0; 1 on the first unreadable file, with the earlier files stamped | `runStamp` B:212, `stamp` M:167 | yes: `produced_at` drives the staleness cascade |
| U7 | `ddd validate`, `ddd review`, `ddd plan`, `ddd balance`, `ddd <step> <verb>`, `ddd <define|code|contracts> <check-context|merge>`, `ddd export blueprint`, `ddd decision render` | argv after the command words; `passWords` commands also get the words | the module's own output | the module's return value; else `process.exitCode`, else 0; 2 when the module file is missing or exports no `main()`/default function | `main` B:227, `findCommand` B:62, `COMMANDS` B:29 | yes: it decides what each command loads |
| U8 | any command with a usage error | argv | `usage: ddd <cmd> <usage>` and `ddd <cmd>: error: <msg>` on stderr | 2 | `main` B:255, `parseArgs` B:71, `convert` B:133 | yes: a wrong parse can record a wrong status |
| U9 | any command that throws `ExitError` | none | the message on stderr | the error's code | `main` B:259, `ExitError` M:24 | yes |
| U10 | `ddd <cmd> --help` for `init`, `mark`, `stamp` | `-h` or `--help` | `usage: ddd <cmd> <usage>` on stdout | 0 | `parseArgs` B:87, `runInit`, `runMark`, `runStamp` | no |

## Exported functions

| # | Function | Callers | Inputs | Outputs | Errors | Critical |
|---|---|---|---|---|---|---|
| E1 | `main` B:227 | the `ddd` binary, `tests/skills/ddd/cli_smoke.test.mjs` | argv | exit code | rethrows a non-usage, non-exit error | yes (U1 to U9) |
| E2 | `usageText` B:54, `COMMANDS` B:29 | `main`, the upstream tests | none | usage text | none | no |
| E3 | `initWorkspace` M:31 | `runInit` | options object | `{ path, stdout }` and files written | `ExitError` 1 | yes (U4) |
| E4 | `markStep` M:109 | `runMark` | dir, step, status, options | `{ path, entry, stdout }` and manifest written | `ExitError` 1 | yes (U5) |
| E5 | `stamp` M:167 | `runStamp` | file, timestamp | stdout line, file written | throws on bad JSON | yes (U6) |
| E6 | `stepFolder` M:147 | `markStep` | step | `NN-step` | none | yes: a wrong folder hides the step's artifacts |
| E7 | `now` M:8 | `initWorkspace`, `markStep`, `stamp`, `lib/validate.mjs`, 5 step scripts | none | ISO time without milliseconds | none | no |
| E8 | `readManifest` M:12, `writeManifest` M:16, `writeJson` M:20 | `initWorkspace`, `markStep`, `stamp`, `lib/validate.mjs`, `steps/ddd-strategize/render.mjs` | file, value | parsed JSON; 2-space JSON plus newline | throws on bad JSON | yes: they write `ddd/` |
| E9 | `ExitError` M:24, `STEPS` M:5, `STATUSES` M:6 | `ddd.mjs`, `lib/validate.mjs`, step scripts | message, code | error with `exitCode`, default 1 | none | yes (U9) |
| E10 | `loadWorkspace` W:37 | `lib/review.mjs`, `lib/render/diagrams/decision.mjs`, `lib/render/export/blueprint.mjs`, step scripts of define, code, contracts | ddd dir | `{ dddDir, projectRoot, manifest, steps, files, problems, schemas, glossary, glossaryPath, index }` | a bad step JSON goes to `problems` | yes: it decides what each command loads |
| E11 | `projectRoot` W:18, `resolvePath` W:26, `pathExists` W:32 | `lib/validate.mjs`, `steps/ddd-contracts/lib.mjs`, renderers | path, ddd dir, manifest | absolute path or boolean | none | yes: a wrong root fails or passes path checks |
| E12 | `loadJson` W:10 | `loadWorkspace`, `loadSchemas` | file | value or `null` | swallows read and parse errors | no |
| E13 | `buildIndex` W:100 | `loadWorkspace` | step docs | `Map` of id entries with `referencedBy` and `also` | none | yes: cross-step references in validate and review |
| E14 | `resolveId` W:160, `usesOf` W:164 | `lib/render/explorers/html.mjs`, `lib/render/explorers/artifacts.mjs` | index, id, step | entry or `null`; reference list | none | no |
| E15 | `parsePath` W:196, `followPath` W:228, `collectionOf` W:240 | `buildIndex`, the upstream tests | path text | segments; value; collection name | throws `bad path`, `unterminated key` | no |
| E16 | `FOLDER` W:5, `STEP_NO` W:6, `STEPS` W:4 | `lib/validate.mjs`, renderers, `steps/ddd-contracts/lib.mjs` | none | constants | none | yes: a wrong folder hides a step |
| E17 | `checkSchema` J:236 | `steps/ddd-contracts/check.mjs`, `lib/render/export/blueprint.mjs` | value, schema, path, output list, root | problem lines pushed to the list | none | yes: a missed problem passes a broken contract |
| E18 | `checkSchemaCore` J:380 | `lib/validate.mjs` | value, schema, path, output list | problem lines | none | yes: the schema check of every step file |
| E19 | `vocabProblems` J:170, `hasConditional` J:192 | `steps/ddd-contracts/check.mjs` | schema, path, output list | problem lines; boolean | none | yes: a missed keyword passes an unenforced contract |
| E20 | `resolveRef` J:205 | `checkSchema`, `lib/render/explorers/contracts.mjs` | schema, root | the referenced subschema | none | yes |
| E21 | `typeOk` J:156 | `checkSchema`, `checkSchemaCore` | value, type | boolean | none | yes |
| E22 | `pyDumps` J:93, `pyRepr` J:80, `pyStr` J:89, `pyStrRepr` J:63, `pyNum` J:39, `pyTypeName` J:30, `pyEq` J:133 | `initWorkspace`, `lib/validate.mjs`, every step script | value | Python-compatible text; Python equality | none | no: they format messages; `pyEq` is critical through `enum` and `const` |
| E23 | `loadSchema` J:420, `SCHEMA_DIR` J:6, `SCHEMA_KEYWORDS` J:8 | `lib/validate.mjs`, `vocabProblems` | step name | schema or `null` | swallows read errors | yes: a missing schema skips the step check |

## Bugs found

- B1: `checkSchema` J:326 applies an `items` array (the draft 4 tuple form) to each item as 1 schema. An array is not a dict, so no item is checked. Pinned in `check_schema.test.mjs`, "an items list is not applied to the items".
- B2: `walkArtifacts` M:152 makes artifact paths relative to the parent of the ddd dir, but relative to the ddd dir itself when `--dir` ends with a slash. `ddd mark --dir ddd/` records `02-discover/x.json`, and `ddd mark --dir ddd` records `ddd/02-discover/x.json`. Pinned in `mark.test.mjs`.
- B3: `markStep` M:132 refreshes `artifacts` only for `done` and `draft`. A `pending`, `skipped` or `stale` mark keeps the old list. Pinned in `mark.test.mjs`. This can be intended.
- B4: `runStamp` B:212 stops at the 1st unreadable file and exits 1, but the files before it stay stamped. Pinned in `stamp.test.mjs`. This can be intended.

## Branches no command reaches

- `parseArgs` B:96 (`store_true`), B:118 (positional `nargs: "*"`) and B:120 (positional `nargs: "?"`): `INIT_SPEC` and `MARK_SPEC` use none of them.
- `main` B:247 (a module that exports no `main()`): every module file that exists exports one.
- `main` B:251 (`passWords`) and B:253 (`process.exitCode` fallback): the fan-out modules do not exist, and every existing module returns a number.
