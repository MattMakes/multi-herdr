# Ranking: functions of the area with findings

Source: `tests/skills/ddd/complexity-baseline.json` (124 findings in 32 functions of the area). Order: more failing metrics first, then the larger sum of `(value - threshold) / threshold`. Baseline line numbers are from before the comment deletion. "covered" is the state before this ticket: no test loaded an area file.

The baseline has no finding for `inputs.mjs` (see B3 in `inventory.md`). The strict analyser run of today adds these `inputs.mjs` functions: `build` (11 metrics), `parse` (8), `smoke` (7), `distanceFor` (5), `main` (4), `noteVerdict` (3), `truthy` (2), `distanceHint` (2), `load` (1), `byId` (1). None of them is critical.

| Rank | File | Function | Metrics failing | Excess sum | Critical | Covered |
|---|---|---|---|---|---|---|
| 1 | render.mjs | lint | 12 | 140.65 | yes | no |
| 2 | check.mjs | check | 11 | 93.76 | yes | no |
| 3 | brief.mjs | brief | 11 | 46.96 | no | no |
| 4 | mermaid.mjs | mermaid | 10 | 8.47 | no | no |
| 5 | render.mjs | main | 10 | 4.14 | yes | no |
| 6 | render.mjs | renderMd | 9 | 45.96 | yes | no |
| 7 | render.mjs | renderMermaid | 9 | 5.52 | yes | no |
| 8 | organise-lib.mjs | contextFacts | 7 | 3.39 | yes | no |
| 9 | render.mjs | parse | 7 | 3.22 | no | no |
| 10 | organise-lib.mjs | syncChains | 5 | 1.09 | no | no |
| 11 | organise-lib.mjs | crossContextSteps | 4 | 0.98 | yes | no |
| 12 | render.mjs | aliasMap | 3 | 1.03 | yes | no |
| 13 | organise-lib.mjs | repoDeployEvidence | 3 | 0.24 | no | no |
| 14 | render.mjs | kindOf | 2 | 0.45 | yes | no |
| 15 | render.mjs | truthy | 2 | 0.17 | yes | no |
| 16 | organise-lib.mjs | truthy | 2 | 0.17 | yes | no |
| 17 | check.mjs | direction | 2 | 0.10 | yes | no |
| 18 | render.mjs | esc | 1 | 0.33 | yes | no |
| 19 | render.mjs | anonymous callback of `channels.forEach` in lint | 1 | 0.33 | yes | no |
| 20 | organise-lib.mjs | ids | 1 | 0.33 | yes | no |
| 21 | organise-lib.mjs | pyEq | 1 | 0.11 | yes | no |
| 22 | organise-lib.mjs | load | 1 | 0.10 | yes | no |
| 23 | render.mjs | byId | 1 | 0.08 | yes | no |
| 24 | render.mjs | arrowFor | 1 | 0.08 | yes | no |
| 25 | render.mjs | plainWordsBlock | 1 | 0.07 | yes | no |
| 26 | render.mjs | load | 1 | 0.00 | yes | no |
| 27 | render.mjs | nameOf | 1 | 0.00 | yes | no |
| 28 | render.mjs | dependency | 1 | 0.00 | yes | no |
| 29 | brief.mjs | main | 1 | 0.00 | no | no |
| 30 | check.mjs | main | 1 | 0.00 | yes | no |
| 31 | mermaid.mjs | main | 1 | 0.00 | no | no |
| 32 | organise-lib.mjs | resolveDir | 1 | 0.00 | yes | no |

## Chosen for step 5

10 percent of 32 is 3, so the floor of 5 applies. Critical functions first, in rank order:

1. `render.mjs` `lint`
2. `check.mjs` `check`
3. `render.mjs` `main`
4. `render.mjs` `renderMd`
5. `render.mjs` `renderMermaid`
