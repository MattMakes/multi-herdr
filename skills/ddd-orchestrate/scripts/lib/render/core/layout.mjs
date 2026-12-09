import fs from 'node:fs';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';
import { gunzipSync } from 'node:zlib';
import { textWidth, widthFor } from './textfit.mjs';
import { autoGrid } from './grid.mjs';
import { routeEdges, crossesUnrelatedNode, connectionPath, placeLabels, rectsOverlap } from './route.mjs';

export const GRID_UNIT = 8;

export const NODE_MIN_W = 144;
export const NODE_H = 64;
export const GROUP_PAD = { top: 40, left: 16, right: 16, bottom: 16 };

export const SPACING = {
  compact: { nodeNode: 24, betweenLayers: 48, edgeNode: 16, edgeEdge: 12, component: 32, margin: 16 },
  comfortable: { nodeNode: 32, betweenLayers: 72, edgeNode: 24, edgeEdge: 16, component: 48, margin: 24 },
  airy: { nodeNode: 48, betweenLayers: 104, edgeNode: 32, edgeEdge: 24, component: 64, margin: 32 },
};

const LABEL_FONT = 13;
const EDGE_LABEL_FONT = 10;

const byId = (a, b) => (a.id < b.id ? -1 : a.id > b.id ? 1 : 0);
const snap = (v) => Math.round(v / GRID_UNIT) * GRID_UNIT;
const snapUp = (v) => Math.ceil(v / GRID_UNIT) * GRID_UNIT;
const r1 = (v) => Math.round(v * 10) / 10;

let elkModule;
let elkError = '';

const ELK_BUNDLE = '../../../vendor/elkjs/elk.bundled.js.gz';

function loadGzippedCommonJs(file, require) {
  const source = gunzipSync(fs.readFileSync(file)).toString('utf8');
  const mod = { exports: {} };
  new Function('module', 'exports', 'require', source)(mod, mod.exports, require);
  return mod.exports;
}

function loadElk() {
  if (elkModule !== undefined) return elkModule;
  try {
    const require = createRequire(import.meta.url);
    const ELK = loadGzippedCommonJs(fileURLToPath(new URL(ELK_BUNDLE, import.meta.url)), require);
    elkModule = typeof ELK === 'function' ? ELK : (ELK && typeof ELK.default === 'function' ? ELK.default : null);
    if (!elkModule) elkError = 'vendor/elkjs/elk.bundled.js.gz did not export a constructor';
  } catch (error) {
    elkModule = null;
    elkError = error && error.message ? error.message : String(error);
  }
  return elkModule;
}

export function elkAvailable({ env = process.env } = {}) {
  if (String(env.DDD_NO_ELK || '') === '1') return false;
  return Boolean(loadElk());
}

export function nodeSize(node) {
  const label = String(node.label ?? node.id ?? '');
  const sub = node.sublabel === undefined || node.sublabel === null ? '' : String(node.sublabel);
  const w = node.w ?? Math.max(NODE_MIN_W, widthFor(label, LABEL_FONT) + 32, sub ? widthFor(sub, 10) + 32 : 0);
  const h = node.h ?? NODE_H;
  return { w: snapUp(Math.min(w, 320)), h: snapUp(h) };
}

function normalise(graph) {
  const nodes = [...(graph.nodes || [])].filter((n) => n && n.id !== undefined).map((n) => ({ ...n, id: String(n.id) })).sort(byId);
  const known = new Set(nodes.map((n) => n.id));
  const groups = [...(graph.groups || [])].filter((g) => g && g.id !== undefined)
    .map((g) => ({ ...g, id: String(g.id), members: [...new Set((g.members || []).map(String).filter((m) => known.has(m)))].sort() }))
    .sort(byId);
  const groupOf = new Map();
  for (const g of groups) for (const m of g.members) if (!groupOf.has(m)) groupOf.set(m, g.id);
  for (const n of nodes) {
    if (n.group !== undefined && n.group !== null && !groupOf.has(n.id)) {
      const g = groups.find((x) => x.id === String(n.group));
      if (g) { g.members.push(n.id); g.members.sort(); groupOf.set(n.id, g.id); }
    }
  }
  const edges = [...(graph.edges || [])]
    .map((e, i) => (e ? { ...e, from: String(e.from), to: String(e.to), id: String(e.id ?? `${e.from}->${e.to}#${i}`) } : null))
    .filter((e) => e && known.has(e.from) && known.has(e.to))
    .sort(byId);
  return { nodes, edges, groups, groupOf };
}

