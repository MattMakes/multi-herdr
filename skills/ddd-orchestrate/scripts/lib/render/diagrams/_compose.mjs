import { layout, serializeLayout, GRID_UNIT } from '../core/layout.mjs';
import {
  svgDocument, boxed, boundary, edge, text, rect, group, domId, esc, markerDefs,
} from '../core/svg.mjs';
import { roundedPath, rectsOverlap, segmentIntersectsRect } from '../core/route.mjs';
import { legend as drawLegend, legendHeight, usedKinds } from '../core/legend.mjs';
import { STICKY_KINDS, hashId, contextColor } from '../core/palette.mjs';
import { textWidth } from '../core/textfit.mjs';

export const SPEC_FORMAT = 'ddd-diagram-spec';
export const SPEC_VERSION = 1;

export const CAPTION_H = 48;
export const MARGIN = 24;
export const EDGE_LABEL_FONT = 10;

const r1 = (v) => Math.round(v * 10) / 10;
const byId = (a, b) => (a.id < b.id ? -1 : a.id > b.id ? 1 : 0);

export function makeSpec({ id, kind, title, subtitle, step, graph, layoutOptions = {}, notes = [], extra = {} }) {
  const source = step ? { step, file: `${step}.json` } : undefined;
  return {
    format: SPEC_FORMAT,
    version: SPEC_VERSION,
    id,
    kind,
    title,
    subtitle: subtitle ?? captionLine(id, step),
    ...(source ? { source } : {}),
    graph: { nodes: graph.nodes || [], edges: graph.edges || [], groups: graph.groups || [] },
    layoutOptions,
    notes,
    ...extra,
  };
}

export function captionLine(id, step) {
  return step ? `${id} · generated from ${step}.json` : id;
}

export function titleCase(id) {
  return String(id ?? '').replace(/[-_]+/g, ' ').replace(/^\w/, (c) => c.toUpperCase());
}

export function wrapText(str, width, size) {
  const words = String(str ?? '').split(/\s+/).filter(Boolean);
  const lines = [];
  let line = '';
  for (const w of words) {
    const next = line ? `${line} ${w}` : w;
    if (line && textWidth(next, size) > width) { lines.push(line); line = w; } else line = next;
  }
  if (line) lines.push(line);
  return lines;
}

export function fingerprint(spec) {
  const g = spec.graph || {};
  const nodes = [...(g.nodes || [])].sort(byId).map((n) => [n.id, n.label ?? '', n.sublabel ?? '', n.w ?? null, n.h ?? null, n.group ?? null]);
  const edges = [...(g.edges || [])].sort(byId).map((e) => [e.id, e.from, e.to, e.label ?? '']);
  const groups = [...(g.groups || [])].sort(byId).map((x) => [x.id, x.label ?? '', [...(x.members || [])].sort()]);
  const str = JSON.stringify({ nodes, edges, groups, opts: spec.layoutOptions || {} });
  return `${hashId(str).toString(16)}-${hashId([...str].reverse().join('')).toString(16)}`;
}

function parsePrevious(previous) {
  if (!previous) return null;
  try {
    const obj = typeof previous === 'string' ? JSON.parse(previous) : previous;
    if (!obj || typeof obj !== 'object' || !obj.nodes) return null;
    return obj;
  } catch {
    return null;
  }
}

function rehydrate(stored) {
  const toMap = (o) => new Map(Object.entries(o || {}));
  return {
    engine: stored.engine, width: stored.width, height: stored.height,
    nodes: toMap(stored.nodes), groups: toMap(stored.groups), edges: toMap(stored.edges), warnings: [],
  };
}

