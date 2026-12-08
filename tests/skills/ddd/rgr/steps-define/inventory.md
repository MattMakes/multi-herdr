# Use cases of the define step scripts

Area: `skills/ddd-orchestrate/scripts/steps/ddd-define/` (`prefill.mjs`, `render.mjs`).
Line numbers are the lines before the refactor.

Exit codes of both commands: 0 success, 1 an `ExitError` (missing workspace, missing
`decompose.json`, missing `define.json`, unknown context id) or lint errors (render),
2 a usage error from `parseArgs`.

## Commands and step verbs

| Id | Command line or caller | Inputs | Outputs | Exit codes | Deciding functions | Critical |
|---|---|---|---|---|---|---|
| U1 | `ddd define prefill [ddd_dir]` | step JSON files 01 to 06, `manifest.json`, `glossary.md`, old `08-define/define.json` | `08-define/.prefill/system.md` and 1 brief per context; summary lines on stdout; C4 lint line | 0, 1, 2 | `main` prefill.mjs:1311, `run` :1329, `loadWorkspace` :232, `buildFacts` :439, `draftDefine` :1002, `writeBriefs` :1227, `contextBrief` :1102, `systemBrief` :1186 | yes: the briefs and the draft decide what the canvases say |
| U2 | `ddd define prefill --write` | as U1 | also writes `08-define/define.json`, merged with the old canvases | 0, 1, 2 | `draftDefine` :1002, `draftCanvas` :905, `mergeCanvas` :957, `mergeList` :951, `mergeC4` :399 | yes: a wrong merge loses hand-written canvas content in `ddd/` |
| U3 | `ddd define prefill --context ID ...` | as U1, a set of context ids | briefs of those contexts only; other old canvases kept as they are | 0, 1 (unknown id) | `run` :1329, `draftDefine` :1002, `writeBriefs` :1227 | yes: a wrong filter overwrites canvases that were not asked for |
| U4 | `ddd define prefill --json` | as U1 | 1 JSON document `{facts, system, define}` on stdout | 0, 1, 2 | `run` :1329, `buildFacts` :439 | no |
| U5 | `ddd define prefill --print` | as U1 | the summary, then every brief on stdout | 0, 1, 2 | `run` :1329 | no |
| U6 | `ddd define prefill --mode M --depth D` | `interactive` or `auto`; `light`, `standard` or `deep` | `mode` and `depth` of the draft | 0, 2 (invalid choice) | `parseArgs` :1250, `run` :1329 | no |
| U7 | `ddd define render [ddd_dir]` | workspace and `08-define/define.json` | lint warnings; on 0 errors: each canvas file, `08-define/system-context.md`, `glossary.md`; removes `08-define/.prefill/` | 0, 1 (lint errors or no define.json), 2 | `main` render.mjs:551, `run` :569, `lint` :30, `lintC4` prefill.mjs:358, `renderCanvas` :209, `renderSystem` :352, `renderGlossary` :455, `write` :533 | yes: lint decides whether a broken design passes; render writes `ddd/` |
| U8 | `ddd define render --check-only` | as U7 | lint lines only, no file | 0, 1 | `lint` :30 | yes: a wrong lint result passes a broken design |
| U9 | `ddd define render --force` | as U7 | overwrites hand-edited files that have no marker | 0, 1 | `write` :533 | yes: without `--force` a hand edit is kept, with it the file is replaced |
| U10 | `ddd define render --no-glossary` | as U7 | no `glossary.md` write | 0, 1 | `run` :569 | yes: the glossary write is not guarded by the marker |
| U11 | `ddd define render --context ID ...` | as U7 | lint of those canvases only; those canvas files; `.prefill/` kept | 0, 1 | `lint` :30, `run` :569 | yes: the filter decides which files are replaced |

## Exported functions

The only caller outside the area is `scripts/bin/ddd.mjs`, which imports `main` of each file.
`render.mjs` imports the other exports it uses from `prefill.mjs`.

