# Ranking of the area functions with findings

Source: `tests/skills/ddd/complexity-baseline.json`, the findings of `skills/ddd-orchestrate/scripts/steps/ddd-code/` (195 findings in 48 functions).
Order: more failing metrics first, then the larger sum of the relative excess over the strict threshold (`(value - threshold) / threshold`, inverted for `maintainabilityIndex`).
"covered" is the in-process coverage of `coverage-before.txt`: no area file is covered in-process. "golden" names the upstream golden variants that run the function in a child process.

The refactor set is the worst 10 percent of 48 functions, at least 5: ranks 1 to 5. Each of them is critical.

| rank | file | function | findings | excess | critical | covered |
|---|---|---|---|---|---|---|
| 1 | check.mjs | main | 13 | 160.73 | yes | no (golden: the OK path only) |
| 2 | prefill.mjs | buildBriefs | 13 | 101.82 | yes | no (golden: mealkit only) |
| 3 | _py.mjs | parseArgs | 12 | 11.97 | yes | no (golden: valid flags only) |
| 4 | prefill.mjs | buildSkeleton | 11 | 128.66 | yes | no (golden: none) |
| 5 | prefill.mjs | main | 11 | 8.47 | yes | no (golden: 6 variants) |
| 6 | prefill.mjs | detectRepo | 10 | 16.02 | no | no |
| 7 | prefill.mjs | renderIndex | 10 | 7.71 | yes | no |
| 8 | _py.mjs | fill | 10 | 5.19 | no | no |
| 9 | check.mjs | checkGlossary | 10 | 4.74 | yes | no |
| 10 | prefill.mjs | loadWorkspace | 10 | 4.36 | yes | no |
| 11 | prefill.mjs | renderBriefAt | 9 | 24.04 | yes | no |
| 12 | prefill.mjs | hintStack | 9 | 3.92 | no | no |
| 13 | prefill.mjs | suggestModulePath | 8 | 2.06 | yes | no |
| 14 | prefill.mjs | resolveVia | 7 | 2.18 | yes | no |
| 15 | prefill.mjs | systemFacts | 4 | 1.02 | no | no |
| 16 | _py.mjs | pyFixed | 4 | 0.37 | no | no |
| 17 | check.mjs | checkMd | 4 | 0.36 | yes | no |
| 18 | prefill.mjs | groupEdges | 3 | 0.66 | yes | no |
| 19 | prefill.mjs | writeBriefs | 3 | 0.24 | yes | no |
| 20 | prefill.mjs | cell | 2 | 0.46 | no | no |
| 21 | prefill.mjs | visit | 2 | 0.28 | no | no |
| 22 | _py.mjs | helpText | 2 | 0.27 | no | no |
| 23 | prefill.mjs | sharedPackagePath | 2 | 0.25 | yes | no |
| 24 | _py.mjs | truthy | 2 | 0.17 | yes | no |
| 25 | check.mjs | ids | 1 | 0.33 | yes | no |
| 26 | check.mjs | isDirectory | 1 | 0.33 | yes | no |
| 27 | prefill.mjs | pascal | 1 | 0.33 | no | no |
| 28 | prefill.mjs | isFile | 1 | 0.33 | no | no |
| 29 | prefill.mjs | isDir | 1 | 0.33 | no | no |
| 30 | prefill.mjs | text | 1 | 0.33 | no | no |
| 31 | prefill.mjs | edge | 1 | 0.30 | yes | no |
| 32 | prefill.mjs | maxBy | 1 | 0.13 | yes | no |
| 33 | prefill.mjs | uniq | 1 | 0.11 | no | no |
| 34 | _py.mjs | loadJson | 1 | 0.08 | yes | no |
| 35 | _py.mjs | readText | 1 | 0.08 | yes | no |
| 36 | check.mjs | placeholderIn | 1 | 0.08 | yes | no |
| 37 | prefill.mjs | byId | 1 | 0.08 | no | no |
| 38 | prefill.mjs | pick | 1 | 0.07 | no | no |
| 39 | prefill.mjs | tbl | 1 | 0.07 | no | no |
| 40 | _py.mjs | splitlines | 1 | 0.03 | no | no |
| 41 | check.mjs | headings | 1 | 0.03 | yes | no |
| 42 | prefill.mjs | assume | 1 | 0.03 | yes | no |
| 43 | _py.mjs | get | 1 | 0.00 | yes | no |
| 44 | prefill.mjs | intersects | 1 | 0.00 | no | no |
| 45 | prefill.mjs | capped | 1 | 0.00 | no | no |
| 46 | prefill.mjs | renderBrief | 1 | 0.00 | yes | no |
| 47 | prefill.mjs | edgesText | 1 | 0.00 | no | no |
| 48 | prefill.mjs | ask | 1 | 0.00 | yes | no |