export async function layoutGraph(spec, { previous = null } = {}) {
  const fp = fingerprint(spec);
  const stored = parsePrevious(previous);
  const opts = { direction: 'RIGHT', spacing: 'comfortable', ...(spec.layoutOptions || {}) };
  const optionsKey = JSON.stringify(opts);
  let laid;
  if (stored && stored.fingerprint === fp && stored.nodes && Object.keys(stored.nodes).length) {
    laid = rehydrate(stored);
    laid.warnings = process.env.DDD_DEBUG ? ['layout reused from memory (unchanged graph)'] : [];
  } else {
    if (stored && (stored.optionsKey === undefined || stored.optionsKey === optionsKey)) opts.previous = stored;
    laid = await layout(spec.graph, opts);
  }
  laid.fingerprint = fp;
  laid.optionsKey = optionsKey;
  return laid;
}

export function layoutJson(laid) {
  const obj = JSON.parse(serializeLayout(laid));
  obj.fingerprint = laid.fingerprint;
  if (laid.optionsKey) obj.optionsKey = laid.optionsKey;
  return `${JSON.stringify(obj, null, 2)}\n`;
}

export function fixedLayout({ nodes, edges = new Map(), groups = new Map(), width, height, warnings = [] }) {
  return { engine: 'fixed', nodes, edges, groups, width, height, warnings };
}

export function labelRect(label, cx, cy, size = EDGE_LABEL_FONT) {
  const w = textWidth(label, size) + 8;
  return { x: cx - w / 2, y: cy - 6.5, width: w, height: size + 5 };
}

export function placeEdgeLabels(graph, laid, { obstacles = [], size = EDGE_LABEL_FONT } = {}) {
  const nodeBoxes = [...laid.nodes.values()].map((b) => ({ x: b.x, y: b.y, width: b.w, height: b.h }));
  const titleBoxes = [...laid.groups.entries()].map(([gid, b]) => {
    const g = (graph.groups || []).find((x) => String(x.id) === gid) || {};
    const w = Math.min(b.w - 12, textWidth(g.label ?? gid, 12) + 12);
    return { x: b.x + 8, y: b.y + 2, width: w, height: g.sublabel ? 34 : 18 };
  });
  const hard = [...nodeBoxes, ...titleBoxes, ...obstacles];
  const edgesById = new Map((graph.edges || []).map((e) => [String(e.id), e]));
  const segmentsOf = (pts) => {
    const out = [];
    for (let i = 0; i < pts.length - 1; i += 1) out.push([[pts[i].x, pts[i].y], [pts[i + 1].x, pts[i + 1].y]]);
    return out;
  };
  const allSegs = new Map();
  for (const [id, le] of laid.edges) allSegs.set(id, segmentsOf(le.points || []));
  const placed = [];
  const ids = [...laid.edges.keys()].sort();
  for (const id of ids) {
    const spec = edgesById.get(id);
    const le = laid.edges.get(id);
    if (!spec || !spec.label || !le.points || le.points.length < 2) continue;
    const label = String(spec.label);
    const w = textWidth(label, size) + 8;
    const h = size + 5;
    const candidates = [];
    const segs = segmentsOf(le.points);
    segs.forEach(([a, b], i) => {
      const horizontal = Math.abs(a[1] - b[1]) < 0.01;
      const vertical = Math.abs(a[0] - b[0]) < 0.01;
      if (!horizontal && !vertical) return;
      const len = Math.hypot(b[0] - a[0], b[1] - a[1]);
      const need = horizontal ? w + 12 : h + 12;
      if (len < need) return;
      const along = horizontal ? w / 2 + 8 : h / 2 + 8;
      const at = (t) => {
        const x = a[0] + (b[0] - a[0]) * t;
        const y = a[1] + (b[1] - a[1]) * t;
        return horizontal ? [x, y - 10] : [x, y];
      };
      const spots = [];
      if (len >= need * 2) spots.push(along / len);
      spots.push(0.5);
      if (len >= need * 2) spots.push(1 - along / len);
      for (const t of spots) candidates.push({ at: at(t), horizontal, order: i });
    });
    if (!candidates.length) {
      const longest = segs.map(([a, b], i) => ({ i, len: Math.hypot(b[0] - a[0], b[1] - a[1]) })).sort((p, q) => q.len - p.len)[0];
      const [a, b] = segs[longest.i];
      const horizontal = Math.abs(a[1] - b[1]) < 0.01;
      candidates.push({ at: [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2 - (horizontal ? 10 : 0)], horizontal, order: longest.i });
    }
    candidates.sort((p, q) => (p.horizontal === q.horizontal ? 0 : p.horizontal ? -1 : 1));
    let best = null;
    candidates.forEach((c, index) => {
      const box = { x: c.at[0] - w / 2, y: c.at[1] - 6.5, width: w, height: h };
      let score = 0;
      if (hard.some((o) => rectsOverlap(box, o, 2))) score += 100;
      if (placed.some((o) => rectsOverlap(box, o, 2))) score += 100;
      for (const [other, osegs] of allSegs) {
        if (other === id) continue;
        if (osegs.some(([s, e]) => segmentIntersectsRect({ start: s, end: e }, box, 0))) { score += 1; break; }
      }
      if (!best || score < best.score) best = { score, at: c.at, box, index };
    });
    le.labelAt = { x: r1(best.at[0]), y: r1(best.at[1]) };
    placed.push(best.box);
  }
  return laid;
}

