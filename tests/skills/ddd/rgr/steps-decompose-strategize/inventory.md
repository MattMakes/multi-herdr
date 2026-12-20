# Use cases: step scripts of decompose and strategize

Area files: `skills/ddd-orchestrate/scripts/steps/ddd-decompose/{check,worksheet}.mjs`, `skills/ddd-orchestrate/scripts/steps/ddd-strategize/{lint,render,worksheet}.mjs`.

The only caller of each file is the CLI entry `skills/ddd-orchestrate/scripts/bin/ddd.mjs` (`main`, the dynamic `import` of `cmd.module`). It calls the `main` export (or `default`, the same function) with the arguments after the command words. No other file imports an area file. Line numbers are of the files before the refactor.

| Id | Command or caller | Inputs | Outputs | Exit codes | Deciding functions | Critical |
|---|---|---|---|---|---|---|
| U1 | `ddd decompose check <ddd-dir> [--json]` | `03-decompose/decompose.json` (required), `02-discover/discover.json`, `01-understand/understand.json`, `manifest.json` (each optional) | Report on stdout: header, ownership matrix, orphans, errors, warnings, notes, `RESULT: OK\|FAIL`. With `--json`: 1 JSON object `{ok, errors, warnings, notes, matrix, orphans, duplicates, straddling_aggregates, written}` | 0 no error, 1 errors, 2 usage, missing file or invalid JSON (stderr) | `main` check.mjs:212, `ids` :81, `slug` :85, `scaleBand` :89, `parseTs` :97 | yes: it is the gate of the decompose step. A wrong rule passes a broken design |
| U2 | `ddd decompose check <ddd-dir> --stamp` | as U1 | Writes `produced_at` = now into `decompose.json`, in place or re-dumped; prints `wrote produced_at (<mode>)` | as U1 | `main` :212, `writeBack` :125, `patchStringKey` :117 | yes: it writes `ddd/` and sets the staleness of the step |
| U3 | `ddd decompose check <ddd-dir> --write-map` | as U1 | Writes `context_map_mermaid` from `relationships[]` into `decompose.json` | as U1 | `renderMap` :103 (exported), `writeBack` :125 | yes: it writes `ddd/` |
| U4 | `ddd decompose check <ddd-dir> --sync-glossary` | as U1 plus `glossary.md` (optional) | Appends missing `## <Context> context` headings and `**Term** — meaning` lines to `glossary.md`; never rewrites a line | as U1 | `syncGlossary` :145 | yes: it writes `ddd/glossary.md` |
| U5 | `ddd decompose check` argument parsing | argv | `-h` prints help; unique flag prefixes; `--` ends flags | 0 help, 2 usage error | `parseArgs` :186 | no |
| U6 | `ddd decompose worksheet <ddd-dir> [--json]` | `02-discover/discover.json` (required), `understand.json`, `manifest.json` | Boundary worksheet text (sections 0 to 9) or the same data as JSON | 0 ok, 2 usage, missing or invalid discover.json | `main` worksheet.mjs:94, `byId` :52, `scaleBand` :60, `eventActor` :135, `termsNaming` :226, `existingHint` :253, `parseArgs` :68 | no: signals only, it writes nothing and decides no status |
| U7 | `ddd strategize lint [<ddd-dir>]` | `04-strategize/strategize.json` (required), `decompose.json`, `understand.json`, `manifest.json` | `ERROR`, `WARN`, `NOTE` lines and 1 summary line on stdout | 0 no error, 1 errors, missing or invalid file | `main` lint.mjs:49, `load` :44, `num` :40, `strLen` :42 | yes: it is the gate of the strategize step |
| U8 | `ddd strategize render [<ddd-dir>] [--stdout] [--styled] [--out PATH]` | `strategize.json` (required), `decompose.json`, `understand.json`, `discover.json`, `manifest.json` | `04-strategize/core-domain-chart.md` (or PATH, or stdout) | 0 rendered, 2 missing or invalid file | `main` render.mjs:286, `render` :170 (exported), `buildMermaid` :93, `contextProfiles` :129, `vendorOf` :142, `plainWordsBlock` :157, `label` :54, `cell` :61, `clamp` :65, `fixed2` :73, `tokens` :84 | yes: it writes `ddd/` |
| U9 | `ddd strategize render [<ddd-dir>] --update-json` | as U8 | Also writes `chart_mermaid` and `produced_at` = now into `strategize.json` | as U8 | `main` :286, `buildMermaid` :93 | yes: it writes `ddd/` and sets the staleness of the step |
| U10 | `ddd strategize worksheet <ddd-dir> [--json]` | `03-decompose/decompose.json` (required), `understand.json`, `discover.json`, `manifest.json` | Header and 1 sheet per subdomain, or the same data as JSON | 0 ok, 2 usage, missing or invalid file | `main` worksheet.mjs:100, `byId` :57, `toks` :65, `parseArgs` :74 | no: signals only |

Exported functions: `check.mjs` `main`, `renderMap`, `default` (U1 to U5, U3); `decompose/worksheet.mjs` `main`, `default` (U6); `lint.mjs` `main`, `default` (U7); `render.mjs` `main`, `render`, `default` (U8, U9); `strategize/worksheet.mjs` `main`, `default` (U10).

## Bugs found

- B1: `ddd strategize render <ddd-dir> --out` with no value after `--out`. `main` (render.mjs:297) sets `outPath` to `null` and writes the default `core-domain-chart.md` with exit 0. A usage error is the expected result. Pinned in `render.test.mjs`.
- B2: `ddd strategize lint` reports an invalid `decompose.json`, `understand.json` or `manifest.json` on stderr as `error: <message>` and exits 1, but an invalid `strategize.json` goes to stdout as `ERROR invalid JSON …`. The two channels differ for the same kind of fault. Pinned in `lint.test.mjs`.
- B3: `ddd decompose worksheet` reads `understand.json` and `manifest.json` outside its `try`. An invalid one throws out of `main` instead of exit 2. Pinned in `decompose-worksheet.test.mjs`.
