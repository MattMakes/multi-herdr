# Diagram renderer use cases

Paths are relative to `skills/ddd-orchestrate/scripts/lib/render/`. Source line numbers refer to the pre-refactor checkout. A dash in Exit means the function returns a value or raises an exception to its caller.

| Export | Caller | Inputs | Output | Exit | Definition | Critical |
| --- | --- | --- | --- | --- | --- | --- |
| `_compose.boundary` | renderer imports | same arguments as the defining export | same result as the defining export | — | `diagrams/_compose.mjs:338` | no |
| `_compose.boxed` | renderer imports | same arguments as the defining export | same result as the defining export | — | `diagrams/_compose.mjs:338` | no |
| `_compose.captionBand` | composeParts | spec and size settings | SVG caption | — | `diagrams/_compose.mjs:287` | no |
| `_compose.captionLine` | makeSpec | diagram id and source step | caption text | — | `diagrams/_compose.mjs:37` | no |
| `_compose.chip` | teams-deployables.build | position, label and style | chip SVG | — | `diagrams/_compose.mjs:320` | no |
| `_compose.chipWidth` | teams-deployables.spec | label, font size and minimum width | chip width | — | `diagrams/_compose.mjs:330` | no |
| `_compose.compose` | event-storm.svg | spec, layout and options | SVG document | — | `diagrams/_compose.mjs:315` | no |
| `_compose.composeBody` | composeParts | spec, layout and decoration settings | ordered SVG body and dimensions | — | `diagrams/_compose.mjs:207` | yes |
| `_compose.composeParts` | decision.optionSvg | spec, layout and options | SVG parts and dimensions | — | `diagrams/_compose.mjs:295` | no |
| `_compose.contextSlot` | own module API | context id | context colour slot | — | `diagrams/_compose.mjs:334` | no |
| `_compose.domId` | renderer imports | same arguments as the defining export | same result as the defining export | — | `diagrams/_compose.mjs:338` | no |
| `_compose.edge` | renderer imports | same arguments as the defining export | same result as the defining export | — | `diagrams/_compose.mjs:338` | no |
| `_compose.esc` | renderer imports | same arguments as the defining export | same result as the defining export | — | `diagrams/_compose.mjs:338` | no |
| `_compose.fingerprint` | layoutGraph | spec | layout fingerprint | — | `diagrams/_compose.mjs:57` | no |
| `_compose.fixedLayout` | event-storm.build | geometry and dimensions | fixed layout | — | `diagrams/_compose.mjs:110` | no |
| `_compose.GRID_UNIT` | renderer imports | same arguments as the defining export | same result as the defining export | — | `diagrams/_compose.mjs:338` | no |
| `_compose.group` | renderer imports | same arguments as the defining export | same result as the defining export | — | `diagrams/_compose.mjs:338` | no |
| `_compose.labelRect` | own module API | label and location | label obstacle | — | `diagrams/_compose.mjs:114` | no |
| `_compose.layoutGraph` | context-map.build | spec and previous layout | new or cached layout | — | `diagrams/_compose.mjs:85` | no |
| `_compose.layoutJson` | index.renderAll | layout | persisted JSON | — | `diagrams/_compose.mjs:103` | no |
| `_compose.makeSpec` | each diagram generator spec | graph and diagram metadata | versioned spec | — | `diagrams/_compose.mjs:20` | no |
| `_compose.markerDefs` | renderer imports | same arguments as the defining export | same result as the defining export | — | `diagrams/_compose.mjs:338` | no |
| `_compose.placeEdgeLabels` | context-map.build | graph, layout and obstacles | layout with label anchors | — | `diagrams/_compose.mjs:119` | no |
| `_compose.rect` | renderer imports | same arguments as the defining export | same result as the defining export | — | `diagrams/_compose.mjs:338` | no |
| `_compose.rectsOverlap` | renderer imports | same arguments as the defining export | same result as the defining export | — | `diagrams/_compose.mjs:338` | no |
| `_compose.roundedPath` | renderer imports | same arguments as the defining export | same result as the defining export | — | `diagrams/_compose.mjs:338` | no |
| `_compose.svgDocument` | renderer imports | same arguments as the defining export | same result as the defining export | — | `diagrams/_compose.mjs:338` | no |
| `_compose.text` | renderer imports | same arguments as the defining export | same result as the defining export | — | `diagrams/_compose.mjs:338` | no |
| `_compose.textWidth` | renderer imports | same arguments as the defining export | same result as the defining export | — | `diagrams/_compose.mjs:338` | no |
| `_compose.titleCase` | decision.toSpec | identifier | display title | — | `diagrams/_compose.mjs:41` | no |
| `_compose.wrapText` | decision.decisionSvg | text, width and font size | word-wrapped lines | — | `diagrams/_compose.mjs:45` | no |
| `aggregates.available` | index.available | workspace | availability, ids and missing code reason | — | `diagrams/aggregates.mjs:19` | no |
| `aggregates.build` | aggregates.svg | diagram spec and applicable previous layout | geometry, SVG decorations and warnings | — | `diagrams/aggregates.mjs:100` | no |
| `aggregates.contextId` | aggregates.spec | diagram id | bare context id | — | `diagrams/aggregates.mjs:11` | no |
| `aggregates.parts` | module API | diagram spec and applicable options | SVG parts and layout | — | `diagrams/aggregates.mjs:129` | no |
| `aggregates.spec` | index.specs | workspace code data and diagram id | diagram spec | — | `diagrams/aggregates.mjs:27` | no |
| `aggregates.svg` | index.renderAll | diagram spec and SVG options | SVG document, layout and warnings | — | `diagrams/aggregates.mjs:134` | no |
| `c4-context.available` | index.available | workspace | availability, ids and missing define reason | — | `diagrams/c4-context.mjs:10` | no |
| `c4-context.build` | c4-context.svg | diagram spec and applicable previous layout | geometry, SVG decorations and warnings | — | `diagrams/c4-context.mjs:101` | no |
| `c4-context.parts` | module API | diagram spec and applicable options | SVG parts and layout | — | `diagrams/c4-context.mjs:118` | no |
| `c4-context.spec` | index.specs | workspace define data and diagram id | diagram spec | — | `diagrams/c4-context.mjs:28` | no |
| `c4-context.svg` | index.renderAll | diagram spec and SVG options | SVG document, layout and warnings | — | `diagrams/c4-context.mjs:123` | no |
| `chrome.findChrome` | decision.renderDecision | environment and platform | browser path or null | — | `core/chrome.mjs:35` | no |
| `chrome.headlessArgs` | svgToPng | profile directory and screenshot settings | browser arguments | — | `core/chrome.mjs:82` | no |
| `chrome.svgToPng` | decision.renderDecision | SVG and PNG paths and browser settings | result with PNG path or skip note | — | `core/chrome.mjs:179` | no |
| `context-map.available` | index.available | workspace | availability, ids and missing decompose reason | — | `diagrams/context-map.mjs:41` | no |
| `context-map.build` | context-map.svg | diagram spec and applicable previous layout | geometry, SVG decorations and warnings | — | `diagrams/context-map.mjs:123` | no |
| `context-map.parts` | module API | diagram spec and applicable options | SVG parts and layout | — | `diagrams/context-map.mjs:129` | no |
| `context-map.spec` | index.specs | workspace decompose data and diagram id | diagram spec | — | `diagrams/context-map.mjs:62` | no |
| `context-map.strategicType` | context-map.spec | context id and workspace | domain type and label | — | `diagrams/context-map.mjs:48` | no |
| `context-map.svg` | index.renderAll | diagram spec and SVG options | SVG document, layout and warnings | — | `diagrams/context-map.mjs:134` | no |
| `core-domain-chart.available` | index.available | workspace | availability, ids and missing strategize reason | — | `diagrams/core-domain-chart.mjs:16` | no |
| `core-domain-chart.build` | core-domain-chart.svg | diagram spec and applicable previous layout | geometry, SVG decorations and warnings | — | `diagrams/core-domain-chart.mjs:95` | no |
| `core-domain-chart.parts` | module API | diagram spec and applicable options | SVG parts and layout | — | `diagrams/core-domain-chart.mjs:142` | no |
| `core-domain-chart.spec` | index.specs | workspace strategize data and diagram id | diagram spec | — | `diagrams/core-domain-chart.mjs:25` | no |
| `core-domain-chart.svg` | index.renderAll | diagram spec and SVG options | SVG document, layout and warnings | — | `diagrams/core-domain-chart.mjs:147` | no |
| `decision.decisionSvg` | renderDecision | workspace, step and decision | comparison SVG and warnings | — | `diagrams/decision.mjs:182` | no |
| `decision.findDecision` | main | workspace and qualified or bare decision id | decision and step or null | — | `diagrams/decision.mjs:22` | no |
| `decision.loadOptionSpec` | optionSvg | workspace, decision and option | spec or missing or unreadable note | — | `diagrams/decision.mjs:118` | no |
| `decision.main` | ddd decision render DIR DID | CLI arguments | stdout paths or help, stderr diagnostics | 0 help or success; 1 missing decision; 2 input error | `diagrams/decision.mjs:267` | yes |
| `decision.optionSvg` | explorers/decisions | workspace, decision and option | SVG and metadata | — | `diagrams/decision.mjs:149` | no |
| `decision.renderDecision` | main | workspace, decision id and output options | files or missing-decision error | — | `diagrams/decision.mjs:243` | no |
| `decision.stepOf` | loadOptionSpec | workspace and decision | step or unknown | — | `diagrams/decision.mjs:109` | no |
| `decision.toSpec` | loadOptionSpec | JSON and overrides | diagram spec or error | — | `diagrams/decision.mjs:98` | no |
| `event-storm.available` | index.available | workspace | availability, ids and missing discover reason | — | `diagrams/event-storm.mjs:18` | no |
| `event-storm.build` | event-storm.svg | diagram spec and applicable previous layout | geometry, SVG decorations and warnings | — | `diagrams/event-storm.mjs:239` | yes |
| `event-storm.parts` | module API | diagram spec and applicable options | SVG parts and layout | — | `diagrams/event-storm.mjs:276` | no |
| `event-storm.policyText` | event-storm.spec | policy and discover data | policy label and sublabel | — | `diagrams/event-storm.mjs:41` | no |
| `event-storm.spec` | index.specs | workspace discover data and diagram id | diagram spec | — | `diagrams/event-storm.mjs:53` | yes |
| `event-storm.stickyText` | aggregates.spec | sticky label | label and optional sublabel | — | `diagrams/event-storm.mjs:25` | no |
| `event-storm.svg` | index.renderAll | diagram spec and SVG options | SVG document, layout and warnings | — | `diagrams/event-storm.mjs:281` | no |
| `flows.available` | index.available | workspace | availability, ids and missing connect reason | — | `diagrams/flows.mjs:20` | no |
| `flows.build` | flows.svg | diagram spec and applicable previous layout | geometry, SVG decorations and warnings | — | `diagrams/flows.mjs:138` | no |
| `flows.flowId` | flows.spec | diagram id | bare flow id | — | `diagrams/flows.mjs:16` | no |
| `flows.parts` | module API | diagram spec and applicable options | SVG parts and layout | — | `diagrams/flows.mjs:171` | no |
| `flows.spec` | index.specs | workspace connect data and diagram id | diagram spec | — | `diagrams/flows.mjs:39` | no |
| `flows.svg` | index.renderAll | diagram spec and SVG options | SVG document, layout and warnings | — | `diagrams/flows.mjs:176` | no |
| `grid.autoGrid` | layout.layoutWithGrid | nodes, edges and column cap | ordered grid cells | — | `core/grid.mjs:104` | yes |
| `grid.boundaryBox` | upstream render-core suite | members and padding | boundary box or null | — | `core/grid.mjs:68` | no |
| `grid.canvasSize` | upstream render-core suite | boxes, boundaries and margins | canvas size | — | `core/grid.mjs:94` | no |
| `grid.cellToXY` | componentBox | row, column and grid | pixel coordinates | — | `core/grid.mjs:25` | no |
| `grid.componentBox` | placeNodes | node, grid | box with centre and optional cells | — | `core/grid.mjs:38` | no |
| `grid.gridSettings` | upstream render-core suite | grid overrides | merged settings | — | `core/grid.mjs:21` | no |
| `grid.placeNodes` | upstream render-core suite | nodes, edges, grid and column cap | box map | — | `core/grid.mjs:56` | no |
| `index.available` | review | workspace | available and missing diagram lists | — | `diagrams/index.mjs:27` | no |
| `index.generatorFor` | review | diagram id | generator or undefined | — | `diagrams/index.mjs:51` | no |
| `index.renderAll` | ddd review DIR --write-diagrams | workspace and output settings | written SVG and layouts, skipped diagrams and warnings | — | `diagrams/index.mjs:65` | no |
| `index.specs` | own module API | workspace | available specs | — | `diagrams/index.mjs:42` | no |
| `layout.elkAvailable` | upstream render-core suite | environment | availability boolean | — | `core/layout.mjs:55` | no |
| `layout.layout` | _compose.layoutGraph | graph, previous layout and engine settings | layout with geometry, warnings and engine | — | `core/layout.mjs:458` | yes |
| `layout.nodeSize` | elkGraph | node label and size | snapped dimensions | — | `core/layout.mjs:60` | no |
| `layout.serializeLayout` | _compose.layoutJson | layout | stable JSON | — | `core/layout.mjs:493` | no |
| `legend.legend` | _compose.composeBody | used kinds and SVG settings | legend SVG | — | `core/legend.mjs:89` | no |
| `legend.legendHeight` | _compose.composeBody | used kinds, width and catalogue | legend height | — | `core/legend.mjs:83` | no |
| `legend.usedKinds` | _compose.composeBody | nodes, edges and groups | unique kinds by category | — | `core/legend.mjs:43` | no |
| `palette.contextColor` | svg.boxed | identifier and theme | colour slot and theme values | — | `core/palette.mjs:26` | no |
| `palette.edgeStyle` | legend.legend | edge kind | line and marker style | — | `core/palette.mjs:58` | no |
| `palette.hashId` | _compose.fingerprint | identifier | 32-bit hash | — | `core/palette.mjs:16` | no |
| `palette.paletteCss` | svg.themeCss | none | palette CSS | — | `core/palette.mjs:84` | no |
| `palette.stickyColor` | svg re-export | kind and theme | sticky colour and label | — | `core/palette.mjs:44` | no |
| `route.anchor` | connectionPath | box and side | point | — | `core/route.mjs:71` | no |
| `route.chosenSide` | connectionPath | side and fallback | resolved side | — | `core/route.mjs:95` | no |
| `route.connectionPath` | layout.layoutIncremental | endpoint boxes and routing options | path, points, sides, label and crossing count | — | `core/route.mjs:311` | yes |
| `route.crossesUnrelatedNode` | layout.crossingWarnings | points, boxes and exclusions | box or null | — | `core/route.mjs:236` | no |
| `route.defaultFromSide` | connectionPath | 2 boxes | source side | — | `core/route.mjs:81` | no |
| `route.defaultToSide` | connectionPath | 2 boxes | target side | — | `core/route.mjs:88` | no |
| `route.isFinitePoint` | rectsOverlap | coordinates | finite-point boolean | — | `core/route.mjs:6` | no |
| `route.labelCandidates` | placeLabels | points and width threshold | label candidates | — | `core/route.mjs:188` | no |
| `route.labelPoint` | connectionPath | points | label point | — | `core/route.mjs:202` | no |
| `route.normalizePoints` | connectionPath | points | normalised points | — | `core/route.mjs:173` | no |
| `route.placeLabels` | layout.layoutIncremental | routes, edges, boxes and obstacles | routes with label placements | — | `core/route.mjs:206` | no |
| `route.polylinePath` | roundedPath | points | SVG path | — | `core/route.mjs:148` | no |
| `route.rectsOverlap` | layout.placeNew | 2 boxes and gap | overlap boolean | — | `core/route.mjs:10` | no |
| `route.roundedPath` | _compose.composeBody | points and radius | rounded SVG path | — | `core/route.mjs:152` | no |
| `route.routeEdges` | layout.layoutWithGrid | edges, boxes and options | ordered routes or null | — | `core/route.mjs:377` | no |
| `route.segmentIntersectsRect` | _compose.placeEdgeLabels | segment, box and gap | intersection boolean | — | `core/route.mjs:23` | no |
| `route.spreadPorts` | routeEdges | edges, boxes and port spacing | endpoint map | — | `core/route.mjs:99` | no |
| `scene.renderScene` | upstream render-core suite | graph, layout and render options | rendered scene | — | `core/scene.mjs:25` | no |
| `svg.attrs` | rect | attributes | serialized attributes | — | `core/svg.mjs:20` | no |
| `svg.boundary` | _compose.composeBody | boundary and renderer options | frame or title SVG | — | `core/svg.mjs:156` | no |
| `svg.boxed` | _compose.composeBody | label, box and node options | node SVG | — | `core/svg.mjs:112` | no |
| `svg.contextColor` | renderer imports | same arguments as the defining export | same result as the defining export | — | `core/svg.mjs:8` | no |
| `svg.domId` | _compose.chip | identifier parts | SVG id | — | `core/svg.mjs:30` | no |
| `svg.edge` | _compose.composeBody | diagram id and edge details | edge SVG | — | `core/svg.mjs:88` | no |
| `svg.edgeBase` | legend.legend | edge kind | marker family | — | `core/svg.mjs:70` | no |
| `svg.edgeStyle` | renderer imports | same arguments as the defining export | same result as the defining export | — | `core/svg.mjs:8` | no |
| `svg.esc` | decision.decisionSvg | value | escaped text | — | `core/svg.mjs:16` | no |
| `svg.group` | _compose.composeBody | children and attributes | group SVG | — | `core/svg.mjs:64` | no |
| `svg.markerDefs` | decision.decisionSvg | diagram id | marker definitions | — | `core/svg.mjs:78` | no |
| `svg.markerId` | legend.legend | diagram and edge kind | marker id | — | `core/svg.mjs:74` | no |
| `svg.paletteCss` | renderer imports | same arguments as the defining export | same result as the defining export | — | `core/svg.mjs:8` | no |
| `svg.path` | edge | path data and style | path SVG | — | `core/svg.mjs:60` | no |
| `svg.rect` | decision.decisionSvg | box and attributes | rect SVG | — | `core/svg.mjs:37` | no |
| `svg.stickyColor` | renderer imports | same arguments as the defining export | same result as the defining export | — | `core/svg.mjs:8` | no |
| `svg.svgDocument` | _compose.compose | id, size, title and body | SVG document | — | `core/svg.mjs:241` | no |
| `svg.text` | decision.decisionSvg | position, value and style | text SVG | — | `core/svg.mjs:41` | no |
| `svg.textUnits` | renderer imports | same arguments as the defining export | same result as the defining export | — | `core/svg.mjs:7` | no |
| `svg.themeCss` | svgDocument | none | theme CSS | — | `core/svg.mjs:187` | no |
| `svg.truncate` | text | label, width and size | fitted label | — | `core/svg.mjs:54` | no |
| `teams-deployables.available` | index.available | workspace | availability, ids and missing organise reason | — | `diagrams/teams-deployables.mjs:19` | no |
| `teams-deployables.build` | teams-deployables.svg | diagram spec and applicable previous layout | geometry, SVG decorations and warnings | — | `diagrams/teams-deployables.mjs:118` | no |
| `teams-deployables.parts` | module API | diagram spec and applicable options | SVG parts and layout | — | `diagrams/teams-deployables.mjs:153` | no |
| `teams-deployables.spec` | index.specs | workspace organise data and diagram id | diagram spec | — | `diagrams/teams-deployables.mjs:26` | no |
| `teams-deployables.svg` | index.renderAll | diagram spec and SVG options | SVG document, layout and warnings | — | `diagrams/teams-deployables.mjs:158` | no |
| `textfit.availableTextWidth` | fits | box width | width after padding | — | `core/textfit.mjs:48` | no |
| `textfit.fits` | own module API | text, box width and minimum font size | fit boolean | — | `core/textfit.mjs:56` | no |
| `textfit.fittedFontSize` | svg.text | text, width and size limits | font size | — | `core/textfit.mjs:37` | no |
| `textfit.minimumTextWidth` | fits | text and minimum font size | minimum width | — | `core/textfit.mjs:44` | no |
| `textfit.textUnits` | svg.truncate | text | estimated character units | — | `core/textfit.mjs:19` | no |
| `textfit.textWidth` | _compose.placeEdgeLabels | text and size | estimated width | — | `core/textfit.mjs:33` | no |
| `textfit.widthFor` | layout.nodeSize | text and font size | rounded padded width | — | `core/textfit.mjs:52` | no |

The browser runtime is a script loaded for pan, zoom, focus and search. It has no module exports and Node coverage does not load it.

## Bugs found

- `event-storm.spec` can emit the same command-to-event edge twice on the first event that uses a command. The duplicate is retained in `storm-spec.json`.
- `decision render` treats an absent workspace as an empty workspace and reports a missing decision. `loadWorkspace` tolerates missing workspace files.