function contextFor(node, groupsById) {
  if (node.context !== undefined && node.context !== null) return node.context || undefined;
  if (node.kind === 'context') return node.id;
  const g = node.group !== undefined && node.group !== null ? groupsById.get(String(node.group)) : undefined;
  if (g) {
    if (g.context !== undefined && g.context !== null) return g.context || undefined;
    if (g.kind === 'context') return g.id;
  }
  return undefined;
}

function stickyCatalog(graph) {
  const nodes = {};
  for (const n of graph.nodes || []) if (n.sticky && STICKY_KINDS[n.kind]) nodes[n.kind] = STICKY_KINDS[n.kind].label;
  return nodes;
}

function assignMemberGroup(nodes, id, member) {
  const node = nodes.get(String(member));
  node && (node.group ??= id);
}

function assignGroupMembers(nodes, group) {
  (group.members || []).forEach(assignMemberGroup.bind(undefined, nodes, group.id));
}

function composeNodeIndex(graph) {
  const nodes = new Map((graph.nodes || []).map(ownedNodeEntry));
  (graph.groups || []).forEach(assignGroupMembers.bind(undefined, nodes));
  return nodes;
}

function ownedNodeEntry(node) {
  return [String(node.id), { ...node }];
}

function frameBox(gid, box, g, { dx, dy }) {
  return { id: gid, x: box.x + dx, y: box.y + dy, width: box.w, height: box.h, label: g.label ?? gid, sublabel: g.sublabel, kind: g.kind || 'boundary' };
}

function composeFrame(id, groups, opts, [gid, box]) {
  const g = groups.get(gid) || { id: gid };
  const bounds = frameBox(gid, box, g, opts);
  const context = g.context ?? (g.kind === 'context' ? gid : undefined);
  return {
    frame: boundary(bounds, { diagramId: id, part: 'frame', context }),
    title: boundary(bounds, { diagramId: id, part: 'title', context }),
  };
}

function translatedEdgePath(e, le, { dx, dy }) {
  const points = le.points.map(translatedPoint.bind(undefined, dx, dy));
  return e.path || roundedPath(points, e.radius ?? 8);
}

function translatedPoint(dx, dy, point) {
  return [point.x + dx, point.y + dy];
}

function translatedEdgeLabel(e, le, { dx, dy, edgeLabels }) {
  return edgeLabels && e.label && le.labelAt ? [le.labelAt.x + dx, le.labelAt.y + dy + 3.5] : undefined;
}

function composeEdge(id, nodes, e, eid, le, opts) {
  return edge(id, {
    ...e,
    id: eid,
    d: translatedEdgePath(e, le, opts),
    kind: e.kind || 'command',
    labelAt: translatedEdgeLabel(e, le, opts),
    ...edgeEndpointLabels(nodes, e),
  });
}

function edgeEndpointLabels(nodes, e) {
  return { fromLabel: nodes.get(String(e.from))?.label, toLabel: nodes.get(String(e.to))?.label };
}

