# Ranking: functions of the area with complexity findings

Source: `tests/skills/ddd/complexity-baseline.json`, 214 findings in 58 functions of the area. The lines are the baseline lines.
Order: more failing metrics first, then the larger summed excess over the strict threshold (`(value - threshold) / threshold`, inverted for `maintainabilityIndex`).
Critical: the use case of the function is critical in `inventory.md`.
Covered: line coverage before this task. No area file was loaded by a test (see `coverage-before.txt`).

Refactor set (step 5): 10 percent of 58 is 5.8, so 6 functions, critical first: ranks 2, 3, 7, 8, 9 and 10.
Rank 1 (`lint`) and ranks 4 to 6 (`render`, `diagram`, `phaseTable`) are not critical and stay for a later round.

| Rank | File | Function | Line | Metrics | Excess | Critical | Covered |
|---|---|---|---|---|---|---|---|
| 1 | `ddd-discover/lint.mjs` | `lint` | 104 | 12 | 102.36 | no | no |
| 2 | `ddd-discover/glossary.mjs` | `<anonymous>` (body of `main`) | 83 | 12 | 16.13 | yes | no |
| 3 | `ddd-discover/_args.mjs` | `parseArgs` | 14 | 12 | 13.67 | yes | no |
| 4 | `ddd-discover/render.mjs` | `render` | 274 | 10 | 34.27 | no | no |
| 5 | `ddd-discover/render.mjs` | `diagram` | 138 | 10 | 25.68 | no | no |
| 6 | `ddd-discover/render.mjs` | `phaseTable` | 237 | 10 | 6.75 | no | no |
| 7 | `ddd-understand/lint.mjs` | `checkMarkdown` | 451 | 10 | 6.17 | yes | no |
| 8 | `ddd-understand/lint.mjs` | `checkVpLinks` | 275 | 10 | 6.00 | yes | no |
| 9 | `ddd-understand/lint.mjs` | `main` | 543 | 10 | 5.33 | yes | no |
| 10 | `ddd-understand/lint.mjs` | `checkMethod` | 347 | 9 | 12.56 | yes | no |
| 11 | `ddd-understand/lint.mjs` | `<anonymous>` (callback in `checkAlternatives`) | 243 | 7 | 3.82 | yes | no |
| 12 | `ddd-understand/lint.mjs` | `<anonymous>` (callback in `checkVpLinks`) | 296 | 7 | 1.51 | yes | no |
| 13 | `ddd-understand/lint.mjs` | `<anonymous>` (callback in `checkNotes`) | 198 | 6 | 1.47 | yes | no |
| 14 | `ddd-understand/lint.mjs` | `checkSystem` | 164 | 6 | 1.32 | yes | no |
| 15 | `ddd-understand/lint.mjs` | `checkManifest` | 403 | 6 | 0.97 | yes | no |
| 16 | `ddd-understand/lint.mjs` | `checkEnvelope` | 144 | 5 | 1.58 | yes | no |
| 17 | `ddd-understand/lint.mjs` | `parseArgs` | 526 | 5 | 1.22 | yes | no |
| 18 | `ddd-understand/lint.mjs` | `checkRefs` | 126 | 5 | 1.16 | yes | no |
| 19 | `ddd-discover/render.mjs` | `<anonymous>` (body of `main`) | 422 | 5 | 0.93 | no | no |
| 20 | `ddd-understand/lint.mjs` | `checkAlternatives` | 223 | 4 | 0.91 | yes | no |
| 21 | `ddd-understand/lint.mjs` | `checkNotes` | 188 | 3 | 1.34 | yes | no |
| 22 | `ddd-discover/_args.mjs` | `manifestTitle` | 107 | 3 | 0.69 | yes | no |
| 23 | `ddd-discover/_args.mjs` | `readJson` | 89 | 3 | 0.68 | yes | no |
| 24 | `ddd-discover/lint.mjs` | `noteCovers` | 89 | 3 | 0.36 | no | no |
| 25 | `ddd-discover/_args.mjs` | `runCommand` | 68 | 3 | 0.30 | yes | no |
| 26 | `ddd-discover/glossary.mjs` | `main` | 78 | 2 | 2.66 | yes | no |
| 27 | `ddd-understand/lint.mjs` | `mdItems` | 499 | 2 | 0.56 | yes | no |
| 28 | `ddd-discover/render.mjs` | `main` | 417 | 2 | 0.36 | no | no |
| 29 | `ddd-understand/lint.mjs` | `pyEqual` | 432 | 2 | 0.20 | yes | no |
| 30 | `ddd-discover/render.mjs` | `plainWordsBlock` | 70 | 2 | 0.07 | no | no |
| 31 | `ddd-understand/lint.mjs` | `checkIds` | 113 | 1 | 0.73 | yes | no |
| 32 | `ddd-discover/_args.mjs` | `cmp` | 146 | 1 | 0.56 | no | no |
| 33 | `ddd-discover/lint.mjs` | `main` | 325 | 1 | 0.39 | no | no |
| 34 | `ddd-discover/_args.mjs` | `sortedBy` | 164 | 1 | 0.33 | no | no |
| 35 | `ddd-discover/lint.mjs` | `ids` | 63 | 1 | 0.33 | no | no |
| 36 | `ddd-discover/lint.mjs` | `quoted` | 80 | 1 | 0.33 | no | no |
| 37 | `ddd-discover/render.mjs` | `phaseEvents` | 125 | 1 | 0.33 | no | no |
| 38 | `ddd-discover/render.mjs` | `unphased` | 129 | 1 | 0.33 | no | no |
| 39 | `ddd-discover/render.mjs` | `allEvents` | 133 | 1 | 0.33 | no | no |
| 40 | `ddd-discover/render.mjs` | `firstTruthy` | 398 | 1 | 0.33 | no | no |
| 41 | `ddd-understand/lint.mjs` | `idsOf` | 101 | 1 | 0.33 | yes | no |
| 42 | `ddd-understand/lint.mjs` | `<anonymous>` (callback in `checkEnvelope`) | 158 | 1 | 0.33 | yes | no |
| 43 | `ddd-understand/lint.mjs` | `checkInputsExist` | 440 | 1 | 0.25 | yes | no |
| 44 | `ddd-discover/glossary.mjs` | `splitSections` | 51 | 1 | 0.11 | yes | no |
| 45 | `ddd-discover/glossary.mjs` | `trim` | 63 | 1 | 0.11 | yes | no |
| 46 | `ddd-discover/glossary.mjs` | `fmt` | 32 | 1 | 0.11 | yes | no |
| 47 | `ddd-discover/lint.mjs` | `contentWords` | 72 | 1 | 0.08 | no | no |
| 48 | `ddd-discover/_args.mjs` | `cmpTuple` | 156 | 1 | 0.07 | no | no |
| 49 | `ddd-understand/lint.mjs` | `<anonymous>` (callback in `checkIds`) | 116 | 1 | 0.07 | yes | no |
| 50 | `ddd-discover/render.mjs` | `hotspotLines` | 264 | 1 | 0.05 | no | no |
| 51 | `ddd-discover/render.mjs` | `groupBy` | 387 | 1 | 0.05 | no | no |
| 52 | `ddd-discover/glossary.mjs` | `splitlines` | 45 | 1 | 0.03 | yes | no |
| 53 | `ddd-discover/lint.mjs` | `<anonymous>` (body of `main`) | 326 | 1 | 0.03 | no | no |
| 54 | `ddd-understand/lint.mjs` | `splitlines` | 85 | 1 | 0.03 | yes | no |
| 55 | `ddd-discover/_args.mjs` | `listOr` | 136 | 1 | 0.00 | no | no |
| 56 | `ddd-discover/_args.mjs` | `byId` | 169 | 1 | 0.00 | no | no |
| 57 | `ddd-understand/lint.mjs` | `listOr` | 107 | 1 | 0.00 | yes | no |
| 58 | `ddd-understand/lint.mjs` | `isPlaceholder` | 518 | 1 | 0.00 | yes | no |