| Id | Function | Caller | Inputs | Outputs | Critical |
|---|---|---|---|---|---|
| E1 | `main` prefill.mjs:1311 | ddd.mjs `main` | argv | exit code; stdout, stderr | yes (U1 to U6) |
| E2 | `main` render.mjs:551 | ddd.mjs `main` | argv | exit code; stdout, stderr | yes (U7 to U11) |
| E3 | `parseArgs` prefill.mjs:1250 | prefill `main`, render `main` | option spec, argv | options object or `{help: true}`; throws `UsageError` | yes: a wrong parse sets `--force` or `--write` |
| E4 | `UsageError` prefill.mjs:1248 | render `main` | message | error class | no |
| E5 | `loadWorkspace` :232 | prefill `run`, render `run` | ddd dir | `{ddd_dir, rel, project_root, manifest, steps, inputs, glossary_md}`; throws `ExitError` | yes: `project_root` decides where canvases are written |
| E6 | `buildFacts` :439 | prefill `run`, render `run` | workspace | `[facts, system]`; throws `ExitError` without decompose | yes |
| E7 | `partyIndex` :327 | render `run` | workspace | map id to `{name, kind}` | no: it only feeds warnings and labels |
| E8 | `lintC4` :358 | render `lint`, prefill `systemBrief`, `run` | Mermaid text | `[errors, warnings]` | yes |
| E9 | `mergeC4` :399 | `draftDefine` | old block, new block | merged block | yes: it keeps hand-added C4 lines |
| E10 | `c4Mermaid` :870 | `draftDefine` | facts, system | Mermaid text | no |
| E11 | `parseGlossary` :261 | `buildFacts`, render `renderGlossary` | glossary text | map section to entries | yes: `renderGlossary` rewrites `glossary.md` from it |
| E12 | `isTodo` :227 | render `lint`, prefill `mergeCanvas`, `run` | any value | boolean | yes: lint uses it to reject drafts |
| E13 | `termKey` :319 | render `lint`, `buildFacts` | term | normalised key | yes: lint uses it to find duplicate terms |
| E14 | `truthy` :32 | render, prefill | any value | Python truthiness | yes: every lint check uses it |
| E15 | `isDict` :40 | render, prefill | any value | boolean | no |
| E16 | `get` :44 | render, prefill | object, key, default | value | no |
| E17 | `or` :49 | render, prefill | values | first truthy value or the last value | no |
| E18 | `pystr` :54 | render, prefill | any value | Python `str()` text | no |
| E19 | `pyrepr` :69 | render, prefill | any value | Python `repr()` text | no |
| E20 | `pycmp` :96 | `sortedUnique` | 2 strings | code-point order | no |
| E21 | `sortedUnique` :108 | render, prefill | items | sorted unique array | no |
| E22 | `plen` :112 | render, prefill | string | code-point length | no |
| E23 | `pyslice` :116 | render, prefill | string, n | first n code points | no |
| E24 | `pystrip` :127 | render, prefill | string | stripped string | no |
| E25 | `pyrstrip` :130 | render, prefill | string, chars | right-stripped string | no |
| E26 | `pylstrip` :138 | `mergeC4` | string | left-stripped string | no |
| E27 | `pystripChars` :141 | `loadWorkspace` | string, chars | stripped string | no |
| E28 | `splitlines` :150 | render, prefill | string | lines | no |
| E29 | `escapeRe` :161 | `names`, `mergeC4` | string | escaped regex text | no |
| E30 | `fill` :168 | `wrap` | text, width, indent | wrapped text | no |
| E31 | `pyjoin` :203 | render `run` | base, path | joined path | no |
| E32 | `kb1` :209 | prefill `run` | byte count | `x.y` KB text | no |
| E33 | `byId` :287 | `buildFacts`, `partyIndex` | items, key | map id to item | no |
| E34 | `alias` :295 | `c4Mermaid` | id | Mermaid alias | no |
| E35 | `label` :300 | `c4Mermaid` | text | Mermaid-safe label | no |
| E36 | `names` :308 | `buildFacts`, `draftCanvas` | text, needles | boolean | no |
| E37 | `wrap` :323 | briefs | text, indent | wrapped text | no |
| E38 | `STEP_FILES`, `PATTERNS`, `JUDGEMENT_KEYS`, `TODO` :5 to :20 | `loadWorkspace`, render `lint`, `run` | constants | constants | no |

## Bugs found

- B1: `buildFacts` (prefill.mjs:811) never suggests the `analysis-context` role. The branch needs a context with no command and at least 1 read model, but `rms` keeps only the read models that inform a command of the context, so it is empty when the context has no command. Pinned by the test "buildFacts never suggests analysis-context for a context without commands".