function elkOptions(direction, sp) {
  return {
    'elk.algorithm': 'layered',
    'elk.direction': direction,
    'elk.edgeRouting': 'ORTHOGONAL',
    'elk.hierarchyHandling': 'INCLUDE_CHILDREN',
    'elk.randomSeed': '1',
    'elk.layered.thoroughness': '7',
    'elk.layered.cycleBreaking.strategy': 'GREEDY',
    'elk.layered.layering.strategy': 'NETWORK_SIMPLEX',
    'elk.layered.crossingMinimization.strategy': 'LAYER_SWEEP',
    'elk.layered.nodePlacement.strategy': 'BRANDES_KOEPF',
    'elk.layered.nodePlacement.bk.fixedAlignment': 'NONE',
    'elk.layered.mergeEdges': 'false',
    'elk.layered.unnecessaryBendpoints': 'false',
    'elk.separateConnectedComponents': 'true',
    'elk.edgeLabels.placement': 'CENTER',
    'elk.spacing.nodeNode': String(sp.nodeNode),
    'elk.layered.spacing.nodeNodeBetweenLayers': String(sp.betweenLayers),
    'elk.spacing.edgeNode': String(sp.edgeNode),
    'elk.layered.spacing.edgeNodeBetweenLayers': String(sp.edgeNode),
    'elk.spacing.edgeEdge': String(sp.edgeEdge),
    'elk.layered.spacing.edgeEdgeBetweenLayers': String(sp.edgeEdge),
    'elk.spacing.edgeLabel': '6',
    'elk.spacing.componentComponent': String(sp.component),
    'elk.padding': `[top=${sp.margin},left=${sp.margin},bottom=${sp.margin},right=${sp.margin}]`,
  };
}

function elkGraph(norm, direction, sp) {
  const { nodes, edges, groups, groupOf } = norm;
  const child = (n) => { const s = nodeSize(n); return { id: n.id, width: s.w, height: s.h }; };
  const children = [];
  for (const g of groups) {
    const titleW = snapUp(textWidth(g.label ?? g.id, 11) + 48);
    children.push({
      id: g.id,
      layoutOptions: {
        'elk.padding': `[top=${GROUP_PAD.top},left=${GROUP_PAD.left},bottom=${GROUP_PAD.bottom},right=${GROUP_PAD.right}]`,
        'elk.nodeSize.constraints': 'MINIMUM_SIZE',
        'elk.nodeSize.minimum': `(${titleW},${NODE_H + GROUP_PAD.top + GROUP_PAD.bottom})`,
        'elk.spacing.nodeNode': String(sp.nodeNode),
        'elk.layered.spacing.nodeNodeBetweenLayers': String(sp.betweenLayers),
      },
      children: nodes.filter((n) => groupOf.get(n.id) === g.id).map(child),
    });
  }
  for (const n of nodes) if (!groupOf.has(n.id)) children.push(child(n));
  children.sort(byId);
  return {
    id: 'root',
    layoutOptions: elkOptions(direction, sp),
    children,
    edges: edges.map((e) => ({
      id: e.id,
      sources: [e.from],
      targets: [e.to],
      ...(e.label ? { labels: [{ text: String(e.label), width: Math.ceil(textWidth(String(e.label), EDGE_LABEL_FONT) + 8), height: EDGE_LABEL_FONT + 5, layoutOptions: { 'elk.edgeLabels.inline': 'true' } }] } : {}),
    })),
  };
}

