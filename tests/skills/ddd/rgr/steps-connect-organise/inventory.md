# Use cases: step scripts of connect and organise

Area files: `skills/ddd-orchestrate/scripts/steps/ddd-connect/` (`inputs.mjs`, `render.mjs`) and `skills/ddd-orchestrate/scripts/steps/ddd-organise/` (`brief.mjs`, `check.mjs`, `mermaid.mjs`, `organise-lib.mjs`).

`bin/ddd.mjs` maps `ddd <step> <verb>` to `steps/ddd-<step>/<verb>.mjs` and calls its `main(argv)`. An `ExitError` thrown by a verb becomes its message on stderr and its `exitCode`, which is 1 for every `ExitError` of the area. Line numbers are from the copied files before any refactor.

| # | Use case | Command line or caller | Inputs | Outputs | Exit codes | Deciding functions | Critical |
|---|---|---|---|---|---|---|---|
| U1 | Connect briefing | `ddd connect inputs [<ddd-dir>] [--json]` | manifest, understand, discover, decompose, strategize | Markdown briefing or JSON on stdout | 0 ok, 2 discover or decompose missing, 2 bad flag | `inputs.mjs` `main` 488, `parse` 469, `build` 153, `distanceHint` 75, `distanceFor` 133, `noteVerdict` 114 | no: advisory text, writes nothing |
| U2 | Connect briefing self-test | `ddd connect inputs --smoke` | built-in synthetic workspace | `smoke: OK …` on stdout, `smoke FAIL …` on stderr | 0 pass, 1 fail | `inputs.mjs` `smoke` 426, `build` 153 | no |
| U3 | Connect message-flows to stdout | `ddd connect render [<ddd-dir>]` | `05-connect/connect.json` and the upstream steps | message-flows Markdown on stdout | 0, 2 connect.json missing, 2 bad flag | `render.mjs` `main` 617, `parse` 595, `renderMd` 199, `renderMermaid` 153, `plainWordsBlock` 186 | no: writes nothing |
| U4 | Write flows[].mermaid | `ddd connect render <dir> --write-mermaid` | connect.json | rewrites `05-connect/connect.json` with every key kept and `flows[].mermaid` filled | 0, 2 | `render.mjs` `main` 617, `renderMermaid` 153, `aliasMap` 129, `arrowFor` 145, `esc` 75 | yes: overwrites data in `ddd/` |
| U5 | Write message-flows.md | `ddd connect render <dir> --write-md` | connect.json and upstream | writes `05-connect/message-flows.md` | 0, 2 | `render.mjs` `main` 617, `renderMd` 199 | yes: overwrites data in `ddd/` |
| U6 | Connect lint gate | `ddd connect render <dir> --check [--quiet]` | connect.json and upstream | `ERROR`, `WARN`, `info` lines and `RESULT:` on stdout | 0 no errors, 1 errors, 2 | `render.mjs` `main` 617, `lint` 343, `World` 79, `dependency` 334 | yes: a wrong result passes a broken design |
| U7 | `renderMermaid` export | not called from another file today; called by `main` and `renderMd` | flow, `World` | sequence diagram text | none | `render.mjs` `renderMermaid` 153 | yes: through U4 |
| U8 | `renderMd` export | not called from another file today; called by `main` | `World` | Markdown text | none | `render.mjs` `renderMd` 199 | yes: through U5 |
| U9 | `lint` export | not called from another file today; called by `main` | `World` | `Lint` with errors, warnings, info | none | `render.mjs` `lint` 343 | yes: through U6 |
| U10 | Organise briefing | `ddd organise brief <ddd-dir>` | all steps up to connect, repo root listing | briefing on stdout | 0, 2 no args (prints DOC), 1 decompose missing, 1 not a directory, 1 invalid JSON | `brief.mjs` `main` 125, `brief` 9; `organise-lib.mjs` `contextFacts` 72, `crossContextSteps` 101, `syncChains` 117, `repoDeployEvidence` 138 | no: advisory text |
| U11 | Organise check gate | `ddd organise check <ddd-dir>` | organise, manifest, decompose, strategize, connect | interaction lines, runtime lines, `[ERROR]`, `[warning]`, `[info]` lines and `RESULT:` | 0 no errors, 1 errors, 1 organise missing, 2 no args, 1 not a directory, 1 invalid JSON | `check.mjs` `main` 200, `check` 19, `direction` 9; `organise-lib.mjs` `contextFacts` 72, `crossContextSteps` 101, `load` 58, `resolveDir` 154, `pyEq` 50 | yes: a wrong result passes a broken design |
| U12 | Organise team diagram | `ddd organise mermaid <ddd-dir>` | organise, decompose, strategize | mermaid flowchart on stdout | 0, 1 organise missing, 2 no args | `mermaid.mjs` `main` 50, `mermaid` 9 | no: writes nothing |
| U13 | `organise-lib.mjs` helpers | imported by `brief.mjs`, `check.mjs`, `mermaid.mjs` | JSON documents | `DOC`, `FILES`, `RANK`, `KEBAB`, `out`, `print`, `isDict`, `has`, `get`, `list`, `truthy`, `or`, `dictOr`, `cmp`, `sortedStr`, `pyEq`, `strLen`, `ljust`, `load`, `ids`, `contextFacts`, `crossContextSteps`, `syncChains`, `repoDeployEvidence`, `resolveDir` | `load` and `resolveDir` throw `ExitError` | as listed in U10 to U12 | yes for `load`, `resolveDir`, `contextFacts`, `crossContextSteps`, `pyEq` (they decide U11); no for the rest |
| U14 | `inputs.mjs` `build` export | not called from another file today; called by `main` and `smoke` | ddd dir | `[briefing, text]` | throws `MissingInput` | see U1 | no |
| U15 | `brief`, `check`, `mermaid` exports | called by the `main` of their own file | ddd dir | see U10 to U12 | see U10 to U12 | see U10 to U12 | as U10 to U12 |

Each exported function of the area is in 1 row: `inputs.mjs` `build` (U14), `main` (U1); `render.mjs` `renderMermaid` (U7), `renderMd` (U8), `lint` (U9), `main` (U3); `brief.mjs` `brief` (U15), `main` (U10); `check.mjs` `check` (U15), `main` (U11); `mermaid.mjs` `mermaid` (U15), `main` (U12); `organise-lib.mjs` every export (U13). A default export is the same function as `main`.

## Bugs found

- B1: `ddd connect render --quiet` is parsed but has no effect. The usage text says that `--check --quiet` prints only the findings and `RESULT`, but the output is the same as `--check`. Pinned in `connect-render-main.test.mjs`.
- B2: `ddd connect inputs --smoke` looks for the mealkit fixture at `skills/ddd-orchestrate/shared/examples/mealkit/ddd`, which does not exist in this repository, so it always skips the fixture half of the self-test.
- B4: the organise DOC says exit 2 for a usage or IO problem, but a missing `organise.json` or `decompose.json`, a path that is not a directory and invalid JSON exit 1, the same code as a `check` that found errors. Pinned in `organise-check.test.mjs`.
- B3: `inputs.mjs` joins pair keys with a literal NUL byte in the source text, so git and grep treat the file as binary. `tests/skills/ddd/complexity-baseline.json` has no finding for `inputs.mjs`, but the analyser run of today reports 44 findings in it under the strict default thresholds.
