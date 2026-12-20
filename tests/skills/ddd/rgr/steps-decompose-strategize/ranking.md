# Ranking of the area functions with findings

Source: `tests/skills/ddd/complexity-baseline.json`, 144 findings in the area, 29 functions. Order: more failing metrics first, then the larger sum of excess over the strict threshold (`(value - threshold) / threshold`). Lines are of the baseline (before the comment deletion). "covered" is the state before this ticket: no test loaded an area file.

The area has 29 functions with findings. 10 percent is 3, so the floor of 5 applies. The refactor takes ranks 1 to 5. They are also the critical ones.

| Rank | Function | File | Metrics | Excess | Critical | Covered |
|---|---|---|---|---|---|---|
| 1 | main | ddd-decompose/check.mjs | 13 | 156.65 | yes (U1 to U4) | no |
| 2 | main | ddd-decompose/worksheet.mjs | 12 | 82.02 | no (U6) | no |
| 3 | main | ddd-strategize/lint.mjs | 12 | 67.61 | yes (U7) | no |
| 4 | main | ddd-strategize/worksheet.mjs | 12 | 53.83 | no (U10) | no |
| 5 | render | ddd-strategize/render.mjs | 11 | 45.83 | yes (U8) | no |
| 6 | syncGlossary | ddd-decompose/check.mjs | 10 | 6.83 | yes (U4) | no |
| 7 | main | ddd-strategize/render.mjs | 10 | 5.43 | yes (U8, U9) | no |
| 8 | parseArgs | ddd-decompose/check.mjs | 8 | 3.52 | no (U5) | no |
| 9 | buildMermaid | ddd-strategize/render.mjs | 8 | 3.36 | yes (U8) | no |
| 10 | parseArgs | ddd-decompose/worksheet.mjs | 8 | 2.86 | no | no |
| 11 | parseArgs | ddd-strategize/worksheet.mjs | 8 | 2.86 | no | no |
| 12 | vendorOf | ddd-strategize/render.mjs | 4 | 1.16 | yes (U8) | no |
| 13 | renderMap | ddd-decompose/check.mjs | 4 | 0.81 | yes (U3) | no |
| 14 | writeBack | ddd-decompose/check.mjs | 4 | 0.75 | yes (U2) | no |
| 15 | contextProfiles | ddd-strategize/render.mjs | 3 | 0.68 | yes (U8) | no |
| 16 | existingHint | ddd-decompose/worksheet.mjs | 3 | 0.05 | no | no |
| 17 | plainWordsBlock | ddd-strategize/render.mjs | 2 | 0.07 | yes (U8) | no |
| 18 | ids | ddd-decompose/check.mjs | 1 | 0.33 | yes (U1) | no |
| 19 | termsNaming | ddd-decompose/worksheet.mjs | 1 | 0.33 | no | no |
| 20 | toks | ddd-strategize/worksheet.mjs | 1 | 0.22 | no | no |
| 21 | glossary filter callback | ddd-decompose/worksheet.mjs | 1 | 0.11 | no | no |
| 22 | tokens | ddd-strategize/render.mjs | 1 | 0.11 | yes (U8) | no |
| 23 | byId | ddd-decompose/worksheet.mjs | 1 | 0.08 | no | no |
| 24 | byId | ddd-strategize/worksheet.mjs | 1 | 0.08 | no | no |
| 25 | parseTs | ddd-decompose/check.mjs | 1 | 0.03 | yes (U1) | no |
| 26 | eventActor | ddd-decompose/worksheet.mjs | 1 | 0.03 | no | no |
| 27 | clamp | ddd-strategize/render.mjs | 1 | 0.03 | yes (U8) | no |
| 28 | load | ddd-strategize/lint.mjs | 1 | 0.00 | yes (U7) | no |
| 29 | load | ddd-strategize/render.mjs | 1 | 0.00 | yes (U8) | no |