// Absolute top-left of every node and container; ELK reports children
// relative to their parent and edges relative to `container`.
function absolutePositions(root) {
  const abs = new Map([['root', { x: 0, y: 0 }]]);
  const walk = (node, ox, oy) => {
    for (const c of node.children || []) {
      const x = ox + (c.x || 0);
      const y = oy + (c.y || 0);
      abs.set(c.id, { x, y, w: c.width || 0, h: c.height || 0, hasChildren: Boolean(c.children && c.children.length) });
      walk(c, x, y);
    }
  };
  walk(root, 0, 0);
  return abs;
}

function collectEdges(root, abs) {
  const out = new Map();
  const walk = (node) => {
    for (const e of node.edges || []) {
      const off = abs.get(e.container || 'root') || { x: 0, y: 0 };
      const points = [];
      for (const s of e.sections || []) {
        const pts = [s.startPoint, ...(s.bendPoints || []), s.endPoint];
        for (const p of pts) points.push({ x: p.x + off.x, y: p.y + off.y });
      }
      let labelAt = null;
      const l = e.labels && e.labels[0];
      if (l && Number.isFinite(l.x) && Number.isFinite(l.y)) labelAt = { x: l.x + off.x + (l.width || 0) / 2, y: l.y + off.y + (l.height || 0) / 2 };
      out.set(e.id, { points, labelAt, from: e.sources[0], to: e.targets[0] });
    }
    for (const c of node.children || []) walk(c);
  };
  walk(root);
  return out;
}

function snapNodes(norm, abs) {
  const nodes = new Map();
  const delta = new Map();
  for (const n of norm.nodes) addSnappedNode(n.id, abs.get(n.id), nodes, delta);
  return { nodes, delta };
}

function addSnappedNode(id, p, nodes, delta) {
  const x = snap(p.x);
  const y = snap(p.y);
  delta.set(id, { dx: x - p.x, dy: y - p.y });
  nodes.set(id, { x, y, w: p.w, h: p.h });
}

function movePoint(p, offset) {
  p.x += offset.dx;
  p.y += offset.dy;
}

function edgeAxis(p, q) {
  return Math.abs(p.y - q.y) < 0.01 ? 'y' : 'x';
}

function moveEnd(p, q, offset) {
  const axis = edgeAxis(p, q);
  movePoint(p, offset);
  q[axis] += axis === 'y' ? offset.dy : offset.dx;
}

function snapStraightEdge([a, b], fromDelta, toDelta) {
  const axis = edgeAxis(a, b);
  movePoint(a, fromDelta);
  movePoint(b, toDelta);
  a[axis] = b[axis] = (a[axis] + b[axis]) / 2;
}

function adjustEndpoints(points, fromDelta, toDelta) {
  const last = points.length - 1;
  if (last === 1) return snapStraightEdge(points, fromDelta, toDelta);
  moveEnd(points[0], points[1], fromDelta);
  moveEnd(points[last], points[last - 1], toDelta);
}

function roundPoint(p) {
  return { x: r1(p.x), y: r1(p.y) };
}

function snapEdge(raw, fromDelta, toDelta) {
  const pts = raw.points.map((p) => ({ ...p }));
  adjustEndpoints(pts, fromDelta, toDelta);
  const points = dedupe(pts.map(roundPoint));
  return { points, labelAt: raw.labelAt ? roundPoint(raw.labelAt) : midpoint(points) };
}

function snapEdgeEntry(rawEdges, delta, edge) {
  const raw = rawEdges.get(edge.id);
  const result = raw && raw.points.length >= 2
    ? snapEdge(raw, delta.get(edge.from), delta.get(edge.to))
    : { points: [], labelAt: null };
  return [edge.id, result];
}

function snapEmptyGroup(p) {
  return { x: snap(p.x), y: snap(p.y), w: snapUp(p.w), h: snapUp(p.h) };
}

function boxStart(axis, box) {
  return box[axis];
}

function boxEnd(axis, span, box) {
  return box[axis] + box[span];
}

function snappedGroupStart(p, members, axis, pad) {
  const start = Math.min(...members.map(boxStart.bind(undefined, axis)));
  return Math.min(snap(p[axis]), snap(start - pad));
}

function snappedGroupEnd(p, members, axis, span, pad) {
  const end = Math.max(...members.map(boxEnd.bind(undefined, axis, span)));
  return Math.max(snapUp(boxEnd(axis, span, p)), snapUp(end + pad));
}