function composeEdgeEntry(id, nodes, specs, opts, [eid, le]) {
  return le.points?.length >= 2 ? composeEdge(id, nodes, specs.get(eid) || {}, eid, le, opts) : '';
}

function edgeSpecEntry(e) {
  return [String(e.id), e];
}

function orderedEntries(map) {
  return [...map.keys()].sort().map(orderedEntry.bind(undefined, map));
}

function orderedEntry(map, id) {
  return [id, map.get(id)];
}

function composeEdges(id, graph, nodes, laid, opts) {
  const specs = new Map((graph.edges || []).map(edgeSpecEntry));
  return orderedEntries(laid.edges).map(composeEdgeEntry.bind(undefined, id, nodes, specs, opts));
}

function composeNodeBounds(nid, box, { dx, dy }) {
  return { id: nid, x: box.x + dx, y: box.y + dy, width: box.w, height: box.h };
}

function composeNode(id, n, bounds, groups) {
  return boxed(n.label ?? bounds.id, n.sublabel, n.tag, bounds, {
    kind: n.kind || 'default',
    diagramId: id,
    href: n.href,
    searchText: n.searchText,
    context: contextFor(n, groups),
    sticky: Boolean(n.sticky),
  });
}

function composeNodeEntry(id, index, groups, opts, [nid, box]) {
  return composeNode(id, index.get(nid) || { id: nid }, composeNodeBounds(nid, box, opts), groups);
}

function optionalLayer(items, cls, { dx, dy }) {
  const shift = dx || dy ? { transform: `translate(${dx} ${dy})` } : {};
  return items.length ? group(items, { class: cls, ...shift }) : '';
}

function composeLayerGroups(frames, edges, nodes, opts) {
  return [
    optionalLayer(opts.underlay, 'layer-underlay', opts),
    group(frames.map((f) => f.frame), { class: 'layer-frames' }),
    group(edges, { class: 'layer-edges' }),
    group(nodes, { class: 'layer-nodes' }),
    optionalLayer(opts.extras, 'layer-extras', opts),
    group(frames.map((f) => f.title), { class: 'layer-titles' }),
  ].join('');
}

function composeLayers(spec, laid, opts) {
  const graph = spec.graph || {};
  const groups = new Map((graph.groups || []).map((g) => [String(g.id), g]));
  const index = composeNodeIndex(graph);
  return composeLayerGroups(
    [...laid.groups].map(composeFrame.bind(undefined, spec.id, groups, opts)),
    composeEdges(spec.id, graph, index, laid, opts),
    orderedEntries(laid.nodes).map(composeNodeEntry.bind(undefined, spec.id, index, groups, opts)),
    opts,
  );
}

function composeLegendCatalog(graph, catalog) {
  return { nodes: { ...stickyCatalog(graph), ...(catalog.nodes || {}) }, edges: catalog.edges || {}, boundaries: catalog.boundaries || {} };
}

function styleStickyLegend(svg, graph, catalog) {
  const kinds = new Set([...Object.keys(stickyCatalog(graph)), ...(catalog.stickyKinds || [])]);
  return kinds.size ? svg.replace(/class="node n-([a-z-]+)"/g, stickyLegendClass.bind(undefined, kinds)) : svg;
}

function stickyLegendClass(kinds, match, kind) {
  return kinds.has(kind) ? `class="node sticky-${kind}"` : match;
}

function renderLegend(used, options, graph, catalog) {
  const height = legendHeight(used, options);
  return height
    ? { svg: styleStickyLegend(drawLegend(used, options), graph, catalog), addedHeight: height + 8 }
    : { svg: '', addedHeight: 0 };
}

function composeLegend(spec, width, y, { legend = true, catalog = {} }) {
  return legend ? legendForGraph(spec.id, spec.graph || {}, catalog, width, y) : { svg: '', addedHeight: 0 };
}

