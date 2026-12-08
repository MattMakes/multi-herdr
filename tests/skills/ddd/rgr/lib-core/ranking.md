# Ranking: functions of the area with complexity findings

Source: `tests/skills/ddd/complexity-baseline.json`, filtered to the 4 area files. A run of the analyser with the strict default thresholds gives the same 192 findings in 51 functions.

Order: more failing metrics first, then the larger sum of excess over the strict threshold. Excess is (value - threshold) / threshold, and (threshold - value) / threshold for `maintainabilityIndex`. Lines are those of the files before the refactor. Covered is from `coverage-before.txt`: yes, part or no.

Refactor set (step 5): the worst 10 percent of 51 functions is 5. The 5 worst are all critical: `checkSchema`, `parseArgs`, `initWorkspace`, `main`, `markStep`.

| Rank | Function | File:line | Findings | Excess | Critical | Covered |
|---|---|---|---|---|---|---|
| 1 | `checkSchema` | lib/jsonschema.mjs:236 | 12 | 62.12 | yes | part |
| 2 | `parseArgs` | bin/ddd.mjs:71 | 12 | 23.33 | yes | no |
| 3 | `initWorkspace` | lib/manifest.mjs:31 | 11 | 13.04 | yes | no |
| 4 | `main` | bin/ddd.mjs:227 | 10 | 5.66 | yes | part |
| 5 | `markStep` | lib/manifest.mjs:109 | 9 | 7.03 | yes | no |
| 6 | `loadSchemas` | lib/workspace.mjs:61 | 9 | 2.44 | yes | yes |
| 7 | `resolveRef` | lib/jsonschema.mjs:205 | 8 | 3.38 | yes | no |
| 8 | `walk` (in `pyDumps`) | lib/jsonschema.mjs:111 | 8 | 1.71 | no | part |
| 9 | `vocabProblems` | lib/jsonschema.mjs:170 | 7 | 1.64 | yes | part |
| 10 | `checkSchemaCore` | lib/jsonschema.mjs:380 | 7 | 1.38 | yes | part |
| 11 | `pyNum` | lib/jsonschema.mjs:39 | 6 | 3.02 | no | no |
| 12 | `pyStrRepr` | lib/jsonschema.mjs:63 | 6 | 1.69 | no | no |
| 13 | `str` (in `pyDumps`) | lib/jsonschema.mjs:94 | 6 | 1.39 | no | yes |
| 14 | `loadWorkspace` | lib/workspace.mjs:37 | 6 | 0.43 | yes | part |
| 15 | `pyEq` | lib/jsonschema.mjs:133 | 5 | 2.28 | yes | part |
| 16 | `reviewHook` | bin/ddd.mjs:192 | 5 | 2.06 | no | no |
| 17 | `<anonymous>` (reference pass of `buildIndex`) | lib/workspace.mjs:141 | 5 | 1.96 | yes | yes |
| 18 | `parsePath` | lib/workspace.mjs:196 | 5 | 1.39 | no | part |
| 19 | `hasConditional` | lib/jsonschema.mjs:192 | 4 | 1.13 | yes | yes |
| 20 | `<anonymous>` (id pass of `buildIndex`) | lib/workspace.mjs:119 | 4 | 0.60 | yes | yes |
| 21 | `register` | lib/workspace.mjs:103 | 4 | 0.35 | yes | yes |
| 22 | `buildIndex` | lib/workspace.mjs:100 | 3 | 2.75 | yes | yes |
| 23 | `pyDumps` | lib/jsonschema.mjs:93 | 3 | 1.72 | no | yes |
| 24 | `typeOk` | lib/jsonschema.mjs:156 | 3 | 0.88 | yes | yes |
| 25 | `followPath` | lib/workspace.mjs:228 | 3 | 0.37 | no | no |
| 26 | `pyRepr` | lib/jsonschema.mjs:80 | 2 | 0.83 | no | part |
| 27 | `pyTypeName` | lib/jsonschema.mjs:30 | 2 | 0.72 | no | no |
| 28 | `pyIn` | lib/jsonschema.mjs:410 | 2 | 0.33 | yes | part |
| 29 | `add` (in `loadSchemas`) | lib/workspace.mjs:65 | 2 | 0.19 | yes | yes |
| 30 | `convert` | bin/ddd.mjs:133 | 2 | 0.08 | yes | no |
| 31 | `walk` | lib/workspace.mjs:185 | 1 | 0.42 | yes | yes |
| 32 | `runStamp` | bin/ddd.mjs:212 | 1 | 0.33 | yes | no |
| 33 | `realpath` | bin/ddd.mjs:269 | 1 | 0.33 | no | yes |
| 34 | `compileRe` | lib/jsonschema.mjs:152 | 1 | 0.33 | yes | yes |
| 35 | `walkArtifacts` | lib/manifest.mjs:151 | 1 | 0.33 | yes | no |
| 36 | `<anonymous>` (decision options of `buildIndex`) | lib/workspace.mjs:131 | 1 | 0.33 | yes | yes |
| 37 | `collectionOf` | lib/workspace.mjs:240 | 1 | 0.33 | no | yes |
| 38 | `walk` (in `walkArtifacts`) | lib/manifest.mjs:154 | 1 | 0.24 | yes | no |
| 39 | `rec` | lib/workspace.mjs:186 | 1 | 0.20 | yes | yes |
| 40 | `findStringEnd` | lib/workspace.mjs:220 | 1 | 0.20 | no | no |
| 41 | `usesOf` | lib/workspace.mjs:164 | 1 | 0.15 | no | yes |
| 42 | `pyLen` | lib/jsonschema.mjs:146 | 1 | 0.11 | yes | yes |
| 43 | `truthy` | lib/jsonschema.mjs:404 | 1 | 0.11 | yes | yes |
| 44 | `resolvePath` | lib/workspace.mjs:26 | 1 | 0.11 | yes | yes |
| 45 | `usageText` | bin/ddd.mjs:54 | 1 | 0.08 | no | no |
| 46 | `loadSchema` | lib/jsonschema.mjs:420 | 1 | 0.08 | yes | part |
| 47 | `loadJson` | lib/workspace.mjs:10 | 1 | 0.08 | no | part |
| 48 | `findCommand` | bin/ddd.mjs:62 | 1 | 0.00 | yes | part |
| 49 | `setdefault` | lib/manifest.mjs:178 | 1 | 0.00 | yes | no |
| 50 | `pathExists` | lib/workspace.mjs:32 | 1 | 0.00 | yes | yes |
| 51 | `segment` | lib/workspace.mjs:180 | 1 | 0.00 | no | yes |