function snapGroupBounds(p, members) {
  const x = snappedGroupStart(p, members, 'x', GROUP_PAD.left);
  const y = snappedGroupStart(p, members, 'y', GROUP_PAD.top);
  const right = snappedGroupEnd(p, members, 'x', 'w', GROUP_PAD.right);
  const bottom = snappedGroupEnd(p, members, 'y', 'h', GROUP_PAD.bottom);
  return { x, y, w: right - x, h: bottom - y };
}

function snapGroupEntry(abs, nodes, g) {
  const members = g.members.map(nodes.get.bind(nodes)).filter(Boolean);
  const p = abs.get(g.id);
  return [g.id, members.length ? snapGroupBounds(p, members) : snapEmptyGroup(p)];
}

function snapAll(norm, abs, rawEdges) {
  const { nodes, delta } = snapNodes(norm, abs);
  const edges = new Map(norm.edges.map(snapEdgeEntry.bind(undefined, rawEdges, delta)));
  const groups = new Map(norm.groups.map(snapGroupEntry.bind(undefined, abs, nodes)));
  return { nodes, edges, groups };
}

function dedupe(points) {
  const out = [];
  for (const p of points) {
    const last = out[out.length - 1];
    if (last && Math.abs(last.x - p.x) < 0.05 && Math.abs(last.y - p.y) < 0.05) continue;
    out.push(p);
  }
  return out;
}

function midpoint(points) {
  if (!points.length) return null;
  let best = null;
  for (let i = 0; i < points.length - 1; i += 1) {
    const a = points[i]; const b = points[i + 1];
    const horizontal = Math.abs(a.y - b.y) < 0.01;
    const len = Math.hypot(b.x - a.x, b.y - a.y) * (horizontal ? 1.5 : 1);
    if (!best || len > best.len) best = { len, at: { x: r1((a.x + b.x) / 2), y: r1((a.y + b.y) / 2) } };
  }
  return best ? best.at : { ...points[0] };
}

function extent(norm, nodes, groups, edges, margin) {
  let maxX = 0; let maxY = 0;
  for (const b of [...nodes.values(), ...groups.values()]) { maxX = Math.max(maxX, b.x + b.w); maxY = Math.max(maxY, b.y + b.h); }
  for (const e of norm.edges) {
    const laid = edges.get(e.id);
    if (!laid) continue;
    for (const p of laid.points) { maxX = Math.max(maxX, p.x); maxY = Math.max(maxY, p.y); }
    if (laid.labelAt && e.label) {
      maxX = Math.max(maxX, laid.labelAt.x + textWidth(String(e.label), EDGE_LABEL_FONT) / 2 + 4);
      maxY = Math.max(maxY, laid.labelAt.y + EDGE_LABEL_FONT);
    }
  }
  return { width: snapUp(maxX + margin), height: snapUp(maxY + margin) };
}

function crossingWarnings(norm, nodes, edges) {
  const boxes = new Map();
  for (const [id, b] of nodes) boxes.set(id, { id, x: b.x, y: b.y, width: b.w, height: b.h });
  const warnings = [];
  for (const e of norm.edges) {
    const laid = edges.get(e.id);
    if (!laid || laid.points.length < 2) { warnings.push(`edge ${e.id} has no route`); continue; }
    const hit = crossesUnrelatedNode(laid.points.map((p) => [p.x, p.y]), boxes, [e.from, e.to], { gap: 0 });
    if (hit) warnings.push(`edge ${e.id} crosses node ${hit.id}`);
  }
  return warnings;
}

async function layoutWithElk(ELK, norm, direction, sp) {
  const elk = new ELK();
  const root = await elk.layout(elkGraph(norm, direction, sp));
  const abs = absolutePositions(root);
  const rawEdges = collectEdges(root, abs);
  const { nodes, edges, groups } = snapAll(norm, abs, rawEdges);
  const { width, height } = extent(norm, nodes, groups, edges, sp.margin);
  return { engine: 'elk', nodes, edges, groups, width, height, warnings: crossingWarnings(norm, nodes, edges) };
}