function legendForGraph(id, graph, catalog, width, y) {
  const used = usedKinds(graph.nodes || [], graph.edges || [], graph.groups || []);
  return renderLegend(used, legendOptions(id, graph, catalog, width, y), graph, catalog);
}

function legendOptions(id, graph, catalog, width, y) {
  return { width: width - MARGIN * 2, catalog: composeLegendCatalog(graph, catalog), x: MARGIN, y, diagramId: id };
}

function layerOptions({ dx = 0, dy = 0, extras = [], underlay = [], edgeLabels = true }) {
  return { dx, dy, extras, underlay, edgeLabels };
}

export function composeBody(spec, laid, options = {}) {
  const opts = layerOptions(options);
  const width = options.width ?? Math.max(laid.width, 320);
  const layers = composeLayers(spec, laid, opts);
  return composedBody(layers, width, laid.height, composeLegend(spec, width, laid.height + opts.dy, options));
}

function composedBody(layers, width, height, key) {
  return { body: layers + key.svg, width, height: key.addedHeight ? height + key.addedHeight : height };
}

export function captionBand(spec, { width, dx = 0, dy = 0 } = {}) {
  const parts = [
    text(MARGIN + dx, 26 + dy, spec.title || spec.id, { cls: 't-caption', size: 18, anchor: 'start', weight: 600, width: width - MARGIN * 2 }),
  ];
  if (spec.subtitle) parts.push(text(MARGIN + dx, 41 + dy, spec.subtitle, { cls: 't-caption-sub t-mono', size: 9.5, anchor: 'start', width: width - MARGIN * 2 }));
  return group(parts, { class: 'caption', 'data-caption': spec.id });
}

export function composeParts(spec, laid, {
  extras = [], underlay = [], catalog = {}, legend = true, notes = true, pad = {}, minWidth = 0,
} = {}) {
  const left = pad.left || 0;
  const right = pad.right || 0;
  const top = pad.top || 0;
  const bottom = pad.bottom || 0;
  const width = Math.max(minWidth, Math.max(laid.width, 320) + left + right);
  const content = composeBody(spec, laid, { dx: left, dy: CAPTION_H + top, extras, underlay, catalog, legend, width });
  let height = content.height + CAPTION_H + top + bottom;
  const parts = [captionBand(spec, { width: content.width }), content.body];
  const noteLines = notes ? (spec.notes || []).filter(Boolean) : [];
  if (noteLines.length) {
    const lines = noteLines.flatMap((n) => wrapText(n, content.width - MARGIN * 2, 10));
    lines.forEach((line, i) => parts.push(text(MARGIN, height + 14 + i * 14, line, { cls: 't-muted', size: 10, anchor: 'start' })));
    height += lines.length * 14 + 12;
  }
  return { body: parts.join(''), width: content.width, height };
}

export function compose(spec, laid, { standalone = true, ...opts } = {}) {
  const parts = composeParts(spec, laid, opts);
  return svgDocument({ id: spec.id, width: parts.width, height: parts.height, title: spec.title || spec.id, body: parts.body, standalone, kind: spec.kind });
}

export function chip(x, y, label, { context, sticky, size = 9, minW = 0, id } = {}) {
  const w = Math.max(minW, textWidth(label, size) + 14);
  const h = 16;
  const cls = context ? `ctx-${contextSlot(context)}` : sticky ? `sticky-${domId(sticky)}` : '';
  return group([
    rect({ x, y, width: w, height: h, rx: sticky ? 2 : 8, cls: 'node chip' }),
    text(x + w / 2, y + 11.5, label, { cls: 't-node', size, width: w - 8, weight: 500, title: label }),
  ], { class: `chip-group ${cls}`.trim(), 'data-chip': id || label });
}

export function chipWidth(label, size = 9, minW = 0) {
  return Math.max(minW, textWidth(label, size) + 14);
}

export function contextSlot(id) {
  return contextColor(id).slot;
}

export { GRID_UNIT, esc, domId, text, rect, group, boxed, boundary, edge, roundedPath, textWidth, svgDocument, rectsOverlap, markerDefs };
