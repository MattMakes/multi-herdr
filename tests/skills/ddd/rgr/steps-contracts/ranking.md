# Baseline complexity ranking

The baseline reports 171 findings across 41 functions. Baseline line numbers come from `tests/skills/ddd/complexity-baseline.json`. The ranking sorts by failing metric count, then by the largest absolute excess over a strict threshold. The coverage column reflects the baseline suite. The five highest-ranked functions are critical.

| Rank | Baseline function | Findings | Greatest excess | Critical | Covered before | Refactor |
|---:|---|---:|---:|---|---|---|
| 1 | `check.mjs:cmdCheck:114` | 12 | 642725.98 | yes | partial | yes |
| 2 | `prefill.mjs:cmdPrefill:153` | 12 | 378822.35 | yes | partial | yes |
| 3 | `render.mjs:cmdRender:132` | 12 | 259705.90 | yes | partial | yes |
| 4 | `lib.mjs:parseArgs:453` | 12 | 79187.35 | yes | partial | yes |
| 5 | `lib.mjs:crossParty:223` | 11 | 76574.84 | yes | partial | yes |
| 6 | `render.mjs:entryBody:71` | 9 | 57115.16 | yes | partial | no |
| 7 | `check.mjs:verifySchemaFile:35` | 9 | 10595.18 | yes | partial | no |
| 8 | `lib.mjs:runVerb:497` | 9 | 9519.55 | yes | partial | no |
| 9 | `prefill.mjs:draftEntry:66` | 8 | 45836.77 | yes | partial | no |
| 10 | `prefill.mjs:mergeEntry:44` | 8 | 22937.37 | yes | partial | no |
| 11 | `check.mjs:verifyInvalidFile:87` | 6 | 662.93 | yes | partial | no |
| 12 | `lib.mjs:chooseVia:311` | 5 | 6454.31 | yes | partial | no |
| 13 | `render.mjs:payloadRows:39` | 5 | 2959.62 | yes | partial | no |
| 14 | `check.mjs:finish:344` | 4 | 4781.49 | yes | partial | no |
| 15 | `render.mjs:routeLine:60` | 4 | 4431.97 | no | partial | no |
| 16 | `lib.mjs:channelLines:339` | 4 | 3440.98 | no | partial | no |
| 17 | `lib.mjs:findRelationship:360` | 4 | 2559.39 | yes | partial | no |
| 18 | `render.mjs:typeStr:23` | 4 | 1587.46 | no | partial | no |
| 19 | `lib.mjs:partySets:181` | 4 | 120.16 | yes | partial | no |
| 20 | `lib.mjs:loadWorkspace:155` | 3 | 276.50 | yes | partial | no |
| 21 | `check.mjs:verifyExampleFile:69` | 3 | 1.63 | yes | partial | no |
| 22 | `lib.mjs:oneDeployable:275` | 2 | 0.33 | yes | partial | no |
| 23 | `lib.mjs:truthy:49` | 2 | 0.25 | yes | partial | no |
| 24 | `prefill.mjs:isFilled:32` | 2 | 0.25 | yes | no | no |
| 25 | `lib.mjs:canvasRelationship:374` | 1 | 0.83 | yes | partial | no |
| 26 | `lib.mjs:placement:203` | 1 | 0.70 | yes | partial | no |
| 27 | `lib.mjs:propertyNames:140` | 1 | 0.60 | yes | no | no |
| 28 | `lib.mjs:loadJsonOrNull:97` | 1 | 0.50 | yes | partial | no |
| 29 | `lib.mjs:readText:105` | 1 | 0.50 | yes | partial | no |
| 30 | `lib.mjs:ids:110` | 1 | 0.50 | yes | partial | no |
| 31 | `lib.mjs:titlecase:119` | 1 | 0.50 | no | partial | no |
| 32 | `lib.mjs:setEq:295` | 1 | 0.50 | yes | yes | no |
| 33 | `lib.mjs:channelNames:334` | 1 | 0.50 | no | partial | no |
| 34 | `lib.mjs:firstPattern:395` | 1 | 0.50 | yes | partial | no |
| 35 | `lib.mjs:teamsOwning:407` | 1 | 0.21 | yes | partial | no |
| 36 | `lib.mjs:discoverLookup:352` | 1 | 0.10 | yes | yes | no |
| 37 | `lib.mjs:glossaryAnchor:424` | 1 | 0.10 | no | partial | no |
| 38 | `lib.mjs:plainWordsBlock:433` | 1 | 0.10 | no | partial | no |
| 39 | `check.mjs:<anonymous>:103` | 1 | 0.03 | no | partial | no |
| 40 | `lib.mjs:glossaryHeadings:418` | 1 | 0.03 | no | partial | no |
| 41 | `lib.mjs:decomposePattern:386` | 1 | 0.00 | yes | yes | no |