function layoutWithGrid(norm, direction, sp, why) {
  const sizes = new Map(norm.nodes.map((n) => [n.id, nodeSize(n)]));
  const cellW = Math.max(NODE_MIN_W, ...[...sizes.values()].map((s) => s.w));
  const cellH = Math.max(NODE_H, ...[...sizes.values()].map((s) => s.h));
  const clustered = [...norm.nodes].sort((a, b) => {
    const ga = norm.groupOf.get(a.id) || '~'; const gb = norm.groupOf.get(b.id) || '~';
    return ga < gb ? -1 : ga > gb ? 1 : byId(a, b);
  });
  const cells = autoGrid(clustered, norm.edges);
  const nodes = new Map();
  const boxes = new Map();
  for (const n of norm.nodes) {
    const cell = cells.get(n.id);
    const { w, h } = sizes.get(n.id);
    let px; let py;
    if (direction === 'DOWN') {
      px = sp.margin + cell.col * (cellW + sp.nodeNode);
      py = sp.margin + GROUP_PAD.top + cell.row * (cellH + sp.betweenLayers);
    } else {
      px = sp.margin + cell.row * (cellW + sp.betweenLayers);
      py = sp.margin + GROUP_PAD.top + cell.col * (cellH + sp.nodeNode);
    }
    const box = { x: snap(px), y: snap(py), w, h };
    nodes.set(n.id, box);
    boxes.set(n.id, { id: n.id, x: box.x, y: box.y, width: w, height: h, cx: box.x + w / 2, cy: box.y + h / 2 });
  }
  const routed = routeEdges(norm.edges, boxes);
  const edges = new Map();
  norm.edges.forEach((e, i) => {
    const rt = routed[i];
    if (!rt) { edges.set(e.id, { points: [], labelAt: null }); return; }
    const points = rt.points.map(([x, y]) => ({ x, y }));
    const at = Array.isArray(rt.labelAt) ? rt.labelAt : null;
    edges.set(e.id, { points, labelAt: at ? { x: at[0], y: at[1] + 4 } : midpoint(points) });
  });
  const groups = groupFrames(norm, nodes);
  const { width, height } = extent(norm, nodes, groups, edges, sp.margin);
  const warnings = [`elk unavailable (${why}); used grid fallback: groups are bounding boxes and may enclose non-members`];
  return { engine: 'grid', nodes, edges, groups, width, height, warnings: warnings.concat(crossingWarnings(norm, nodes, edges)) };
}

function readPrevious(previous) {
  if (!previous) return null;
  const src = typeof previous === 'string' ? JSON.parse(previous) : previous;
  const toMap = (v) => (v instanceof Map ? new Map(v) : new Map(Object.entries(v || {})));
  const nodes = toMap(src.nodes);
  if (!nodes.size) return null;
  return { nodes, edges: toMap(src.edges), groups: toMap(src.groups) };
}

function toBox(id, b) {
  return { id, x: b.x, y: b.y, width: b.w, height: b.h, cx: b.x + b.w / 2, cy: b.y + b.h / 2 };
}

function groupFrames(norm, nodes) {
  const groups = new Map();
  for (const g of norm.groups) {
    const members = g.members.map((m) => nodes.get(m)).filter(Boolean);
    if (!members.length) continue;
    const x = snap(Math.min(...members.map((m) => m.x)) - GROUP_PAD.left);
    const y = snap(Math.min(...members.map((m) => m.y)) - GROUP_PAD.top);
    groups.set(g.id, { x, y, w: snapUp(Math.max(...members.map((m) => m.x + m.w)) + GROUP_PAD.right) - x, h: snapUp(Math.max(...members.map((m) => m.y + m.h)) + GROUP_PAD.bottom) - y });
  }
  return groups;
}

function connectsPlacedNode(id, nodes, edge) {
  return (edge.from === id && nodes.has(edge.to)) || (edge.to === id && nodes.has(edge.from));
}

function placementNeighbour(id, norm, nodes) {
  const edge = norm.edges.find(connectsPlacedNode.bind(undefined, id, nodes));
  return edge ? adjacentPlacement(id, nodes, edge) : null;
}

