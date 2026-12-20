# Ranking of the area functions with findings

Source: `tests/skills/ddd/complexity-baseline.json` (the strict default thresholds; the same 290 findings come from a run of the analyser without a config).
Order: more failing metrics first, then the larger excess. Excess is the sum over the failing metrics of (value - threshold) / threshold, or (threshold - value) / threshold for maintainabilityIndex.
Line is the baseline line. Covered is the coverage of the check before this task: no area file is loaded, so no function is covered.
Strict count before the refactor: 290 findings. Command, run from the repository root, which has no analyser config: `node <complexity-sweep>/code/cli/dist/index.js --format json --threshold-action none skills/ddd-orchestrate/scripts/steps/ddd-define/prefill.mjs skills/ddd-orchestrate/scripts/steps/ddd-define/render.mjs`, count of `violations`.
63 functions have findings. The worst 10 percent, rounded up, is 7: ranks 1 to 7 are refactored.

| Rank | File | Function | Line | Failing metrics | Excess | Critical | Covered | Refactor |
|---|---|---|---|---|---|---|---|---|
| 1 | prefill.mjs | `buildFacts` | 504 | 13 | 225.49 | yes | no | yes |
| 2 | render.mjs | `lint` | 53 | 13 | 75.61 | yes | no | yes |
| 3 | prefill.mjs | `lintC4` | 420 | 13 | 12.25 | yes | no | yes |
| 4 | prefill.mjs | `parseArgs` | 1339 | 12 | 14.79 | yes | no | yes |
| 5 | prefill.mjs | `mergeCanvas` | 1037 | 12 | 9.45 | yes | no | yes |
| 6 | render.mjs | `renderCanvas` | 234 | 11 | 37.49 | no | no | yes |
| 7 | render.mjs | `renderGlossary` | 483 | 11 | 27.35 | yes | no | yes |
| 8 | render.mjs | `run` | 603 | 11 | 5.07 | yes | no | no |
| 9 | render.mjs | `renderSystem` | 379 | 10 | 27.49 | no | no | no |
| 10 | prefill.mjs | `contextBrief` | 1185 | 10 | 24.34 | no | no | no |
| 11 | prefill.mjs | `systemBrief` | 1269 | 10 | 11.38 | no | no | no |
| 12 | prefill.mjs | `draftDefine` | 1084 | 10 | 9.56 | yes | no | no |
| 13 | prefill.mjs | `c4Mermaid` | 947 | 10 | 7.21 | no | no | no |
| 14 | prefill.mjs | `pyrepr` | 109 | 10 | 4.84 | no | no | no |
| 15 | prefill.mjs | `run` | 1419 | 10 | 4.7 | yes | no | no |
| 16 | prefill.mjs | `draftCanvas` | 983 | 8 | 3.31 | yes | no | no |
| 17 | prefill.mjs | `fill` | 215 | 8 | 2.99 | no | no | no |
| 18 | prefill.mjs | `loadWorkspace` | 282 | 7 | 3.69 | yes | no | no |
| 19 | prefill.mjs | `partyIndex` | 385 | 7 | 3.05 | no | no | no |
| 20 | prefill.mjs | `relationshipFor` | 696 | 7 | 2.17 | yes | no | no |
| 21 | prefill.mjs | `mergeC4` | 463 | 7 | 1.17 | yes | no | no |
| 22 | prefill.mjs | `add` | 615 | 6 | 2.68 | yes | no | no |
| 23 | prefill.mjs | `parseGlossary` | 312 | 6 | 1.51 | yes | no | no |
| 24 | prefill.mjs | `rows` | 1167 | 5 | 2.1 | no | no | no |
| 25 | prefill.mjs | `writeBriefs` | 1311 | 5 | 0.13 | no | no | no |
| 26 | prefill.mjs | `pycmp` | 136 | 4 | 0.77 | no | no | no |
| 27 | prefill.mjs | `putTerm` | 747 | 4 | 0.44 | yes | no | no |
| 28 | prefill.mjs | `truthy` | 68 | 3 | 0.45 | yes | no | no |
| 29 | prefill.mjs | `partyKind` | 544 | 3 | 0.38 | yes | no | no |
| 30 | prefill.mjs | `main` | 1401 | 3 | 0.15 | yes | no | no |
| 31 | render.mjs | `main` | 585 | 3 | 0.15 | yes | no | no |
| 32 | prefill.mjs | `pystr` | 92 | 2 | 0.72 | no | no | no |
| 33 | prefill.mjs | `msgKind` | 569 | 2 | 0.45 | yes | no | no |
| 34 | prefill.mjs | `expandTabs` | 240 | 2 | 0.31 | no | no | no |
| 35 | prefill.mjs | `names` | 363 | 2 | 0.27 | no | no | no |
| 36 | prefill.mjs | `deepEqual` | 266 | 2 | 0.24 | no | no | no |
| 37 | prefill.mjs | `pystripChars` | 181 | 2 | 0.23 | no | no | no |
| 38 | prefill.mjs | `relBetween` | 563 | 1 | 0.56 | yes | no | no |
| 39 | render.mjs | `payload` | 214 | 1 | 0.46 | no | no | no |
| 40 | prefill.mjs | `or` | 87 | 1 | 0.33 | no | no | no |
| 41 | prefill.mjs | `split` | 465 | 1 | 0.33 | yes | no | no |
| 42 | prefill.mjs | `find` | 609 | 1 | 0.33 | yes | no | no |
| 43 | prefill.mjs | `addA` | 1101 | 1 | 0.33 | yes | no | no |
| 44 | prefill.mjs | `addQ` | 1105 | 1 | 0.33 | yes | no | no |
| 45 | prefill.mjs | `addN` | 1109 | 1 | 0.33 | yes | no | no |
| 46 | render.mjs | `pname` | 187 | 1 | 0.33 | no | no | no |
| 47 | render.mjs | `pkind` | 192 | 1 | 0.33 | no | no | no |
| 48 | render.mjs | `mname` | 197 | 1 | 0.33 | no | no | no |
| 49 | prefill.mjs | `partyName` | 555 | 1 | 0.2 | no | no | no |
| 50 | prefill.mjs | `splitArgs` | 406 | 1 | 0.11 | no | no | no |
| 51 | prefill.mjs | `mergeList` | 1030 | 1 | 0.11 | yes | no | no |
| 52 | render.mjs | `via` | 204 | 1 | 0.11 | no | no | no |
| 53 | render.mjs | `readModel` | 225 | 1 | 0.11 | no | no | no |
| 54 | render.mjs | `write` | 567 | 1 | 0.1 | yes | no | no |
| 55 | prefill.mjs | `byId` | 338 | 1 | 0.08 | no | no | no |
| 56 | prefill.mjs | `sysAlias` | 476 | 1 | 0.07 | yes | no | no |
| 57 | render.mjs | `plainWordsBlock` | 365 | 1 | 0.07 | no | no | no |
| 58 | prefill.mjs | `pyfloat` | 101 | 1 | 0.03 | no | no | no |
| 59 | prefill.mjs | `pyrstrip` | 170 | 1 | 0.03 | no | no | no |
| 60 | prefill.mjs | `get` | 81 | 1 | 0.0 | no | no | no |
| 61 | prefill.mjs | `splitlines` | 191 | 1 | 0.0 | no | no | no |
| 62 | prefill.mjs | `contractOf` | 690 | 1 | 0.0 | yes | no | no |
| 63 | prefill.mjs | `nextId` | 1093 | 1 | 0.0 | yes | no | no |
