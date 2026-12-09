import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

import { loadWorkspace } from '../../workspace.mjs';
import { checkSchema } from '../../jsonschema.mjs';
import { layout as elkLayout, NODE_H, SPACING } from '../core/layout.mjs';
import { textUnits } from '../core/textfit.mjs';
import { titleCase } from '../diagrams/_compose.mjs';
import { spec as contextMapSpec, available as contextMapAvailable } from '../diagrams/context-map.mjs';
import { spec as flowSpec, available as flowsAvailable, flowId } from '../diagrams/flows.mjs';

const HERE = path.dirname(fileURLToPath(import.meta.url));
export const BLUEPRINT_VENDORED = path.resolve(HERE, '..', '..', '..', '..', 'skills', 'blueprint');
export const BLUEPRINT_SCHEMA_DIR = path.join(BLUEPRINT_VENDORED, 'schemas');
export const SKILL_MISSING = `ddd export blueprint: the blueprint skill is missing at ${BLUEPRINT_VENDORED} (the plugin is incomplete; reinstall it, or set BLUEPRINT_HOME to a checkout)`;

const QUALITIES = new Set(['standard', 'showcase']);

const schemaCache = new Map();
const FILE_REF = /^([\w-]+)\.schema\.json(#.*)$/;

export function loadBlueprintSchema(type, schemaDir = BLUEPRINT_SCHEMA_DIR) {
  const key = `${schemaDir}\u0000${type}`;
  if (schemaCache.has(key)) return schemaCache.get(key);
  const read = (name) => JSON.parse(fs.readFileSync(path.join(schemaDir, `${name}.schema.json`), 'utf8'));
  const schema = read(type);
  const referenced = new Set();
  const inline = (node) => {
    if (Array.isArray(node)) return node.map(inline);
    if (node && typeof node === 'object') {
      const out = {};
      for (const [k, v] of Object.entries(node)) {
        const m = k === '$ref' && typeof v === 'string' ? FILE_REF.exec(v) : null;
        if (m) { referenced.add(m[1]); out[k] = m[2]; } else out[k] = inline(v);
      }
      return out;
    }
    return node;
  };
  const merged = inline(schema);
  let defs = {};
  for (const name of [...referenced].sort()) if (name !== type) defs = { ...defs, ...(read(name).$defs || {}) };
  merged.$defs = { ...defs, ...(merged.$defs || {}) };
  schemaCache.set(key, merged);
  return merged;
}

export function schemaProblems(spec) {
  const type = spec && spec.diagram_type;
  if (type !== 'architecture' && type !== 'sequence') return [`diagram_type ${JSON.stringify(type)} is not exported here`];
  const out = [];
  checkSchema(spec, loadBlueprintSchema(type), '', out);
  return out;
}

const cmp = (a, b) => (a < b ? -1 : a > b ? 1 : 0);
const byId = (a, b) => cmp(a.id, b.id);
const uniq = (list) => [...new Set(list)];

const ARCH_VARIANT = { event: 'dashed', command: 'default', query: 'default', response: 'dashed' };
const SEQ_VARIANT = { event: 'dashed', command: 'default', query: 'return', response: 'return' };

export function blueprintId(id) {
  let s = String(id ?? '').replace(/[^a-zA-Z0-9_-]+/g, '-').replace(/^-+|-+$/g, '');
  if (!/^[a-zA-Z]/.test(s)) s = `n-${s}`;
  return s || 'n';
}

function messageLabel(m, id) {
  return (m && m.name) || titleCase(id || '');
}

function parties(workspace) {
  const s = workspace.steps || {};
  const contexts = new Map(((s.decompose || {}).bounded_contexts || []).map((c) => [c.id, c]));
  const actors = new Map([...((s.discover || {}).actors || []), ...((s.understand || {}).actors || [])].map((a) => [a.id, a]));
  const externals = new Map(((s.discover || {}).external_systems || []).map((x) => [x.id, x]));
  return { contexts, actors, externals };
}

function outsiderComponent(id, { actors, externals }) {
  if (actors.has(id)) return { id: blueprintId(id), type: 'external', label: actors.get(id).name || titleCase(id), sublabel: 'actor' };
  const x = externals.get(id);
  return { id: blueprintId(id), type: 'external', label: x ? x.name || titleCase(id) : titleCase(id), sublabel: 'external system' };
}

const EMPTY_MAP = { graph: { nodes: [], edges: [] } };
const isContextNode = (n) => n.kind === 'context';
const hasId = (x) => x && x.id;

function contextNodesOf(workspace) {
  const cm = contextMapAvailable(workspace).ok ? contextMapSpec(workspace) : EMPTY_MAP;
  return cm.graph.nodes.filter(isContextNode).sort(byId);
}

function contextComponent(n) {
  const sublabel = n.sublabel ? { sublabel: n.sublabel } : {};
  const tag = n.tag ? { tag: n.tag } : {};
  return { id: blueprintId(n.id), type: 'backend', label: n.label, ...sublabel, ...tag };
}

const componentEntry = (n) => [n.id, contextComponent(n)];
const depLabel = (dep) => dep.name || titleCase(dep.id);

const storeComponent = (dep) => ({ id: blueprintId(`${dep.id}-store`), type: 'database', label: `${depLabel(dep)} data`, sublabel: 'own data store' });
const ownStore = (dep) => (dep.data_store === 'own' ? storeComponent(dep) : null);

function deployableLayout(components, dep) {
  const members = uniq(dep.contexts || []).filter((c) => components.has(c)).sort();
  const store = ownStore(dep);
  const storeIds = store ? [store.id] : [];
  const wraps = [...members.map((c) => components.get(c).id), ...storeIds];
  return { dep, members, store, wraps };
}

const layoutFor = (components) => (dep) => deployableLayout(components, dep);

const wrapsSomething = (layout) => layout.wraps.length > 0;
const wrapsNothing = (layout) => layout.wraps.length === 0;
const emptyDeployableWarning = (layout) => `deployable ${layout.dep.id} wraps no known bounded context; no boundary written`;
const boundaryOf = (layout) => ({ kind: 'region', label: depLabel(layout.dep), wraps: layout.wraps, dep: layout.dep.id });
const membersOf = (layout) => layout.members;
const storeOf = (layout) => layout.store;

function unhostedWarnings(contextNodes, layouts) {
  const hosted = new Set(layouts.flatMap(membersOf));
  const unhosted = contextNodes.map((n) => n.id).filter((c) => !hosted.has(c));
  return layouts.length && unhosted.length ? [`not deployed anywhere: ${unhosted.join(', ')}`] : [];
}

const isPerson = (people, id) => people.actors.has(id) || people.externals.has(id);

function registerOutsider(ctx, id) {
  ctx.outsiders.set(id, outsiderComponent(id, ctx.people));
  return true;
}

function ensureParty(ctx, id) {
  return ctx.components.has(id) || ctx.outsiders.has(id) || (isPerson(ctx.people, id) && registerOutsider(ctx, id));
}

const partyOf = (ctx, id) => ctx.components.get(id) || ctx.outsiders.get(id);

function skippedEdge(warnings, m, to) {
  warnings.push(`message ${m.id}: ${m.producer} -> ${to} names a party that is not a context, actor or external system; skipped`);
  return null;
}

function edgeOf(ctx, m, to, fanOut) {
  const id = blueprintId(fanOut ? `${m.id}-to-${to}` : m.id);
  return { id, from: partyOf(ctx, m.producer).id, to: partyOf(ctx, to).id, label: messageLabel(m, m.id), variant: ARCH_VARIANT[m.kind] || 'default' };
}

function messageEdge(ctx, m, to, fanOut) {
  const known = ensureParty(ctx, m.producer) && ensureParty(ctx, to);
  return known ? edgeOf(ctx, m, to, fanOut) : skippedEdge(ctx.warnings, m, to);
}

const sentElsewhere = (m) => (to) => m.producer && to !== m.producer;

function messageEdges(ctx, m) {
  const consumers = uniq(Array.isArray(m.consumers) ? m.consumers : []).sort();
  return consumers.filter(sentElsewhere(m)).map((to) => messageEdge(ctx, m, to, consumers.length > 1)).filter(Boolean);
}

function connectionsOf(ctx, connect) {
  const messages = [...(connect.messages || [])].filter(hasId).sort(byId);
  return messages.flatMap((m) => messageEdges(ctx, m)).sort(byId);
}

function graphTitle(workspace, steps) {
  return String(workspace.manifest?.title || workspace.manifest?.project || steps.understand?.system?.name || 'System');
}

const groupOf = (b) => ({ id: blueprintId(`dep-${b.dep}`), label: b.label, members: [...b.wraps] });
const withoutDep = ({ dep, ...b }) => b;

function deployableLayouts(organise, components, contextNodes, warnings) {
  const layouts = [...(organise.deployables || [])].filter(hasId).sort(byId).map(layoutFor(components));
  warnings.push(...layouts.filter(wrapsNothing).map(emptyDeployableWarning), ...unhostedWarnings(contextNodes, layouts));
  return layouts;
}

function graphNodes(ctx, layouts) {
  return [...ctx.components.values(), ...layouts.map(storeOf).filter(Boolean).sort(byId), ...[...ctx.outsiders.values()].sort(byId)];
}

function graphOf(ctx, layouts, connections) {
  const boundaries = layouts.filter(wrapsSomething).map(boundaryOf);
  return { nodes: graphNodes(ctx, layouts), groups: boundaries.map(groupOf), boundaries: boundaries.map(withoutDep), connections };
}

export function architectureGraph(workspace, warnings = []) {
  const s = workspace.steps || {};
  const contextNodes = contextNodesOf(workspace);
  const components = new Map(contextNodes.map(componentEntry));
  const layouts = deployableLayouts(s.organise || {}, components, contextNodes, warnings);
  const ctx = { components, outsiders: new Map(), people: parties(workspace), warnings };
  const connections = connectionsOf(ctx, s.connect || {});
  return { ...graphOf(ctx, layouts, connections), title: graphTitle(workspace, s), stepCount: Object.keys(s).length };
}

const MAX_COLS = 12;

const elkNode = (n) => ({ id: n.id, label: n.label, sublabel: n.sublabel, kind: n.type });
const elkEdge = (c) => ({ id: c.id, from: c.from, to: c.to, label: c.label });
const elkGroup = (g) => ({ id: g.id, label: g.label, kind: 'deployable', members: g.members });
const elkInput = (graph) => ({ nodes: graph.nodes.map(elkNode), edges: graph.connections.map(elkEdge), groups: graph.groups.map(elkGroup) });

const NO_BOX = { x: 0, y: 0, w: 0, h: 0 };
const laidBox = (n, b) => ({ id: n.id, x: b.x, y: b.y, w: b.w, h: b.h, cx: b.x + b.w / 2, cy: b.y + b.h / 2 });
const boxOfNode = (laid) => (n) => laidBox(n, laid.nodes.get(n.id) || NO_BOX);
const byXThenY = (a, b) => a.x - b.x || a.y - b.y || cmp(a.id, b.id);

const nextColumn = (state, b) => (b.x >= state.right - 0.5 ? { col: state.col + 1, right: b.x + b.w } : { col: state.col, right: Math.max(state.right, b.x + b.w) });

function placeColumn(state, b) {
  const next = nextColumn(state, b);
  b.col = next.col;
  return next;
}

const assignColumns = (byX) => byX.reduce(placeColumn, { col: -1, right: -Infinity }).col + 1;

const centreYOf = (b) => b.cy;
const rowOfBox = (b) => b.row;
const numeric = (a, b) => a - b;
const rankEntry = (value, i) => [value, i];
const roughRow = (minCy, pitch) => (b) => { b.row = Math.round((b.cy - minCy) / pitch); };
const denseRow = (rowIndex) => (b) => { b.row = rowIndex.get(b.row); };

function assignRows(boxes) {
  const pitch = NODE_H + SPACING.comfortable.nodeNode;
  boxes.forEach(roughRow(Math.min(...boxes.map(centreYOf)), pitch));
  const rowIndex = new Map([...new Set(boxes.map(rowOfBox))].sort(numeric).map(rankEntry));
  boxes.forEach(denseRow(rowIndex));
}

const byColThenRow = (a, b) => a.col - b.col || a.row - b.row || cmp(a.id, b.id);
const freeRow = (occ, col, row) => (occ.has(`${row},${col}`) ? freeRow(occ, col, row + 1) : row);
const settleBox = (occ) => (b) => { b.row = freeRow(occ, b.col, b.row); occ.add(`${b.row},${b.col}`); };

function resolveCollisions(boxes) {
  [...boxes].sort(byColThenRow).forEach(settleBox(new Set()));
}

const NO_GROUP = { y: 0, x: 0 };
const groupPos = (laid, g) => laid.groups.get(g.id) || NO_GROUP;

function compareGroups(laid, a, b) {
  const ga = groupPos(laid, a);
  const gb = groupPos(laid, b);
  return ga.y - gb.y || ga.x - gb.x || cmp(a.id, b.id);
}

const byGroupPos = (laid) => (a, b) => compareGroups(laid, a, b);
const idOf = (x) => x.id;
const boxRank = (b, i) => [b.id, i];
const cellEntry = (b) => [b.id, { row: b.row, col: b.col }];

function bandFallback(graph, laid, byX, why) {
  const groupOrder = [...graph.groups].sort(byGroupPos(laid)).map(idOf);
  const xRank = new Map(byX.map(boxRank));
  return { ...placeInBands(graph, { groupOrder, xRank }), note: `grid from ${laid.engine} layout rejected (${why}); placed a row per deployable` };
}

const gridPlacement = (laid, cells) => ({ cells, engine: `${laid.engine} quantised`, note: null });

function chooseGrid(graph, laid, placed) {
  const invalid = boundaryProblem(placed.cells, graph.groups);
  const why = invalid || `${placed.cols} columns exceed blueprint's ${MAX_COLS}`;
  return !invalid && placed.cols <= MAX_COLS ? gridPlacement(laid, placed.cells) : bandFallback(graph, laid, placed.byX, why);
}

export async function placeNodes(graph, warnings = []) {
  const laid = await elkLayout(elkInput(graph), { direction: 'RIGHT' });
  const boxes = graph.nodes.map(boxOfNode(laid));
  const byX = [...boxes].sort(byXThenY);
  const cols = assignColumns(byX);
  assignRows(boxes);
  resolveCollisions(boxes);
  return chooseGrid(graph, laid, { cells: new Map(boxes.map(cellEntry)), cols, byX });
}

function boundaryProblem(cells, groups) {
  const bbox = (g) => {
    const cs = g.members.map((m) => cells.get(m)).filter(Boolean);
    if (!cs.length) return null;
    return { r0: Math.min(...cs.map((c) => c.row)), r1: Math.max(...cs.map((c) => c.row)), c0: Math.min(...cs.map((c) => c.col)), c1: Math.max(...cs.map((c) => c.col)) };
  };
  const boxes = groups.map((g) => ({ g, box: bbox(g) })).filter((x) => x.box);
  for (const { g, box } of boxes) {
    const members = new Set(g.members);
    for (const [id, c] of cells) {
      if (members.has(id)) continue;
      if (c.row >= box.r0 && c.row <= box.r1 && c.col >= box.c0 && c.col <= box.c1) return `boundary ${g.label} would enclose ${id}`;
    }
  }
  for (let i = 0; i < boxes.length; i += 1) {
    for (let j = i + 1; j < boxes.length; j += 1) {
      const a = boxes[i].box; const b = boxes[j].box;
      if (a.r0 <= b.r1 && b.r0 <= a.r1 && a.c0 <= b.c1 && b.c0 <= a.c1) return `boundaries ${boxes[i].g.label} and ${boxes[j].g.label} would overlap`;
    }
  }
  return null;
}

function placeInBands(graph, { groupOrder, xRank }) {
  const { nodes, groups, connections } = graph;
  const rank = (id) => xRank.get(id) ?? 0;
  const byRank = (a, b) => rank(a) - rank(b) || cmp(a, b);
  const grouped = new Set(groups.flatMap((g) => g.members));
  const outDeg = new Map(); const inDeg = new Map();
  for (const c of connections) { outDeg.set(c.from, (outDeg.get(c.from) || 0) + 1); inDeg.set(c.to, (inDeg.get(c.to) || 0) + 1); }
  const loose = nodes.filter((n) => !grouped.has(n.id));
  const top = loose.filter((n) => n.type === 'external' && (outDeg.get(n.id) || 0) > 0 && !(inDeg.get(n.id) || 0)).map((n) => n.id).sort(byRank);
  const bottom = loose.filter((n) => n.type === 'external' && !top.includes(n.id)).map((n) => n.id).sort(byRank);
  const rest = loose.filter((n) => n.type !== 'external').map((n) => n.id).sort(byRank);
  const cells = new Map();
  let row = 0;
  const place = (ids) => {
    let col = 0;
    for (const id of ids) {
      if (col >= MAX_COLS) { row += 1; col = 0; }
      cells.set(id, { row, col: col++ });
    }
    if (ids.length) row += 1;
  };
  place(top);
  for (const gid of groupOrder) {
    const g = groups.find((x) => x.id === gid);
    place([...g.members].sort(byRank));
  }
  place(bottom);
  place(rest);
  return { cells, engine: 'bands' };
}

const CELL_H = 64;
const CELL_MIN_W = 120;
const LANE = 12;
const FRAME_PAD = 30;
const FRAME_BOTTOM = 50;
const TITLE_BAND = 20;
const CLEAR = 2;
const MARGIN = 40;
const LEGEND_H = 28;

const labelMaskW = (label) => Math.max(30, textUnits(label) * 4.8 + 10);
const roundUp10 = (v) => Math.ceil(v / 10) * 10;

function segmentIntersectsRect(a, b, rect, gap = 0) {
  const x1 = rect.x - gap; const y1 = rect.y - gap; const x2 = rect.x + rect.width + gap; const y2 = rect.y + rect.height + gap;
  const inBox = (p) => p[0] >= x1 && p[0] <= x2 && p[1] >= y1 && p[1] <= y2;
  if (inBox(a) || inBox(b)) return true;
  const corners = [[x1, y1], [x2, y1], [x2, y2], [x1, y2]];
  for (let i = 0; i < 4; i += 1) if (segmentsCross(a, b, corners[i], corners[(i + 1) % 4])) return true;
  return false;
}

function segmentsCross(p1, p2, p3, p4) {
  const d = (p, q, r) => (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
  const d1 = d(p3, p4, p1); const d2 = d(p3, p4, p2); const d3 = d(p1, p2, p3); const d4 = d(p1, p2, p4);
  if (((d1 > 0 && d2 < 0) || (d1 < 0 && d2 > 0)) && ((d3 > 0 && d4 < 0) || (d3 < 0 && d4 > 0))) return true;
  const on = (p, q, r) => Math.min(p[0], q[0]) <= r[0] && r[0] <= Math.max(p[0], q[0]) && Math.min(p[1], q[1]) <= r[1] && r[1] <= Math.max(p[1], q[1]);
  return (d1 === 0 && on(p3, p4, p1)) || (d2 === 0 && on(p3, p4, p2)) || (d3 === 0 && on(p1, p2, p3)) || (d4 === 0 && on(p1, p2, p4));
}

function rectsOverlap(a, b, gap = 0) {
  return !(a.x + a.width + gap <= b.x || b.x + b.width + gap <= a.x || a.y + a.height + gap <= b.y || b.y + b.height + gap <= a.y);
}

const cellKey = (r, c) => `${r},${c}`;
const colOfCell = (c) => c.col;
const occupancy = (cells) => new Map([...cells].map(([id, c]) => [cellKey(c.row, c.col), id]));
const columnCount = (cells) => 1 + Math.max(...[...cells.values()].map(colOfCell));

function between(x, y) {
  const lo = Math.min(x, y);
  return Array.from({ length: Math.max(0, Math.max(x, y) - lo - 1) }, (_, i) => lo + 1 + i);
}

const freeInRow = (occ, row) => (c) => !occ.get(cellKey(row, c));
const freeInCol = (occ, col) => (r) => !occ.get(cellKey(r, col));
const rowFree = (occ, row, x, y) => between(x, y).every(freeInRow(occ, row));
const colFree = (occ, col, x, y) => between(x, y).every(freeInCol(occ, col));

function emptyBetween(occ, a, b) {
  const sameCol = a.col === b.col;
  return a.row === b.row ? rowFree(occ, a.row, a.col, b.col) : sameCol && colFree(occ, a.col, a.row, b.row);
}

const sidesH = (dx) => (dx > 0 ? ['right', 'left'] : ['left', 'right']);
const sidesV = (dy) => (dy > 0 ? ['bottom', 'top'] : ['top', 'bottom']);
const sideRoute = (kind, axis, [fromSide, toSide]) => ({ kind, axis, fromSide, toSide });
const viaRoute = ([fromSide, toSide], via) => ({ kind: 'via', fromSide, toSide, via });
const centreOf = (cell) => ({ cell, side: 'centre' });
const gutterAt = (gutter) => ({ gutter });
const columnVia = (sides, g, conn) => viaRoute(sides, [{ x: gutterAt(g), y: centreOf(conn.from) }, { x: gutterAt(g), y: centreOf(conn.to) }]);
const rowVia = (sides, h, conn) => viaRoute(sides, [{ x: centreOf(conn.from), y: gutterAt(h) }, { x: centreOf(conn.to), y: gutterAt(h) }]);

function elbowVia(ctx, g) {
  const { from, to } = ctx.conn;
  return viaRoute([ctx.h[0], ctx.v[1]], [{ x: gutterAt(g.gA), y: centreOf(from) }, { x: gutterAt(g.gA), y: gutterAt(g.hB) }, { x: centreOf(to), y: gutterAt(g.hB) }]);
}

const isAdjacentH = ({ a, b }) => a.row === b.row && Math.abs(a.col - b.col) === 1;
const isAdjacentV = ({ a, b }) => a.col === b.col && Math.abs(a.row - b.row) === 1;
const isStraight = ({ a, b, occ }) => emptyBetween(occ, a, b);
const isDiagonal = ({ dx, dy }) => dx !== 0 && dy !== 0;
const isSameColumn = ({ a, b }) => a.col === b.col;
const always = () => true;

const adjacentH = (ctx) => sideRoute('adjacent', 'h', ctx.h);
const adjacentV = (ctx) => sideRoute('adjacent', 'v', ctx.v);
const straightRoute = (ctx) => (ctx.a.row === ctx.b.row ? sideRoute('straight', 'h', ctx.h) : sideRoute('straight', 'v', ctx.v));

function diagonalGutters({ a, b, dx, dy }) {
  return { gA: dx > 0 ? a.col : a.col - 1, hA: dy > 0 ? a.row : a.row - 1, hB: dy > 0 ? b.row - 1 : b.row };
}

const downOrElbow = (ctx, g) => (colFree(ctx.occ, ctx.b.col, ctx.a.row, ctx.b.row) ? rowVia(ctx.v, g.hA, ctx.conn) : elbowVia(ctx, g));

function diagonalRoute(ctx) {
  const g = diagonalGutters(ctx);
  return rowFree(ctx.occ, ctx.b.row, ctx.a.col, ctx.b.col) ? columnVia(ctx.h, g.gA, ctx.conn) : downOrElbow(ctx, g);
}

function columnDetour({ a, conn, nCols }) {
  const g = a.col < nCols - 1 ? a.col : a.col - 1;
  const side = g === a.col ? 'right' : 'left';
  return columnVia([side, side], g, conn);
}

function rowDetour({ a, conn }) {
  const h = a.row > 0 ? a.row - 1 : a.row;
  const side = h === a.row ? 'bottom' : 'top';
  return rowVia([side, side], h, conn);
}

const ROUTE_RULES = [
  [isAdjacentH, adjacentH],
  [isAdjacentV, adjacentV],
  [isStraight, straightRoute],
  [isDiagonal, diagonalRoute],
  [isSameColumn, columnDetour],
  [always, rowDetour],
];
const ruleMatches = (ctx) => ([test]) => test(ctx);
const pickRoute = (ctx) => ROUTE_RULES.find(ruleMatches(ctx))[1](ctx);

function takeLane(laneUse, axis, index) {
  const m = laneUse[axis];
  const list = m.get(index) || [];
  m.set(index, list);
  list.push(null);
  return list.length - 1;
}

function remember(map, key, value) {
  map.set(key, value);
  return value;
}

const laneOf = (lanes, axis, g) => (lanes.seen[axis].has(g) ? lanes.seen[axis].get(g) : remember(lanes.seen[axis], g, takeLane(lanes.use, axis, g)));
const endHasGutter = ([end]) => end.gutter !== undefined;
const gutterEnds = (p) => [[p.x, 'v'], [p.y, 'h']].filter(endHasGutter);
const setLane = (lanes) => ([end, axis]) => { end.lane = laneOf(lanes, axis, end.gutter); };

function assignLanes(via, laneUse) {
  const lanes = { use: laneUse, seen: { v: new Map(), h: new Map() } };
  via.flatMap(gutterEnds).forEach(setLane(lanes));
}

function routeContext(conn, env) {
  const a = env.cells.get(conn.from);
  const b = env.cells.get(conn.to);
  const dx = Math.sign(b.col - a.col);
  const dy = Math.sign(b.row - a.row);
  return { conn, a, b, dx, dy, h: sidesH(dx), v: sidesV(dy), occ: env.occ, nCols: env.nCols };
}

function bundleFor(pairSeen, conn) {
  const key = [conn.from, conn.to].sort().join('\u0000');
  const bundle = pairSeen.get(key) || [];
  pairSeen.set(key, bundle);
  return bundle;
}

function routeOne(env, conn) {
  const bundle = bundleFor(env.pairSeen, conn);
  const route = pickRoute(routeContext(conn, env));
  if (route.via) assignLanes(route.via, env.laneUse);
  route.bundle = bundle;
  bundle.push(conn.id);
  return route;
}

function routeConnections(connections, cells) {
  const env = { cells, occ: occupancy(cells), nCols: columnCount(cells), laneUse: { v: new Map(), h: new Map() }, pairSeen: new Map() };
  const routes = new Map(connections.map((conn) => [conn.id, routeOne(env, conn)]));
  return { routes, laneUse: env.laneUse, nCols: env.nCols };
}

const lengthOf = (list) => list.length;
const laneCount = (lanes) => Math.max(0, ...[...lanes.values()].map(lengthOf));
const connMask = (c) => labelMaskW(c.label);
const nodeWidth = (n) => roundUp10(textUnits(n.label) * 6.6 + 12);

function gridOf(graph, nCols, laneUse) {
  const maxMask = Math.max(30, ...graph.connections.map(connMask));
  const cellW = Math.max(CELL_MIN_W, ...graph.nodes.map(nodeWidth));
  const gapX = roundUp10(Math.max(120, maxMask + 8, 68 + LANE * laneCount(laneUse.v)));
  const gapY = roundUp10(Math.max(120, 76 + LANE * laneCount(laneUse.h) + 24));
  return { mode: 'grid', origin: [gapX, gapY], cols: nCols, gapX, gapY, cellW, cellH: CELL_H };
}

const colX = (grid, c) => grid.origin[0] + c * (grid.cellW + grid.gapX);
const rowY = (grid, r) => grid.origin[1] + r * (CELL_H + grid.gapY);

function boxAt(grid, id, cell) {
  const x = colX(grid, cell.col);
  const y = rowY(grid, cell.row);
  return { id, x, y, width: grid.cellW, height: CELL_H, cx: x + grid.cellW / 2, cy: y + CELL_H / 2 };
}

const boxEntry = (grid, cells) => (n) => [n.id, boxAt(grid, n.id, cells.get(n.id))];

function laneOffset(laneUse, axis, index, k) {
  const n = (laneUse[axis].get(index) || []).length;
  return (k - (n - 1) / 2) * LANE;
}

const gutterX = (env, g, k) => colX(env.grid, g) + env.grid.cellW + env.grid.gapX / 2 + laneOffset(env.laneUse, 'v', g, k);
const gutterY = (env, h, k) => rowY(env.grid, h) + CELL_H + (FRAME_BOTTOM + 2 + env.grid.gapY - TITLE_BAND - 4) / 2 + laneOffset(env.laneUse, 'h', h, k);

const ANCHORS = {
  left: (b) => [b.x, b.cy],
  right: (b) => [b.x + b.width, b.cy],
  top: (b) => [b.cx, b.y],
};
const bottomAnchor = (b) => [b.cx, b.y + b.height];
const anchorAt = (boxes, id, side) => (ANCHORS[side] || bottomAnchor)(boxes.get(id));

const resolveX = (env, x) => (x.gutter !== undefined ? gutterX(env, x.gutter, x.lane) : env.boxes.get(x.cell).cx);
const resolveY = (env, y) => (y.gutter !== undefined ? gutterY(env, y.gutter, y.lane) : env.boxes.get(y.cell).cy);
const resolvePoint = (env) => (p) => [resolveX(env, p.x), resolveY(env, p.y)];

const boxLeft = (m) => m.x;
const boxTop = (m) => m.y;
const boxRight = (m) => m.x + m.width;
const boxBottom = (m) => m.y + m.height;

function extentOf(ms) {
  return { minX: Math.min(...ms.map(boxLeft)), minY: Math.min(...ms.map(boxTop)), maxX: Math.max(...ms.map(boxRight)), maxY: Math.max(...ms.map(boxBottom)) };
}

const frameRect = (e) => ({ x: e.minX - FRAME_PAD, y: e.minY - FRAME_PAD, width: e.maxX - e.minX + FRAME_PAD * 2, height: e.maxY - e.minY + FRAME_PAD + FRAME_BOTTOM });
const titleWidth = (frame, label) => Math.min(frame.width - 8, Math.max(30, textUnits(label) * 9 * 0.6 + 10));
const memberBox = (boxes) => (m) => boxes.get(m);

function frameOf(group, boxes) {
  const e = extentOf(group.members.map(memberBox(boxes)).filter(Boolean));
  const frame = frameRect(e);
  return { ...frame, label: group.label, title: { x: frame.x + 4, y: e.minY - TITLE_BAND, width: titleWidth(frame, group.label), height: 16 } };
}

const frameFor = (boxes) => (group) => frameOf(group, boxes);

const spreadKey = (id, side) => `${id}\u0000${side}`;

function pushTo(map, key, value) {
  const list = map.get(key) || [];
  map.set(key, list);
  list.push(value);
}

const adjacentEnds = (conn, r) => [['from', conn.from, r.fromSide, conn.to], ['to', conn.to, r.toSide, conn.from]];
const endsOf = (conn, r) => (r.kind === 'adjacent' ? adjacentEnds(conn, r) : []);
const spreadEntry = (conn, boxes) => ([end, id, side, other]) => [spreadKey(id, side), { conn, end, counterpart: boxes.get(other) }];
const spreadEntries = (routes, boxes) => (conn) => endsOf(conn, routes.get(conn.id)).map(spreadEntry(conn, boxes));

function spreadGroupsOf(connections, routes, boxes) {
  const groups = new Map();
  connections.flatMap(spreadEntries(routes, boxes)).forEach(([key, item]) => pushTo(groups, key, item));
  return groups;
}

const connKey = (c) => `${c.id || ''}\u0000${c.from}\u0000${c.to}\u0000${c.label || ''}`;
const counterpartPos = (vertical, it) => (vertical ? it.counterpart.cy : it.counterpart.cx);
const orderSpread = (pc, qc, p, q) => (pc !== qc ? pc - qc : cmp(connKey(p.conn), connKey(q.conn)));
const compareSpread = (vertical) => (p, q) => orderSpread(counterpartPos(vertical, p), counterpartPos(vertical, q), p, q);

function setSpread(spread, it, i, n, spacing) {
  const s = spread.get(it.conn.id) || {};
  s[it.end] = (i - (n - 1) / 2) * spacing;
  s.index = s.index ?? i;
  s.count = n;
  spread.set(it.conn.id, s);
}

function spreadGroup(spread, key, items, cellW) {
  const vertical = key.endsWith('left') || key.endsWith('right');
  items.sort(compareSpread(vertical));
  const spacing = Math.min(14, Math.max(0, (vertical ? CELL_H : cellW) - 32) / (items.length - 1));
  items.forEach((it, i) => setSpread(spread, it, i, items.length, spacing));
}

const isCrowded = ([, items]) => items.length >= 2;

function spreadOf(spreadGroups, cellW) {
  const spread = new Map();
  [...spreadGroups].filter(isCrowded).forEach(([key, items]) => spreadGroup(spread, key, items, cellW));
  return spread;
}

const NO_SPREAD = { from: 0, to: 0, index: 0, count: 1 };
const labelBox = (lx, ly, w) => ({ x: lx - w / 2, y: ly - 10, width: w, height: 14 });

function adjacentPoints(d, s, boxes) {
  const start = anchorAt(boxes, d.conn.from, d.r.fromSide);
  const end = anchorAt(boxes, d.conn.to, d.r.toSide);
  const i = d.r.axis === 'h' ? 1 : 0;
  start[i] += s.from;
  end[i] += s.to;
  return [start, end];
}

const spreadFrom = (spread) => (it) => (spread.get(it.conn.id) || { from: 0 }).from;
const fromGroup = (env, d, fallback) => env.spreadGroups.get(spreadKey(d.conn.from, d.r.fromSide)) || fallback;

function hLabel(d, s, at, env) {
  const bottom = Math.max(...fromGroup(env, d, []).map(spreadFrom(env.spread))) + d.a.cy;
  d.c.labelDy = (bottom + 16 + 16 * s.index) - at.ly;
  return { lx: at.lx, ly: at.ly + d.c.labelDy };
}

const midYOf = (d, gapY) => (d.r.fromSide === 'bottom' ? d.a.y + d.a.height + gapY / 2 : d.a.y - gapY / 2);

const rightmostOf = (d, env) => Math.max(...fromGroup(env, d, [{ conn: d.conn }]).map(spreadFrom(env.spread))) + d.a.cx;
const stackedY = (midY, s) => midY - 8 * (s.count - 1) + 16 * s.index;

function vLabel(d, s, at, env) {
  const rightmost = rightmostOf(d, env);
  const midY = midYOf(d, env.grid.gapY);
  d.c.labelDx = rightmost + 6 + d.w / 2 - at.lx;
  d.c.labelDy = stackedY(midY, s) - at.ly;
  return { lx: at.lx + d.c.labelDx, ly: at.ly + d.c.labelDy };
}

const keepLabel = (d, s, at) => at;
const spreadLabel = (d, s) => (d.r.axis === 'h' && s.count > 1 ? hLabel : keepLabel);
const labelShift = (d, s) => (d.r.axis === 'v' ? vLabel : spreadLabel(d, s));

function drawAdjacent(d, env) {
  const s = env.spread.get(d.conn.id) || NO_SPREAD;
  const points = adjacentPoints(d, s, env.boxes);
  const at = labelShift(d, s)(d, s, { lx: (points[0][0] + points[1][0]) / 2, ly: points[0][1] - 10 }, env);
  return { points, labelRect: labelBox(at.lx, at.ly, d.w) };
}

function placedLabel(d, points, pick) {
  d.c.labelAt = [round1(pick[0]), round1(pick[1])];
  return { points, labelRect: labelBox(pick[0], pick[1], d.w) };
}

const placeFor = (env, d, first, axis, len) => placeLabel(first, axis, d.w, len, env.placedLabels, env.boxes, env.frames);
const midpoint = (p, q) => [(p[0] + q[0]) / 2, (p[1] + q[1]) / 2];
const straightStart = (d, mid) => (d.r.axis === 'h' ? [mid[0], mid[1] - 10] : [mid[0] + 6 + d.w / 2, mid[1]]);
const straightSpan = (d, start, end) => (d.r.axis === 'h' ? Math.abs(end[0] - start[0]) : Math.abs(end[1] - start[1]));
const axisOf = (horizontal) => (horizontal ? 'h' : 'v');

function drawStraight(d, env) {
  d.c.route = 'straight';
  const start = anchorAt(env.boxes, d.conn.from, d.r.fromSide);
  const end = anchorAt(env.boxes, d.conn.to, d.r.toSide);
  const first = straightStart(d, midpoint(start, end));
  return placedLabel(d, [start, end], placeFor(env, d, first, axisOf(d.r.axis === 'h'), straightSpan(d, start, end)));
}

const roundPoint = (p) => [round1(p[0]), round1(p[1])];
const isFlat = (p, q) => Math.abs(p[1] - q[1]) < 0.01;

function segmentAt(points, i) {
  const p = points[i];
  const q = points[i + 1];
  const horizontal = isFlat(p, q);
  return { len: Math.hypot(q[0] - p[0], q[1] - p[1]) * (horizontal ? 1.5 : 1), i, horizontal, p, q };
}

const longer = (best, seg) => (!best || seg.len > best.len ? seg : best);
const innerSegment = (points) => (_, k) => segmentAt(points, k + 1);
const firstSegment = (points) => ({ i: 0, horizontal: isFlat(points[0], points[1]), p: points[0], q: points[1] });

function labelSegment(points) {
  const inner = Array.from({ length: Math.max(0, points.length - 3) }, innerSegment(points));
  return inner.reduce(longer, null) || firstSegment(points);
}

const segLength = (seg) => Math.hypot(seg.q[0] - seg.p[0], seg.q[1] - seg.p[1]);
const gutterLabelX = (env, g) => colX(env.grid, g) + env.grid.cellW + env.grid.gapX / 2;
const verticalLabelX = (env, g, mid) => (g === undefined ? mid[0] : gutterLabelX(env, g));

function viaLabelStart(seg, r, env) {
  const mid = midpoint(seg.p, seg.q);
  return seg.horizontal ? [mid[0], mid[1] - 10] : [verticalLabelX(env, r.via[seg.i - 1]?.x.gutter, mid), mid[1]];
}

function drawVia(d, env) {
  const via = d.r.via.map(resolvePoint(env));
  const points = [anchorAt(env.boxes, d.conn.from, d.r.fromSide), ...via, anchorAt(env.boxes, d.conn.to, d.r.toSide)];
  d.c.via = via.map(roundPoint);
  const seg = labelSegment(points);
  return placedLabel(d, points, placeFor(env, d, viaLabelStart(seg, d.r, env), axisOf(seg.horizontal), segLength(seg)));
}

const segmentsOf = (points) => points.slice(0, -1).map((p, i) => [p, points[i + 1], i]);
const crossesBox = (bx) => ([p, q]) => segmentIntersectsRect(p, q, bx, CLEAR);
const alongFrame = (f) => ([p, q]) => runsAlongFrame(p, q, f);
const segmentNote = (conn, text) => ([, , i]) => `${conn.id}: segment ${i} ${text}`;
const overNote = (conn, labelRect, rect, gap, text) => (labelRect && rectsOverlap(labelRect, rect, gap) ? [`${conn.id}: ${text}`] : []);
const isOtherBox = (conn) => ([id]) => id !== conn.from && id !== conn.to;

const boxNotes = (conn, segs, labelRect) => ([id, bx]) => [
  ...segs.filter(crossesBox(bx)).map(segmentNote(conn, `crosses ${id}`)),
  ...overNote(conn, labelRect, bx, -2, `label over ${id}`),
];

const frameNotes = (conn, segs, labelRect) => (f) => [
  ...segs.filter(alongFrame(f)).map(segmentNote(conn, `runs along boundary ${f.label}`)),
  ...overNote(conn, labelRect, f.title, 0, `label over the title of ${f.label}`),
];

function sideNotes(conn, c, points) {
  const n = points.length;
  const leaves = honoursSide(points[0], points[1], c.fromSide, true) ? [] : [`${conn.id}: first segment does not leave ${c.fromSide}`];
  const enters = honoursSide(points[n - 2], points[n - 1], c.toSide, false) ? [] : [`${conn.id}: last segment does not enter ${c.toSide}`];
  return [...leaves, ...enters];
}

function geometryNotes(d, points, labelRect, env) {
  const segs = segmentsOf(points);
  return [
    ...[...env.boxes].filter(isOtherBox(d.conn)).flatMap(boxNotes(d.conn, segs, labelRect)),
    ...env.frames.flatMap(frameNotes(d.conn, segs, labelRect)),
    ...sideNotes(d.conn, d.c, points),
  ];
}

const DRAWERS = { adjacent: drawAdjacent, straight: drawStraight };

function drawConnection(env, conn) {
  const r = env.routes.get(conn.id);
  const d = { conn, r, a: env.boxes.get(conn.from), c: { ...conn, fromSide: r.fromSide, toSide: r.toSide }, w: labelMaskW(conn.label) };
  const { points, labelRect } = (DRAWERS[r.kind] || drawVia)(d, env);
  env.placedLabels.push(labelRect);
  return { c: d.c, points, labelRect, notes: geometryNotes(d, points, labelRect, env) };
}

const rectCorner = (r) => [r.x + r.width, r.y + r.height];
const reach = (m, p) => [Math.max(m[0], p[0]), Math.max(m[1], p[1])];
const drawnCorners = (x) => [...x.points, rectCorner(x.labelRect)];

function viewBoxOf(rects, drawn) {
  const max = rects.map(rectCorner).reduce(reach, [0, 0]);
  const ext = drawn.flatMap(drawnCorners).reduce(reach, max);
  return ext[0] > max[0] || ext[1] > max[1] ? [Math.ceil(ext[0] + MARGIN), Math.ceil(ext[1] + MARGIN + LEGEND_H)] : null;
}

const componentAt = (cells, grid) => (n) => ({ ...n, row: cells.get(n.id).row, col: cells.get(n.id).col, size: [grid.cellW, CELL_H] });
const withoutGeometry = ({ points, labelRect, ...c }) => c;
const drawnConnection = (x) => withoutGeometry(x.c);
const notesOf = (x) => x.notes;
const geometryWarning = (n) => `architecture geometry: ${n}`;

function drawEnv(graph, cells, routing) {
  const grid = gridOf(graph, routing.nCols, routing.laneUse);
  const boxes = new Map(graph.nodes.map(boxEntry(grid, cells)));
  const spreadGroups = spreadGroupsOf(graph.connections, routing.routes, boxes);
  return { ...routing, grid, boxes, frames: graph.groups.map(frameFor(boxes)), spreadGroups, spread: spreadOf(spreadGroups, grid.cellW), placedLabels: [] };
}

function composeArchitecture(graph, cells, warnings) {
  const env = drawEnv(graph, cells, routeConnections(graph.connections, cells));
  const drawn = graph.connections.map((conn) => drawConnection(env, conn));
  const notes = uniq(drawn.flatMap(notesOf));
  warnings.push(...notes.map(geometryWarning));
  const viewBox = viewBoxOf([...env.boxes.values(), ...env.frames], drawn);
  return { layout: env.grid, components: graph.nodes.map(componentAt(cells, env.grid)), connections: drawn.map(drawnConnection), viewBox, notes };
}

const round1 = (v) => Math.round(v * 10) / 10;

function honoursSide(p, q, side, outward) {
  const dx = q[0] - p[0]; const dy = q[1] - p[1];
  const dir = outward ? 1 : -1;
  if (side === 'right') return Math.abs(dy) < 0.01 && dx * dir > 0;
  if (side === 'left') return Math.abs(dy) < 0.01 && dx * dir < 0;
  if (side === 'bottom') return Math.abs(dx) < 0.01 && dy * dir > 0;
  return Math.abs(dx) < 0.01 && dy * dir < 0;
}

function runsAlongFrame(p, q, f) {
  const horizontal = Math.abs(p[1] - q[1]) < 0.01;
  if (horizontal) {
    const overlap = Math.min(Math.max(p[0], q[0]), f.x + f.width) - Math.max(Math.min(p[0], q[0]), f.x);
    return overlap > 0.01 && (Math.abs(p[1] - f.y) < 0.01 || Math.abs(p[1] - (f.y + f.height)) < 0.01);
  }
  const overlap = Math.min(Math.max(p[1], q[1]), f.y + f.height) - Math.max(Math.min(p[1], q[1]), f.y);
  return overlap > 0.01 && (Math.abs(p[0] - f.x) < 0.01 || Math.abs(p[0] - (f.x + f.width)) < 0.01);
}

function placeLabel(first, axis, w, segLen, placed, boxes, frames) {
  const rectAt = (p) => ({ x: p[0] - w / 2, y: p[1] - 10, width: w, height: 14 });
  const bad = (rect) => [...boxes.values()].some((b) => rectsOverlap(rect, b, -2))
    || frames.some((f) => rectsOverlap(rect, f.title))
    || placed.some((l) => rectsOverlap(rect, l, 2));
  const reach = Math.max(0, (axis === 'h' ? segLen - w : segLen - 14) / 2);
  const steps = [0];
  for (let d = 16; d <= reach; d += 16) steps.push(d, -d);
  for (const d of steps) {
    const p = axis === 'h' ? [first[0] + d, first[1]] : [first[0], first[1] + d];
    if (!bad(rectAt(p))) return p;
  }
  return first;
}

export async function architectureSpec(workspace, warnings = []) {
  const graph = architectureGraph(workspace, warnings);
  const placement = await placeNodes(graph, warnings);
  if (placement.note) warnings.push(placement.note);
  const composed = composeArchitecture(graph, placement.cells, warnings);
  return {
    schema_version: 1,
    diagram_type: 'architecture',
    meta: {
      title: graph.title,
      subtitle: `generated by ddd from ${graph.stepCount} step${graph.stepCount === 1 ? '' : 's'}`,
      quality_profile: 'standard',
      ...(composed.viewBox ? { viewBox: composed.viewBox } : {}),
    },
    layout: composed.layout,
    components: composed.components,
    ...(graph.boundaries.length ? { boundaries: graph.boundaries } : {}),
    ...(composed.connections.length ? { connections: composed.connections } : {}),
  };
}

const SEQ_FIRST_Y = 185;
const SEQ_ROW = 44;
const SEQ_SIDE_MARGIN = 62;
const SEQ_BOX_MIN = 86;
const SEQ_BOX_MAX = 190;
const SEQ_LABEL_PX = 6.8;

function fitParticipantLabel(label) {
  const maxUnits = Math.floor((SEQ_BOX_MAX + 6) / SEQ_LABEL_PX);
  if (textUnits(label) <= maxUnits) return label;
  const chars = Array.from(label);
  let s = '';
  for (const ch of chars) { if (textUnits(s + ch) > maxUnits - 1) break; s += ch; }
  return `${s.trimEnd()}…`;
}

export function sequenceSpec(workspace, fid, warnings = []) {
  const sp = flowSpec(workspace, { id: `flow-${fid}` });
  const { actors, externals } = parties(workspace);
  const participants = sp.graph.nodes.map((n) => {
    const label = fitParticipantLabel(n.label);
    if (label !== n.label) warnings.push(`flow ${fid}: participant "${n.label}" abbreviated to "${label}" (blueprint's widest participant box is ${SEQ_BOX_MAX}px)`);
    return {
      id: blueprintId(n.id),
      type: n.kind === 'context' ? 'backend' : 'external',
      label,
      sublabel: n.kind === 'context' ? 'bounded context' : n.kind === 'actor' || actors.has(n.id) ? 'actor' : externals.has(n.id) ? 'external system' : 'external',
    };
  });
  const ids = new Set(participants.map((p) => p.id));
  const messages = [];
  sp.graph.edges.forEach((e) => {
    const from = blueprintId(e.from);
    const to = blueprintId(e.to);
    if (!ids.has(from) || !ids.has(to)) { warnings.push(`flow ${fid} step ${e.seq}: unknown participant; skipped`); return; }
    messages.push({
      id: blueprintId(e.id),
      from,
      to,
      y: SEQ_FIRST_Y + messages.length * SEQ_ROW,
      label: e.label,
      variant: SEQ_VARIANT[e.kind] || 'default',
    });
  });
  const units = Math.max(1, ...participants.map((p) => textUnits(p.label)));
  const boxW = Math.min(SEQ_BOX_MAX, Math.max(SEQ_BOX_MIN, Math.ceil(units * SEQ_LABEL_PX - 6)));
  const n = Math.max(1, participants.length);
  const width = Math.max(480, SEQ_SIDE_MARGIN * 2 + n * (boxW + 24));
  const flow = (workspace.steps.connect.flows || []).find((f) => f.id === fid) || {};
  return {
    schema_version: 1,
    diagram_type: 'sequence',
    meta: {
      title: `${flow.name || titleCase(fid)} (${fid})`,
      subtitle: `generated by ddd from ${messages.length} step${messages.length === 1 ? '' : 's'}`,
      quality_profile: 'standard',
      column_fit: 'spread',
      viewBox: [width, Math.max(480, SEQ_FIRST_Y + messages.length * SEQ_ROW + 60)],
    },
    participants,
    messages,
  };
}

export function validateWithBlueprint(spec, blueprint, file) {
  const type = spec.diagram_type;
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'code-blueprint-'));
  const input = path.join(tmp, path.basename(file));
  try {
    fs.writeFileSync(input, `${JSON.stringify(spec, null, 2)}\n`);
    const r = spawnSync(process.execPath, [blueprint.bin, 'validate', type, input, '--json'], { encoding: 'utf8', cwd: blueprint.home });
    let receipt = null;
    try { receipt = JSON.parse(r.stdout); } catch { receipt = null; }
    const diagnostics = receipt?.diagnostics || [];
    const ok = r.status === 0 && receipt?.ok === true;
    const messages = diagnostics.length ? diagnostics.map((d) => d.message || '') : String(receipt?.error || r.stderr || '').split('\n').map((l) => l.replace(/^- /, '')).filter(Boolean);
    return { ok, messages, receipt };
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
}

const LABEL_ON_COMPONENT = /^Label "(.+?)" overlaps component "(.+?)"/;
const TITLE_ON_LABEL = /^Boundary label "(.+?)" overlaps connection label "(.+?)"/;

export function repairWithBlueprint(spec, blueprint, file, warnings = []) {
  const degraded = [];
  if (spec.diagram_type !== 'architecture') return degraded;
  for (let round = 0; round < 8; round += 1) {
    const v = validateWithBlueprint(spec, blueprint, file);
    if (v.ok) break;
    let fixed = 0;
    for (const msg of v.messages) {
      const m = LABEL_ON_COMPONENT.exec(msg) || TITLE_ON_LABEL.exec(msg);
      if (!m) continue;
      const label = m === LABEL_ON_COMPONENT.exec(msg) ? m[1] : m[2];
      const conn = (spec.connections || []).find((c) => c.label === label);
      if (!conn) continue;
      delete conn.label; delete conn.labelAt; delete conn.labelDx; delete conn.labelDy;
      degraded.push({ id: conn.id, label, why: msg });
      warnings.push(`${path.basename(file)}: dropped the label "${label}" of connection ${conn.id} (blueprint: ${msg})`);
      fixed += 1;
    }
    if (!fixed) break;
  }
  return degraded;
}

export async function exportBlueprint(workspace, { outDir, blueprint = null } = {}) {
  const dir = path.resolve(outDir || path.join(workspace.dddDir, 'diagrams'));
  const warnings = [];
  const specs = [];
  if (workspace.steps.decompose || workspace.steps.organise) {
    specs.push({ file: 'final.architecture.json', spec: await architectureSpec(workspace, warnings) });
  } else {
    warnings.push('no 03-decompose/decompose.json: final.architecture.json not written');
  }
  const flows = flowsAvailable(workspace);
  if (flows.ok) {
    for (const id of [...flows.ids].sort()) {
      const fid = flowId(id);
      specs.push({ file: `final-${blueprintId(fid)}.sequence.json`, spec: sequenceSpec(workspace, fid, warnings) });
    }
  } else {
    warnings.push(`${flows.reason}: no sequence specs written`);
  }
  const degraded = new Map();
  for (const s of specs) {
    const problems = schemaProblems(s.spec);
    if (problems.length) {
      const e = new Error(`${path.join(dir, s.file)} does not validate against the blueprint ${s.spec.diagram_type} schema:\n  ${problems.join('\n  ')}`);
      e.exitCode = 1;
      throw e;
    }
    if (blueprint) {
      const d = repairWithBlueprint(s.spec, blueprint, s.file, warnings);
      if (d.length) degraded.set(path.join(dir, s.file), d);
    }
  }
  fs.mkdirSync(dir, { recursive: true });
  const written = [];
  for (const s of specs) {
    const file = path.join(dir, s.file);
    fs.writeFileSync(file, `${JSON.stringify(s.spec, null, 2)}\n`);
    written.push(file);
  }
  return { written, warnings, degraded };
}

export function findBlueprint(env = process.env, warn = (m) => process.stderr.write(`warning: ${m}\n`)) {
  if (env.BLUEPRINT_HOME) {
    const home = path.resolve(env.BLUEPRINT_HOME);
    const bin = path.join(home, 'bin', 'blueprint.mjs');
    if (fs.existsSync(bin)) return { home, bin };
    warn(`BLUEPRINT_HOME=${env.BLUEPRINT_HOME} has no bin/blueprint.mjs; using the plugin's own skill`);
  }
  const bin = path.join(BLUEPRINT_VENDORED, 'bin', 'blueprint.mjs');
  return fs.existsSync(bin) ? { home: BLUEPRINT_VENDORED, bin } : null;
}

function specType(file) {
  return file.endsWith('.sequence.json') ? 'sequence' : 'architecture';
}

function htmlFor(file) {
  return file.replace(/\.(architecture|sequence)\.json$/, '.html');
}

function parseReceipt(text) { try { return JSON.parse(text); } catch { return null; } }

function runDeliver(blueprint, file, quality) {
  const type = specType(file);
  const html = htmlFor(file);
  const args = [blueprint.bin, 'deliver', type, file, html, '--quality', quality, '--json'];
  const r = spawnSync(process.execPath, args, { encoding: 'utf8', cwd: blueprint.home });
  return { file, type, html, r, receipt: parseReceipt(r.stdout) };
}

const receiptErrors = (receipt) => receipt?.validation?.errors ?? receipt?.composition?.summary?.errors ?? null;
const dropLabel = (d) => `${d.id}: "${d.label}"`;
const dropNote = (drops) => (drops.length ? `  labels dropped ${drops.length} (${drops.map(dropLabel).join('; ')})` : '');
const delivered = (run) => run.r.status === 0 && Boolean(run.receipt) && run.receipt.ok !== false;

function deliveredLine(run, drops) {
  const { receipt } = run;
  return `${receipt.output || run.html}  sha256 ${receipt.artifact?.sha256 || '-'}  errors ${receiptErrors(receipt) ?? 0}${dropNote(drops)}\n`;
}

const each = (v) => [...(v || [])];
const diagnosticLine = (d) => `[${d.code || 'error'}] ${(d.message || JSON.stringify(d)).split('\n')[0]}`;
const issueLine = (issue) => `${issue.severity || 'error'}: ${issue.subject || ''} ${issue.message || JSON.stringify(issue)}`;
const isFailedCheck = (c) => c.ok === false;
const checkLine = (c) => `check ${c.name}: ${(c.details || []).join('; ')}`;
const errorText = (e) => String(typeof e === 'string' ? e : JSON.stringify(e));
const errorLines = (receipt) => (receipt.error ? errorText(receipt.error).split('\n').filter(Boolean) : []);

function fallbackLines(receipt) {
  const errs = errorLines(receipt);
  return errs.length ? errs : [JSON.stringify(receipt)];
}

function receiptLines(receipt) {
  const lines = [
    ...each(receipt.diagnostics).map(diagnosticLine),
    ...each(receipt.composition?.issues).map(issueLine),
    ...each(receipt.checks).filter(isFailedCheck).map(checkLine),
  ];
  return lines.length ? lines : fallbackLines(receipt);
}

const outputLines = (text) => (text ? text.trim().split('\n') : []);
const failureLines = (run) => (run.receipt ? receiptLines(run.receipt) : [...outputLines(run.r.stdout), ...outputLines(run.r.stderr)]);
const indentLine = (l) => `  ${l}\n`;
const receiptOf = (run, ok) => ({ file: run.file, html: run.html, receipt: run.receipt, ok });

function reportFailure(run, log) {
  log(`blueprint deliver ${run.type} ${run.file} failed (exit ${run.r.status}); previous ${run.html} left untouched\n`);
  failureLines(run).map(indentLine).forEach((l) => log(l));
  return receiptOf(run, false);
}

function reportDelivered(run, opts) {
  opts.log(deliveredLine(run, opts.degraded.get(run.file) || []));
  return receiptOf(run, true);
}

const reportRun = (run, opts) => (delivered(run) ? reportDelivered(run, opts) : reportFailure(run, opts.log));
const deliverOne = (opts) => (file) => reportRun(runDeliver(opts.blueprint, file, opts.quality), opts);

const writeOut = (s) => process.stdout.write(s);
const isFailedReceipt = (r) => !r.ok;

export function deliver(written, { blueprint, quality = 'standard', log = writeOut, degraded = new Map() } = {}) {
  const receipts = written.map(deliverOne({ blueprint, quality, log, degraded }));
  return { receipts, failed: receipts.filter(isFailedReceipt).length };
}

const USAGE = 'usage: ddd export blueprint <ddd-dir> [--out DIR] [--deliver] [--quality standard|showcase]\n';

export function parseArgs(argv) {
  const a = { dir: null, out: null, deliver: false, quality: 'standard', help: false };
  for (let i = 0; i < argv.length; i += 1) {
    const x = argv[i];
    if (x === '-h' || x === '--help') { a.help = true; continue; }
    if (x === '--deliver') { a.deliver = true; continue; }
    if (x === '--out' || x === '-o') { a.out = argv[++i]; if (a.out === undefined) throw usage('--out needs a directory'); continue; }
    if (x.startsWith('--out=')) { a.out = x.slice(6); continue; }
    if (x === '--quality') { a.quality = argv[++i]; continue; }
    if (x.startsWith('--quality=')) { a.quality = x.slice(10); continue; }
    if (x.startsWith('-')) throw usage(`unknown option ${x}`);
    if (a.dir) throw usage('one <ddd-dir> only');
    a.dir = x;
  }
  if (!a.help && !a.dir) throw usage('a <ddd-dir> is required');
  if (!QUALITIES.has(a.quality)) throw usage(`--quality must be standard or showcase, not ${a.quality}`);
  return a;
}

function usage(msg) {
  const e = new Error(msg);
  e.usage = true;
  return e;
}

export async function main(argv, ctx = {}) {
  const out = (s) => process.stdout.write(s);
  const err = (s) => process.stderr.write(s);
  let a;
  try {
    a = parseArgs(argv);
  } catch (e) {
    if (!e.usage) throw e;
    err(`${USAGE}ddd export blueprint: error: ${e.message}\n`);
    return 2;
  }
  if (a.help) { out(USAGE); return 0; }
  const dddDir = path.resolve(a.dir);
  if (!fs.existsSync(path.join(dddDir, 'manifest.json'))) {
    err(`ddd export blueprint: ${a.dir} has no manifest.json\n`);
    return 2;
  }
  const blueprint = findBlueprint(process.env, (m) => err(`warning: ${m}\n`));
  if (!blueprint) { err(`${SKILL_MISSING}\n`); return 1; }
  const workspace = loadWorkspace(dddDir);
  let result;
  try {
    result = await exportBlueprint(workspace, { outDir: a.out, blueprint });
  } catch (e) {
    if (e.exitCode === 1) { err(`ddd export blueprint: ${e.message}\n`); return 1; }
    throw e;
  }
  for (const f of result.written) out(`wrote ${f}\n`);
  for (const w of result.warnings) err(`warning: ${w}\n`);
  if (!result.written.length) { err('ddd export blueprint: nothing to export\n'); return 1; }
  if (!a.deliver) return 0;
  const d = deliver(result.written, { blueprint, quality: a.quality, log: out, degraded: result.degraded });
  return d.failed ? 1 : 0;
}