function adjacentPlacement(id, nodes, edge) {
  const before = edge.from === id && nodes.has(edge.to);
  return { box: nodes.get(before ? edge.to : edge.from), before };
}

function occupiedPlacementBox(b) {
  return { x: b.x, y: b.y, width: b.w, height: b.h };
}

function neighbourCoordinate(start, span, size, before, sp) {
  const after = start + span + sp.betweenLayers;
  const candidate = before ? start - sp.betweenLayers - size : after;
  return candidate < sp.margin ? after : candidate;
}

function neighbourStart(neighbour, size, horizontal, sp) {
  const { box, before } = neighbour;
  return horizontal
    ? { x: snap(neighbourCoordinate(box.x, box.w, size.w, before, sp)), y: snap(box.y) }
    : { x: snap(box.x), y: snap(neighbourCoordinate(box.y, box.h, size.h, before, sp)) };
}

function placementCandidate(origin, horizontal, step) {
  const shift = Math.ceil(step / 2) * GRID_UNIT * (step % 2 ? 1 : -1);
  return horizontal ? { x: origin.x, y: origin.y + shift } : { x: origin.x + shift, y: origin.y };
}

function availablePlacement(size, occupied, sp, at) {
  const box = { ...at, width: size.w, height: size.h };
  return at.x >= sp.margin && at.y >= sp.margin
    && !occupied.some(overlapsPlacement.bind(undefined, box, sp.nodeNode));
}

function overlapsPlacement(box, gap, occupied) {
  return rectsOverlap(box, occupied, gap);
}

function placementNear(origin, horizontal, free) {
  const search = tryPlacement.bind(undefined, origin, horizontal, free);
  let at = null;
  for (let step = 0; step < 400 && !at; step += 1) at = search(step);
  return at;
}

function tryPlacement(origin, horizontal, free, step) {
  const at = placementCandidate(origin, horizontal, step);
  return free(at) ? at : null;
}

function placementExtent(occupied, axis, span, sp) {
  return snapUp(Math.max(sp.margin, ...occupied.map(boxEnd.bind(undefined, axis, span))) + sp.nodeNode);
}

function placementBeyond(occupied, horizontal, sp) {
  return horizontal
    ? { x: sp.margin, y: placementExtent(occupied, 'y', 'height', sp) }
    : { x: placementExtent(occupied, 'x', 'width', sp), y: sp.margin };
}

function placeNew(id, size, norm, nodes, direction, sp) {
  return placeNearOrBeyond(placementNeighbour(id, norm, nodes), size, nodes, direction !== 'DOWN', sp);
}

function placeNearOrBeyond(neighbour, size, nodes, horizontal, sp) {
  const occupied = Array.from(nodes.values(), occupiedPlacementBox);
  return nearestPlacement(neighbour, size, occupied, horizontal, sp) || placementBeyond(occupied, horizontal, sp);
}

function nearestPlacement(neighbour, size, occupied, horizontal, sp) {
  const free = availablePlacement.bind(undefined, size, occupied, sp);
  return neighbour ? placementNear(neighbourStart(neighbour, size, horizontal, sp), horizontal, free) : null;
}

function retainIncrementalNode(state, previous, node) {
  const prior = previous.get(node.id);
  const size = nodeSize(node);
  const valid = prior && Number.isFinite(prior.x) && Number.isFinite(prior.y);
  valid && rememberNodePosition(state, node.id, prior, size);
}

function rememberNodePosition(state, id, prior, size) {
  state.nodes.set(id, { x: prior.x, y: prior.y, w: size.w, h: size.h });
  (prior.w !== size.w || prior.h !== size.h) && state.changed.add(id);
  state.kept.push(id);
}

function placeIncrementalNode(state, norm, direction, sp, node) {
  state.nodes.has(node.id) || addMissingNode(state, norm, direction, sp, node);
}

function addMissingNode(state, norm, direction, sp, node) {
  const size = nodeSize(node);
  recordAddedNode(state, node.id, size, placeNew(node.id, size, norm, state.nodes, direction, sp));
}

