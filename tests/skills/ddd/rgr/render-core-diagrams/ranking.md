# Diagram renderer complexity ranking

Source lines come from `tests/skills/ddd/complexity-baseline.json`. Rows sort by the number of failing metrics, then by the largest absolute excess over a strict threshold. Coverage describes the current checkout at the start of this task. Node reports uncovered line ranges and branch totals by file. An entry reached in a partially covered file does not establish full coverage of the function.

The 12 selected functions are `diagrams/_compose.mjs:272:composeBody`, `core/grid.mjs:132:autoGrid`, `core/layout.mjs:490:layoutIncremental`, `core/route.mjs:367:connectionPath`, `diagrams/event-storm.mjs:76:spec`, `diagrams/event-storm.mjs:98:pushSlot`, `diagrams/decision.mjs:320:main`, `core/layout.mjs:558:layout`, `core/layout.mjs:263:snapAll`, `diagrams/event-storm.mjs:247:routes`, `diagrams/event-storm.mjs:192:place`, `core/layout.mjs:456:placeNew`.

| Rank | Baseline location | Function | Failing metrics | Largest excess | Critical | Covered |
| ---: | --- | --- | ---: | ---: | --- | --- |
| 1 | `diagrams/_compose.mjs:272` | `composeBody` | 12 | 190580.18 | yes | entry reached, branches partial in file |
| 2 | `core/grid.mjs:132` | `autoGrid` | 12 | 181338.97 | yes | entry reached, branches partial in file |
| 3 | `core/layout.mjs:490` | `layoutIncremental` | 12 | 111664.85 | yes | entry reached, branches partial in file |
| 4 | `core/route.mjs:367` | `connectionPath` | 11 | 171993.18 | yes | entry reached, branches partial in file |
| 5 | `diagrams/event-storm.mjs:76` | `spec` | 11 | 117590.48 | yes | entry reached, branches partial in file |
| 6 | `diagrams/event-storm.mjs:98` | `pushSlot` | 11 | 56622.74 | yes | entry reached, branches partial in file |
| 7 | `diagrams/decision.mjs:320` | `main` | 11 | 46262.56 | yes | entry reached, branches partial in file |
| 8 | `core/layout.mjs:558` | `layout` | 11 | 28114.37 | yes | entry reached, branches partial in file |
| 9 | `core/layout.mjs:263` | `snapAll` | 10 | 191492.85 | yes | entry reached, branches partial in file |
| 10 | `diagrams/event-storm.mjs:247` | `routes` | 10 | 142024.98 | yes | entry reached, branches partial in file |
| 11 | `diagrams/event-storm.mjs:192` | `place` | 10 | 105685.30 | yes | entry reached, branches partial in file |
| 12 | `core/layout.mjs:456` | `placeNew` | 10 | 98582.97 | yes | entry reached, branches partial in file |
| 13 | `core/scene.mjs:40` | `renderScene` | 10 | 82389.76 | no | unverified |
| 14 | `diagrams/c4-context.mjs:38` | `spec` | 10 | 64406.33 | no | entry reached, branches partial in file |
| 15 | `core/route.mjs:117` | `spreadPorts` | 10 | 43417.98 | no | entry reached, branches partial in file |
| 16 | `diagrams/teams-deployables.mjs:40` | `spec` | 10 | 43057.33 | no | entry reached, branches partial in file |
| 17 | `core/chrome.mjs:192` | `svgToPng` | 10 | 23877.11 | no | entry reached, branches partial in file |
| 18 | `diagrams/teams-deployables.mjs:141` | `build` | 10 | 23080.20 | no | entry reached, branches partial in file |
| 19 | `core/chrome.mjs:44` | `findChrome` | 10 | 11438.14 | no | entry reached, branches partial in file |
| 20 | `diagrams/aggregates.mjs:36` | `spec` | 9 | 75286.17 | no | entry reached, branches partial in file |
| 21 | `diagrams/decision.mjs:225` | `decisionSvg` | 9 | 68466.54 | no | entry reached, branches partial in file |
| 22 | `core/svg.mjs:156` | `boxed` | 9 | 50957.94 | no | entry reached, branches partial in file |
| 23 | `diagrams/aggregates.mjs:111` | `build` | 9 | 38098.68 | no | entry reached, branches partial in file |
| 24 | `diagrams/flows.mjs:160` | `build` | 9 | 33231.77 | no | entry reached, branches partial in file |
| 25 | `diagrams/_compose.mjs:176` | `placeEdgeLabels` | 9 | 32114.66 | no | entry reached, branches partial in file |
| 26 | `diagrams/context-map.mjs:80` | `spec` | 9 | 25081.16 | no | entry reached, branches partial in file |
| 27 | `diagrams/index.mjs:88` | `renderAll` | 9 | 22571.36 | no | entry reached, branches partial in file |
| 28 | `diagrams/flows.mjs:54` | `spec` | 9 | 6567.49 | no | entry reached, branches partial in file |
| 29 | `diagrams/core-domain-chart.mjs:36` | `spec` | 9 | 3089.10 | no | entry reached, branches partial in file |
| 30 | `diagrams/core-domain-chart.mjs:114` | `build` | 8 | 101230.34 | no | entry reached, branches partial in file |
| 31 | `diagrams/flows.mjs:98` | `place` | 8 | 38598.38 | no | entry reached, branches partial in file |
| 32 | `core/layout.mjs:382` | `layoutWithGrid` | 8 | 34561.89 | no | entry reached, branches partial in file |
| 33 | `diagrams/core-domain-chart.mjs:81` | `place` | 8 | 33961.67 | no | entry reached, branches partial in file |
| 34 | `diagrams/event-storm.mjs:281` | `build` | 8 | 21752.70 | yes | entry reached, branches partial in file |
| 35 | `diagrams/decision.mjs:199` | `optionCard` | 8 | 15394.85 | no | entry reached, branches partial in file |
| 36 | `core/svg.mjs:206` | `boundary` | 8 | 6330.39 | no | entry reached, branches partial in file |
| 37 | `core/route.mjs:172` | `roundedPath` | 7 | 38633.23 | no | entry reached, branches partial in file |
| 38 | `diagrams/flows.mjs:133` | `routes` | 7 | 24491.34 | no | entry reached, branches partial in file |
| 39 | `core/layout.mjs:129` | `normalise` | 7 | 8712.14 | no | entry reached, branches partial in file |
| 40 | `diagrams/decision.mjs:292` | `renderDecision` | 7 | 5864.21 | no | entry reached, branches partial in file |
| 41 | `core/palette.mjs:140` | `paletteCss` | 7 | 4865.75 | no | unverified |
| 42 | `core/route.mjs:51` | `segmentsIntersect` | 7 | 2422.19 | no | entry reached, branches partial in file |
| 43 | `core/layout.mjs:188` | `elkGraph` | 6 | 3244.79 | no | entry reached, branches partial in file |
| 44 | `core/route.mjs:195` | `normalizePoints` | 5 | 14300.00 | no | entry reached, branches partial in file |
| 45 | `core/route.mjs:214` | `labelCandidates` | 5 | 13016.86 | no | entry reached, branches partial in file |
| 46 | `core/layout.mjs:239` | `walk` | 5 | 8413.43 | no | entry reached, branches partial in file |
| 47 | `core/grid.mjs:84` | `boundaryBox` | 5 | 6350.04 | no | entry reached, branches partial in file |
| 48 | `diagrams/decision.mjs:126` | `toSpec` | 5 | 5478.99 | no | entry reached, branches partial in file |
| 49 | `diagrams/c4-context.mjs:27` | `classify` | 5 | 4340.58 | no | entry reached, branches partial in file |
| 50 | `core/legend.mjs:59` | `entries` | 5 | 3721.43 | no | entry reached, branches partial in file |
| 51 | `core/route.mjs:246` | `<anonymous>` | 5 | 2680.40 | no | entry reached, branches partial in file |
| 52 | `core/route.mjs:316` | `corridors` | 4 | 18128.29 | no | entry reached, branches partial in file |
| 53 | `diagrams/_compose.mjs:203` | `<anonymous>` | 4 | 13477.67 | no | entry reached, branches partial in file |
| 54 | `core/layout.mjs:325` | `midpoint` | 4 | 11429.50 | no | entry reached, branches partial in file |
| 55 | `core/legend.mjs:103` | `<anonymous>` | 4 | 7226.52 | no | entry reached, branches partial in file |
| 56 | `core/layout.mjs:339` | `extent` | 4 | 7225.23 | no | entry reached, branches partial in file |
| 57 | `diagrams/teams-deployables.mjs:110` | `glyph` | 4 | 6536.86 | no | entry reached, branches partial in file |
| 58 | `diagrams/context-map.mjs:66` | `strategicType` | 4 | 4948.42 | no | entry reached, branches partial in file |
| 59 | `diagrams/decision.mjs:44` | `findDecision` | 4 | 3739.73 | no | entry reached, branches partial in file |
| 60 | `diagrams/core-domain-chart.mjs:45` | `<anonymous>` | 4 | 3723.88 | no | entry reached, branches partial in file |
| 61 | `diagrams/_compose.mjs:127` | `layoutGraph` | 4 | 3517.88 | no | entry reached, branches partial in file |
| 62 | `diagrams/_compose.mjs:251` | `contextFor` | 4 | 3116.97 | no | entry reached, branches partial in file |
| 63 | `diagrams/_compose.mjs:371` | `composeParts` | 4 | 2660.85 | no | entry reached, branches partial in file |
| 64 | `core/svg.mjs:124` | `edge` | 4 | 2350.51 | no | entry reached, branches partial in file |
| 65 | `core/scene.mjs:21` | `contextFor` | 4 | 2053.36 | no | unverified |
| 66 | `diagrams/c4-context.mjs:112` | `build` | 4 | 1476.38 | no | entry reached, branches partial in file |
| 67 | `diagrams/flows.mjs:43` | `classify` | 4 | 1218.97 | no | entry reached, branches partial in file |
| 68 | `diagrams/decision.mjs:150` | `loadOptionSpec` | 4 | 956.56 | no | entry reached, branches partial in file |
| 69 | `core/runtime.js:265` | `onClick` | 4 | 722.73 | no | unverified |
| 70 | `core/route.mjs:237` | `placeLabels` | 4 | 19.00 | no | entry reached, branches partial in file |
| 71 | `diagrams/decision.mjs:169` | `builderFor` | 4 | 5.00 | no | entry reached, branches partial in file |
| 72 | `core/route.mjs:447` | `routeEdges` | 4 | 4.00 | no | entry reached, branches partial in file |
| 73 | `diagrams/index.mjs:49` | `available` | 3 | 4603.15 | no | entry reached, branches partial in file |
| 74 | `core/runtime.js:59` | `zoom` | 3 | 4488.05 | no | unverified |
| 75 | `core/route.mjs:337` | `segmentsOverlap` | 3 | 4253.19 | no | entry reached, branches partial in file |
| 76 | `diagrams/event-storm.mjs:42` | `stickyText` | 3 | 4111.68 | no | entry reached, branches partial in file |
| 77 | `core/route.mjs:276` | `crossesUnrelatedNode` | 3 | 3705.62 | no | entry reached, branches partial in file |
| 78 | `core/legend.mjs:74` | `rows` | 3 | 3423.74 | no | entry reached, branches partial in file |
| 79 | `core/textfit.mjs:32` | `textUnits` | 3 | 3266.32 | no | unverified |
| 80 | `core/svg.mjs:66` | `text` | 3 | 3251.83 | no | entry reached, branches partial in file |
| 81 | `core/route.mjs:300` | `honoursSide` | 3 | 2975.40 | no | entry reached, branches partial in file |
| 82 | `core/layout.mjs:354` | `crossingWarnings` | 3 | 2626.69 | no | entry reached, branches partial in file |
| 83 | `core/layout.mjs:97` | `loadElk` | 3 | 1422.25 | no | entry reached, branches partial in file |
| 84 | `core/chrome.mjs:140` | `run` | 3 | 39.00 | no | entry uncovered |
| 85 | `core/chrome.mjs:141` | `<anonymous>` | 3 | 9.00 | no | entry uncovered |
| 86 | `core/legend.mjs:99` | `legend` | 3 | 6.00 | no | entry reached, branches partial in file |
| 87 | `diagrams/decision.mjs:65` | `blueprintEdgeKind` | 3 | 1.00 | no | entry reached, branches partial in file |
| 88 | `core/scene.mjs:65` | `<anonymous>` | 2 | 4291.30 | no | unverified |
| 89 | `core/layout.mjs:440` | `groupFrames` | 2 | 3583.49 | no | entry reached, branches partial in file |
| 90 | `core/route.mjs:450` | `<anonymous>` | 2 | 3490.74 | no | entry reached, branches partial in file |
| 91 | `diagrams/aggregates.mjs:100` | `portTab` | 2 | 3447.52 | no | entry reached, branches partial in file |
| 92 | `diagrams/_compose.mjs:232` | `<anonymous>` | 2 | 2650.58 | no | entry reached, branches partial in file |
| 93 | `diagrams/teams-deployables.mjs:47` | `<anonymous>` | 2 | 2545.43 | no | entry reached, branches partial in file |
| 94 | `diagrams/flows.mjs:67` | `<anonymous>` | 2 | 2451.24 | no | entry reached, branches partial in file |
| 95 | `core/runtime.js:205` | `trace` | 2 | 1937.95 | no | unverified |
| 96 | `core/route.mjs:30` | `segmentIntersectsRect` | 2 | 1562.24 | no | entry reached, branches partial in file |
| 97 | `diagrams/c4-context.mjs:47` | `add` | 2 | 660.96 | no | entry reached, branches partial in file |
| 98 | `diagrams/_compose.mjs:77` | `wrapText` | 2 | 486.18 | no | entry reached, branches partial in file |
| 99 | `diagrams/c4-context.mjs:92` | `<anonymous>` | 2 | 304.76 | no | entry reached, branches partial in file |
| 100 | `core/grid.mjs:71` | `placeNodes` | 2 | 297.44 | no | entry reached, branches partial in file |
| 101 | `core/runtime.js:15` | `<anonymous>` | 2 | 226.00 | no | unverified |
| 102 | `core/grid.mjs:50` | `componentBox` | 2 | 109.15 | no | entry reached, branches partial in file |
| 103 | `core/layout.mjs:159` | `elkOptions` | 2 | 10.18 | no | entry reached, branches partial in file |
| 104 | `core/svg.mjs:244` | `themeCss` | 2 | 9.60 | no | entry reached, branches partial in file |
| 105 | `core/runtime.js:72` | `bindPanZoom` | 2 | 4.00 | no | unverified |
| 106 | `diagrams/_compose.mjs:48` | `makeSpec` | 2 | 3.07 | no | entry reached, branches partial in file |
| 107 | `diagrams/decision.mjs:75` | `fromBlueprintArchitecture` | 2 | 2.00 | no | entry uncovered |
| 108 | `core/layout.mjs:237` | `collectEdges` | 2 | 1.06 | no | entry reached, branches partial in file |
| 109 | `core/route.mjs:80` | `anchor` | 2 | 1.00 | no | entry reached, branches partial in file |
| 110 | `diagrams/decision.mjs:101` | `fromBlueprintSequence` | 2 | 1.00 | no | entry reached, branches partial in file |
| 111 | `core/route.mjs:93` | `defaultFromSide` | 2 | 0.25 | no | entry reached, branches partial in file |
| 112 | `core/route.mjs:100` | `defaultToSide` | 2 | 0.25 | no | entry reached, branches partial in file |
| 113 | `diagrams/_compose.mjs:105` | `parsePrevious` | 2 | 0.25 | no | entry reached, branches partial in file |
| 114 | `core/chrome.mjs:25` | `findOnPath` | 2 | 0.14 | no | entry reached, branches partial in file |
| 115 | `core/grid.mjs:113` | `canvasSize` | 2 | 0.10 | no | entry reached, branches partial in file |
| 116 | `core/runtime.js:120` | `focus` | 2 | 0.07 | no | unverified |
| 117 | `diagrams/teams-deployables.mjs:134` | `frameRoute` | 1 | 4798.87 | no | entry uncovered |
| 118 | `core/route.mjs:15` | `rectsOverlap` | 1 | 2589.26 | no | entry reached, branches partial in file |
| 119 | `core/chrome.mjs:91` | `headlessArgs` | 1 | 7.94 | no | entry reached, branches partial in file |
| 120 | `core/svg.mjs:303` | `svgDocument` | 1 | 2.00 | no | entry reached, branches partial in file |
| 121 | `core/route.mjs:11` | `isFinitePoint` | 1 | 0.50 | no | entry reached, branches partial in file |
| 122 | `core/route.mjs:168` | `polylinePath` | 1 | 0.50 | no | entry reached, branches partial in file |
| 123 | `core/runtime.js:223` | `<anonymous>` | 1 | 0.50 | no | unverified |
| 124 | `core/runtime.js:226` | `<anonymous>` | 1 | 0.50 | no | unverified |
| 125 | `core/svg.mjs:30` | `esc` | 1 | 0.50 | no | entry reached, branches partial in file |
| 126 | `diagrams/_compose.mjs:71` | `titleCase` | 1 | 0.50 | no | entry reached, branches partial in file |
| 127 | `diagrams/aggregates.mjs:24` | `withAggregates` | 1 | 0.50 | no | entry reached, branches partial in file |
| 128 | `diagrams/flows.mjs:116` | `<anonymous>` | 1 | 0.50 | no | entry reached, branches partial in file |
| 129 | `diagrams/index.mjs:74` | `generatorFor` | 1 | 0.50 | no | entry reached, branches partial in file |
| 130 | `core/layout.mjs:223` | `absolutePositions` | 1 | 0.41 | no | entry reached, branches partial in file |
| 131 | `core/runtime.js:174` | `<anonymous>` | 1 | 0.30 | no | unverified |
| 132 | `diagrams/flows.mjs:32` | `available` | 1 | 0.30 | no | entry reached, branches partial in file |
| 133 | `core/route.mjs:288` | `crossingCount` | 1 | 0.21 | no | entry reached, branches partial in file |
| 134 | `core/chrome.mjs:124` | `isPng` | 1 | 0.17 | no | entry uncovered |
| 135 | `core/chrome.mjs:163` | `<anonymous>` | 1 | 0.17 | no | entry uncovered |
| 136 | `core/layout.mjs:225` | `walk` | 1 | 0.17 | no | entry reached, branches partial in file |
| 137 | `core/runtime.js:28` | `resolve` | 1 | 0.17 | no | unverified |
| 138 | `core/runtime.js:250` | `reveal` | 1 | 0.17 | no | unverified |
| 139 | `core/runtime.js:255` | `permalink` | 1 | 0.17 | no | unverified |
| 140 | `core/scene.mjs:34` | `legendCatalog` | 1 | 0.17 | no | unverified |
| 141 | `diagrams/_compose.mjs:262` | `stickyCatalog` | 1 | 0.17 | no | entry reached, branches partial in file |
| 142 | `diagrams/decision.mjs:264` | `<anonymous>` | 1 | 0.13 | no | entry reached, branches partial in file |
| 143 | `diagrams/index.mjs:78` | `readPrevious` | 1 | 0.13 | no | entry reached, branches partial in file |
| 144 | `core/legend.mjs:51` | `usedKinds` | 1 | 0.10 | no | entry reached, branches partial in file |
| 145 | `core/route.mjs:351` | `overlapCount` | 1 | 0.10 | no | entry reached, branches partial in file |
| 146 | `core/runtime.js:279` | `onKey` | 1 | 0.10 | no | unverified |
| 147 | `diagrams/aggregates.mjs:28` | `available` | 1 | 0.10 | no | entry reached, branches partial in file |
| 148 | `core/chrome.mjs:180` | `fileSize` | 1 | 0.10 | no | entry uncovered |
| 149 | `core/layout.mjs:412` | `<anonymous>` | 1 | 0.10 | no | entry reached, branches partial in file |
| 150 | `core/palette.mjs:120` | `vars` | 1 | 0.10 | no | unverified |
| 151 | `core/chrome.mjs:15` | `executable` | 1 | 0.07 | no | entry reached, branches partial in file |
| 152 | `core/layout.mjs:313` | `dedupe` | 1 | 0.07 | no | entry reached, branches partial in file |
| 153 | `core/svg.mjs:38` | `attrs` | 1 | 0.07 | no | entry reached, branches partial in file |
| 154 | `diagrams/event-storm.mjs:64` | `policyText` | 1 | 0.07 | no | entry reached, branches partial in file |
| 155 | `core/layout.mjs:534` | `<anonymous>` | 1 | 0.03 | no | entry reached, branches partial in file |
| 156 | `core/legend.mjs:92` | `legendHeight` | 1 | 0.03 | no | entry reached, branches partial in file |
| 157 | `core/route.mjs:63` | `orientation` | 1 | 0.03 | no | entry reached, branches partial in file |
| 158 | `core/route.mjs:120` | `add` | 1 | 0.03 | no | entry reached, branches partial in file |
| 159 | `core/runtime.js:80` | `<anonymous>` | 1 | 0.03 | no | unverified |
| 160 | `core/runtime.js:85` | `<anonymous>` | 1 | 0.03 | no | unverified |
| 161 | `core/runtime.js:91` | `<anonymous>` | 1 | 0.03 | no | unverified |
| 162 | `core/runtime.js:148` | `<anonymous>` | 1 | 0.03 | no | unverified |
| 163 | `core/svg.mjs:79` | `truncate` | 1 | 0.03 | no | entry reached, branches partial in file |
| 164 | `diagrams/_compose.mjs:178` | `<anonymous>` | 1 | 0.03 | no | entry reached, branches partial in file |
| 165 | `diagrams/_compose.mjs:185` | `segmentsOf` | 1 | 0.03 | no | entry reached, branches partial in file |
| 166 | `core/chrome.mjs:145` | `finish` | 1 | 0.00 | no | entry uncovered |
| 167 | `core/layout.mjs:112` | `elkAvailable` | 1 | 0.00 | no | entry reached, branches partial in file |
| 168 | `core/layout.mjs:277` | `moveEnd` | 1 | 0.00 | no | entry reached, branches partial in file |
| 169 | `core/layout.mjs:367` | `layoutWithElk` | 1 | 0.00 | no | entry reached, branches partial in file |
| 170 | `core/layout.mjs:427` | `readPrevious` | 1 | 0.00 | no | entry reached, branches partial in file |
| 171 | `core/layout.mjs:596` | `serializeLayout` | 1 | 0.00 | no | entry reached, branches partial in file |
| 172 | `core/runtime.js:42` | `home` | 1 | 0.00 | no | unverified |
| 173 | `core/runtime.js:99` | `<anonymous>` | 1 | 0.00 | no | unverified |
| 174 | `core/runtime.js:128` | `<anonymous>` | 1 | 0.00 | no | unverified |
| 175 | `core/runtime.js:153` | `<anonymous>` | 1 | 0.00 | no | unverified |
| 176 | `core/runtime.js:166` | `bindSearch` | 1 | 0.00 | no | unverified |
| 177 | `core/runtime.js:219` | `<anonymous>` | 1 | 0.00 | no | unverified |
| 178 | `core/svg.mjs:50` | `domId` | 1 | 0.00 | no | entry reached, branches partial in file |
| 179 | `core/svg.mjs:59` | `rect` | 1 | 0.00 | no | entry reached, branches partial in file |
| 180 | `diagrams/_compose.mjs:96` | `fingerprint` | 1 | 0.00 | no | entry reached, branches partial in file |
| 181 | `diagrams/_compose.mjs:400` | `chip` | 1 | 0.00 | no | entry reached, branches partial in file |
| 182 | `diagrams/c4-context.mjs:18` | `available` | 1 | 0.00 | no | entry reached, branches partial in file |
| 183 | `diagrams/context-map.mjs:57` | `available` | 1 | 0.00 | no | entry reached, branches partial in file |
| 184 | `diagrams/core-domain-chart.mjs:27` | `available` | 1 | 0.00 | no | entry reached, branches partial in file |
| 185 | `diagrams/decision.mjs:141` | `stepOf` | 1 | 0.00 | no | entry reached, branches partial in file |
| 186 | `diagrams/event-storm.mjs:32` | `available` | 1 | 0.00 | no | entry reached, branches partial in file |
| 187 | `diagrams/index.mjs:65` | `specs` | 1 | 0.00 | no | entry reached, branches partial in file |
| 188 | `diagrams/teams-deployables.mjs:33` | `available` | 1 | 0.00 | no | entry reached, branches partial in file |
