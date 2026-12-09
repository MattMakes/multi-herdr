# Ranking of the area functions with findings

Source: `tests/skills/ddd/complexity-baseline.json`, filtered to `lib/validate.mjs` and `lib/review.mjs`. The baseline line numbers are from the copy before the comment strip, so the "now" column gives the line in the current file.

Order: more failing metrics first, then the larger summed excess over the strict threshold (`(value - threshold) / threshold`, inverted for `maintainabilityIndex`).

"covered" comes from `coverage-before.txt`: `full` means no uncovered line, `part` means some lines are uncovered, `no` means the function never runs.

41 functions have findings. The worst 10 percent is 4.1, so the refactor takes 5 functions, critical first: ranks 1, 3, 4, 6 and 7. Rank 2 (`review.mjs main`) and rank 5 (`buildPage`) are not critical and stay for a later round.

| rank | file | function | now | metrics | excess | critical | covered | refactor |
|---|---|---|---|---|---|---|---|---|
| 1 | validate.mjs | validate | 522 | 12 | 54.73 | yes | part | yes |
| 2 | review.mjs | main | 359 | 11 | 16.47 | no | part | no |
| 3 | validate.mjs | checkContracts | 369 | 11 | 11.59 | yes | part | yes |
| 4 | validate.mjs | parseArgs | 756 | 11 | 9.02 | yes | part | yes |
| 5 | review.mjs | buildPage | 228 | 10 | 25.77 | no | part | no |
| 6 | validate.mjs | checkDecompose | 157 | 10 | 11.40 | yes | full | yes |
| 7 | validate.mjs | checkCode | 431 | 10 | 11.35 | yes | part | yes |
| 8 | validate.mjs | checkOrganise | 277 | 10 | 10.32 | yes | part | no |
| 9 | validate.mjs | checkConnect | 234 | 10 | 9.75 | yes | part | no |
| 10 | validate.mjs | checkDiscover | 117 | 10 | 7.92 | yes | part | no |
| 11 | review.mjs | renderDiagrams | 134 | 10 | 7.47 | no | part | no |
| 12 | validate.mjs | checkDefine | 319 | 10 | 7.05 | yes | part | no |
| 13 | review.mjs | inlineDiagrams | 94 | 9 | 6.74 | no | part | no |
| 14 | validate.mjs | renderText | 715 | 9 | 6.20 | no | part | no |
| 15 | validate.mjs | checkDecisions | 481 | 8 | 2.55 | yes | full | no |
| 16 | review.mjs | runContractsGate | 61 | 8 | 2.35 | yes | part | no |
| 17 | validate.mjs | parseTs | 68 | 7 | 4.25 | yes | full | no |
| 18 | validate.mjs | main | 795 | 6 | 1.23 | yes | part | no |
| 19 | validate.mjs | checkStrategize | 202 | 5 | 1.12 | yes | part | no |
| 20 | validate.mjs | parties | 222 | 5 | 1.01 | yes | full | no |
| 21 | validate.mjs | checkUnderstand | 101 | 4 | 0.39 | yes | full | no |
| 22 | review.mjs | stripHtml | 191 | 3 | 1.16 | no | full | no |
| 23 | review.mjs | stepStatus | 179 | 3 | 0.62 | no | full | no |
| 24 | validate.mjs | supersedesResolves | 506 | 3 | 0.14 | yes | no | no |
| 25 | validate.mjs | pyIn | 30 | 2 | 0.33 | yes | part | no |
| 26 | validate.mjs | checkRefs | 86 | 2 | 0.20 | yes | full | no |
| 27 | validate.mjs | checkDupes | 94 | 2 | 0.00 | yes | full | no |
| 28 | review.mjs | tabsHtml | 204 | 1 | 0.33 | no | full | no |
| 29 | validate.mjs | ids | 63 | 1 | 0.33 | yes | full | no |
| 30 | validate.mjs | inOneDeployable | 406 | 1 | 0.20 | yes | part | no |
| 31 | review.mjs | guard | 282 | 1 | 0.17 | no | part | no |
| 32 | review.mjs | files | 246 | 1 | 0.08 | no | full | no |
| 33 | review.mjs | onDisk | 268 | 1 | 0.07 | no | full | no |
| 34 | review.mjs | runGates | 39 | 1 | 0.06 | yes | part | no |
| 35 | review.mjs | qualifyDecisionSvg | 128 | 1 | 0.03 | no | full | no |
| 36 | review.mjs | readLayout | 89 | 1 | 0.00 | no | full | no |
| 37 | review.mjs | decisionFileName | 124 | 1 | 0.00 | no | full | no |
| 38 | review.mjs | anonymous (tab link) | 207 | 1 | 0.00 | no | full | no |
| 39 | validate.mjs | anonymous (sort compare) | 26 | 1 | 0.00 | yes | part | no |
| 40 | validate.mjs | setdefault | 46 | 1 | 0.00 | yes | full | no |
| 41 | validate.mjs | pushTo | 51 | 1 | 0.00 | yes | full | no |