function recordAddedNode(state, id, size, at) {
  state.nodes.set(id, { ...at, w: size.w, h: size.h });
  state.changed.add(id);
  state.added.push(id);
}

function incrementalNodes(norm, previous, direction, sp) {
  const state = { nodes: new Map(), changed: new Set(), kept: [], added: [] };
  norm.nodes.forEach(retainIncrementalNode.bind(undefined, state, previous));
  norm.nodes.forEach(placeIncrementalNode.bind(undefined, state, norm, direction, sp));
  return state;
}

function previousEdgeUsable(previous, edge, changed) {
  return previous?.points?.length >= 2 && !changed.has(edge.from) && !changed.has(edge.to);
}

function incrementalLabelBox(label, at) {
  const width = textWidth(String(label), EDGE_LABEL_FONT) + 8;
  return { x: at.x - width / 2, y: at.y - EDGE_LABEL_FONT / 2, width, height: EDGE_LABEL_FONT + 5 };
}

function copyLayoutPoint(q) {
  return { x: q.x, y: q.y };
}

function keepIncrementalEdge(routes, edge, previous) {
  const labelAt = previous.labelAt ? copyLayoutPoint(previous.labelAt) : midpoint(previous.points);
  routes.edges.set(edge.id, { points: previous.points.map(copyLayoutPoint), labelAt });
  edge.label && labelAt && routes.labels.push(incrementalLabelBox(edge.label, labelAt));
}

function selectIncrementalEdge(routes, previousEdges, changed, edge) {
  const previous = previousEdges.get(edge.id);
  return previousEdgeUsable(previous, edge, changed)
    ? keepIncrementalEdge(routes, edge, previous)
    : routes.rerouted.push(edge);
}

function routeIncrementalEdge(boxes, edge) {
  return connectionPath(boxes.get(edge.from), boxes.get(edge.to), { obstacles: boxes });
}

function routePoint([x, y]) {
  return { x, y };
}

function keepReroutedEdge(placed, routes, edge, index) {
  const route = placed[index];
  const points = route.points.map(routePoint);
  const labelAt = route.labelAt ? { x: route.labelAt[0], y: route.labelAt[1] + 4 } : midpoint(points);
  routes.edges.set(edge.id, { points, labelAt });
}

function boxEntry([id, box]) {
  return [id, toBox(id, box)];
}

function rerouteIncrementalEdges(nodes, routes) {
  const boxes = new Map(Array.from(nodes, boxEntry));
  const placed = routes.rerouted.map(routeIncrementalEdge.bind(undefined, boxes));
  placeLabels(placed, routes.rerouted, boxes, { fontSize: EDGE_LABEL_FONT, labelObstacles: routes.labels });
  routes.rerouted.forEach(keepReroutedEdge.bind(undefined, placed, routes));
}

function incrementalEdges(norm, previous, state) {
  const routes = { edges: new Map(), rerouted: [], labels: [] };
  norm.edges.forEach(selectIncrementalEdge.bind(undefined, routes, previous, state.changed));
  rerouteIncrementalEdges(state.nodes, routes);
  return routes;
}

function checkGroupMember(warnings, group, frame, box, id) {
  const overlaps = !group.members.includes(id) && rectsOverlap(frame, occupiedPlacementBox(box));
  overlaps && warnings.push(`group ${group.id} now encloses non-member ${id}; a fresh layout (no previous) will untangle it`);
}

function warnEnclosedNodes(groups, nodes, warnings, group) {
  const frame = groups.get(group.id);
  frame && nodes.forEach(checkGroupMember.bind(undefined, warnings, group, occupiedPlacementBox(frame)));
}

function incrementalSummary(state, routes) {
  const added = state.added.length ? ` (${state.added.join(', ')})` : '';
  return `incremental: placed ${state.added.length} new node(s)${added}, kept ${state.kept.length}, rerouted ${routes.rerouted.length} edge(s)`;
}

function incrementalWarnings(norm, state, routes, groups) {
  const warnings = [];
  norm.groups.forEach(warnEnclosedNodes.bind(undefined, groups, state.nodes, warnings));
  (state.added.length || routes.rerouted.length) && warnings.push(incrementalSummary(state, routes));
  return warnings.concat(crossingWarnings(norm, state.nodes, routes.edges));
}

