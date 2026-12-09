# Seeded faults

Each mutation yielded an assertion failure in the named test and was restored with `git checkout -- <file>` before continuing.

| Function | Mutation | Failing test |
| --- | --- | --- |
| `core/grid.mjs autoGrid` | `if (maxCols && col >= maxCols) {` → `if (maxCols && col > maxCols) {` | autoGrid preserves |
| `core/layout.mjs layoutIncremental` | `nodes.set(n.id, { x: p.x, y: p.y, w: size.w, h: size.h });` → `nodes.set(n.id, { x: p.x + 8, y: p.y, w: size.w, h: size.h });` | layout keeps |
| `core/layout.mjs placeNew` | `step < 400` → `step < 0` | layout keeps |
| `core/layout.mjs layout` | `why = 'engine: grid requested'` → `why = ''` | layout returns exact grid |
| `core/layout.mjs snapAll` | `const points = dedupe(pts.map((p) => ({ x: r1(p.x), y: r1(p.y) })));` → `const points = dedupe(pts.map((p) => ({ x: r1(p.x) + 1, y: r1(p.y) })));` | layout snaps |
| `core/route.mjs connectionPath` | `offset = 0, gap = 4, radius = 8, avoid = [],` → `offset = 8, gap = 4, radius = 8, avoid = [],` | connectionPath chooses |
| `diagrams/_compose.mjs composeBody` | `if (underlay.length) parts.push(group(underlay, { class: 'layer-underlay', ...shift }));` → `if (!underlay.length) parts.push(group(underlay, { class: 'layer-underlay', ...shift }));` | composeBody translates |
| `diagrams/event-storm.mjs spec` | `const laneId = phaseIds.has(e.phase) ? e.phase : '_unphased';` → `const laneId = phases[0].id;` | event storm preserves |
| `diagrams/event-storm.mjs pushSlot` | `lane: laneId, slot: index, row: 'event', pivotal: pivotal.has(event.id),` → `lane: laneId, slot: index + 1, row: 'event', pivotal: pivotal.has(event.id),` | event storm preserves |
| `diagrams/event-storm.mjs place` | `const bx = n.row === 'read-model' ? right - STICKY_W - 8 - STICKY_W : right - STICKY_W;` → `const bx = n.row === 'read-model' ? right - STICKY_W - 16 - STICKY_W : right - STICKY_W;` | event storm places |
| `diagrams/event-storm.mjs routes` | `if (Math.abs(ac.x - bc.x) < 1) {` → `if (Math.abs(ac.x - bc.x) < 0) {` | event storm places |
| `diagrams/decision.mjs main` | `process.stdout.write(`${USAGE}\n`); return 0;` → `process.stdout.write(`${USAGE}\n`); return 1;` | decision render help |
| `diagrams/decision.mjs main` | `error: unrecognized arguments: ${a}\n`); return 2;` → `error: unrecognized arguments: ${a}\n`); return 1;` | decision render rejects an unknown |
| `diagrams/decision.mjs main` | `if (args.length !== 2)` → `if (args.length < 1)` | decision render rejects a missing |
| `diagrams/decision.mjs main` | `cannot load workspace` → `could not load workspace` | decision render reports an unreadable glossary |
| `diagrams/decision.mjs main` | `not found in ${workspace.dddDir}\n`);` → `was not found in ${workspace.dddDir}\n`);` | decision render reports a missing decision |
| `diagrams/decision.mjs main` | Compare the requested SVG path for equality before renaming | decision render writes the requested SVG path and prints it |