function layoutIncremental(norm, prev, direction, sp) {
  const state = incrementalNodes(norm, prev.nodes, direction, sp);
  const routes = incrementalEdges(norm, prev.edges, state);
  return finishIncrementalLayout(norm, state, routes, sp.margin);
}

function finishIncrementalLayout(norm, state, routes, margin) {
  const groups = groupFrames(norm, state.nodes);
  const size = extent(norm, state.nodes, groups, routes.edges, margin);
  const warnings = incrementalWarnings(norm, state, routes, groups);
  return { engine: 'elk+incremental', nodes: state.nodes, edges: routes.edges, groups, ...size, warnings };
}

function layoutSpacing(spacing = 'comfortable') {
  return typeof spacing === 'object' && spacing ? { ...SPACING.comfortable, ...spacing } : SPACING[spacing] || SPACING.comfortable;
}

function emptyLayout(margin) {
  const size = snapUp(margin * 2);
  return { engine: 'none', nodes: new Map(), edges: new Map(), groups: new Map(), width: size, height: size, warnings: [] };
}

function usablePrevious(previous) {
  let memory;
  try {
    memory = readPrevious(previous);
  } catch {
    memory = null;
  }
  return memory;
}

function layoutErrorMessage(error) {
  return error && error.message ? error.message : error;
}

function tryIncremental(norm, dir, sp, previous) {
  const memory = usablePrevious(previous);
  return memory && norm.nodes.some((n) => memory.nodes.has(n.id))
    ? incrementalAttempt(norm, memory, dir, sp)
    : { previous };
}

function incrementalAttempt(norm, memory, dir, sp) {
  let result;
  try {
    result = { laid: layoutIncremental(norm, memory, dir, sp) };
  } catch (error) {
    result = { previous: `incremental layout failed: ${layoutErrorMessage(error)}` };
  }
  return result;
}

function gridReason({ engine = 'auto', env = process.env }) {
  return engine === 'grid' ? 'engine: grid requested' : elkDisabledReason(env);
}

function elkDisabledReason(env) {
  const disabled = String(env.DDD_NO_ELK || '') === '1';
  return disabled ? 'DDD_NO_ELK=1' : loadElk() ? '' : elkError || 'vendor file missing';
}

function incrementalNote(previous) {
  return typeof previous === 'string' && previous.startsWith('incremental layout failed') ? [previous] : [];
}

async function tryElk(norm, dir, sp) {
  let result;
  try {
    result = { laid: await layoutWithElk(loadElk(), norm, dir, sp) };
  } catch (error) {
    result = { why: `elk failed: ${layoutErrorMessage(error)}` };
  }
  return result;
}

async function freshLayout(norm, dir, sp, why) {
  const attempt = why ? { why } : await tryElk(norm, dir, sp);
  return attempt.laid || layoutWithGrid(norm, dir, sp, attempt.why);
}

async function layoutGraphNodes(norm, dir, sp, options) {
  const attempt = tryIncremental(norm, dir, sp, options.previous);
  return attempt.laid || freshLayoutWithNote(norm, dir, sp, gridReason(options), attempt.previous);
}

async function freshLayoutWithNote(norm, dir, sp, why, previous) {
  const laid = await freshLayout(norm, dir, sp, why);
  laid.warnings = incrementalNote(previous).concat(laid.warnings);
  return laid;
}

export async function layout(graph, options = {}) {
  const norm = normalise(graph || {});
  const dir = options.direction === 'DOWN' ? 'DOWN' : 'RIGHT';
  const sp = layoutSpacing(options.spacing);
  return norm.nodes.length ? layoutGraphNodes(norm, dir, sp, options) : emptyLayout(sp.margin);
}

export function serializeLayout(laid) {
  const map = (m) => Object.fromEntries([...m.entries()].sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0)));
  return JSON.stringify({ engine: laid.engine, width: laid.width, height: laid.height, nodes: map(laid.nodes), groups: map(laid.groups), edges: map(laid.edges) });
}
