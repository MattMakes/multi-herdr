// derived from archify: renderers/architecture/grid.mjs (MIT)
// derived from archify: renderers/shared/layout-report.mjs (MIT)
// derived from archify: renderers/architecture/render-architecture.mjs (MIT)

import { textWidth } from './textfit.mjs';

export const DEFAULT_GRID = {
  origin: [40, 60],
  cellW: 160,
  cellH: 64,
  gapX: 48,
  gapY: 56,
};

export const BOUNDARY = {
  pad: 24,
  top: 30,
  bottom: 12,
};

export function gridSettings(overrides = {}) {
  return { ...DEFAULT_GRID, ...overrides };
}

export function cellToXY(row, col, grid = DEFAULT_GRID) {
  const [ox, oy] = grid.origin;
  return [ox + col * (grid.cellW + grid.gapX), oy + row * (grid.cellH + grid.gapY)];
}

function hasCell(node) {
  return Number.isInteger(node.row) && Number.isInteger(node.col);
}

function hasPos(node) {
  return Array.isArray(node.pos) && node.pos.length === 2;
}

export function componentBox(node, grid = DEFAULT_GRID) {
  const [w, h] = Array.isArray(node.size) ? node.size : [grid.cellW, grid.cellH];
  let x; let y;
  if (hasPos(node)) [x, y] = node.pos;
  else if (hasCell(node)) [x, y] = cellToXY(node.row, node.col, grid);
  else [x, y] = [NaN, NaN];
  return {
    id: node.id,
    label: node.label ?? node.id,
    kind: node.kind,
    x, y, width: w, height: h,
    cx: x + w / 2,
    cy: y + h / 2,
    ...(Number.isInteger(node.row) ? { row: node.row } : {}),
    ...(Number.isInteger(node.col) ? { col: node.col } : {}),
  };
}

export function placeNodes(nodes, edges = [], grid = DEFAULT_GRID, { maxCols } = {}) {
  const needsAuto = nodes.some((n) => !(hasPos(n) || hasCell(n)));
  const cells = needsAuto ? autoGrid(nodes, edges, { maxCols }) : new Map();
  const boxes = new Map();
  for (const node of nodes) {
    const cell = cells.get(node.id);
    const placed = cell && !(hasPos(node) || hasCell(node)) ? { ...node, row: cell.row, col: cell.col } : node;
    boxes.set(node.id, componentBox(placed, grid));
  }
  return boxes;
}

export function boundaryBox(members, {
  label, kind = 'boundary', id, pad = BOUNDARY.pad, top = BOUNDARY.top, bottom = BOUNDARY.bottom,
} = {}) {
  const list = members.filter((m) => m && Number.isFinite(m.x) && Number.isFinite(m.y));
  if (!list.length) return null;
  const minX = Math.min(...list.map((m) => m.x));
  const minY = Math.min(...list.map((m) => m.y));
  const maxX = Math.max(...list.map((m) => m.x + m.width));
  const maxY = Math.max(...list.map((m) => m.y + m.height));
  const x = minX - pad;
  const y = minY - top;
  const width = maxX - minX + pad * 2;
  const titleRect = label
    ? { x: x + 8, y: y + 2, width: Math.min(width - 12, textWidth(label, 11) + 10), height: 16 }
    : null;
  return {
    id, label, kind,
    x, y, width,
    height: maxY - minY + top + bottom,
    cx: (minX + maxX) / 2,
    cy: (minY - top + maxY + bottom) / 2,
    wraps: list.map((m) => m.id),
    titleRect,
  };
}

export function canvasSize(boxes, boundaries = [], {
  margin = 40, minWidth = 320, minHeight = 160, extraBottom = 0,
} = {}) {
  const all = [...(boxes instanceof Map ? boxes.values() : boxes), ...boundaries]
    .filter((b) => b && Number.isFinite(b.x) && Number.isFinite(b.y));
  const width = Math.max(minWidth, ...all.map((b) => b.x + b.width)) + margin;
  const height = Math.max(minHeight, ...all.map((b) => b.y + b.height)) + margin + extraBottom;
  return { width: Math.ceil(width), height: Math.ceil(height) };
}

function nodeId(node) {
  return node.id;
}

function emptyAdjacency(ids) {
  return new Map(ids.map(emptyAdjacencyEntry));
}

function emptyAdjacencyEntry(id) {
  return [id, []];
}

function idIndexEntry(id, i) {
  return [id, i];
}

function compareGridOrder(index, a, b) {
  return index.get(a) - index.get(b);
}

function addGridTarget(out, edge) {
  const valid = edge && out.has(edge.from) && out.has(edge.to) && edge.from !== edge.to;
  valid && addUniqueTarget(out.get(edge.from), edge.to);
}

function addUniqueTarget(targets, id) {
  targets.includes(id) || targets.push(id);
}

function gridAdjacency(ids, edges) {
  const index = new Map(ids.map(idIndexEntry));
  const out = emptyAdjacency(ids);
  edges.forEach(addGridTarget.bind(undefined, out));
  const compare = compareGridOrder.bind(undefined, index);
  for (const targets of out.values()) targets.sort(compare);
  return out;
}

function enterGridNode(stack, state, id) {
  state.set(id, 'open');
  stack.push([id, 0]);
}

function finishGridNode(stack, state, id) {
  state.set(id, 'done');
  stack.pop();
}

function followGridTarget(traversal, stack, from, to) {
  const next = traversal.state.get(to);
  next === 'open' && traversal.back.add(`${from} ${to}`);
  !next && enterGridNode(stack, traversal.state, to);
}

function walkGridFrame(out, traversal, stack) {
  const frame = stack[stack.length - 1];
  const node = frame[0];
  const next = out.get(node)[frame[1]];
  if (next === undefined) return finishGridNode(stack, traversal.state, node);
  frame[1] += 1;
  followGridTarget(traversal, stack, node, next);
}

function findGridBackEdges(out, traversal, root) {
  traversal.state.get(root) || walkGridRoot(out, traversal, root);
}

function walkGridRoot(out, traversal, root) {
  const stack = [];
  const walk = walkGridFrame.bind(undefined, out, traversal, stack);
  enterGridNode(stack, traversal.state, root);
  while (stack.length) walk();
}

function gridBackEdges(ids, out) {
  const traversal = { state: new Map(), back: new Set() };
  ids.forEach(findGridBackEdges.bind(undefined, out, traversal));
  return traversal.back;
}

function zeroEntry(id) {
  return [id, 0];
}

function recordForwardTarget(graph, from, to) {
  graph.out.get(from).push(to);
  graph.inDegree.set(to, graph.inDegree.get(to) + 1);
}

function addForwardTarget(graph, back, from, to) {
  back.has(`${from} ${to}`) || recordForwardTarget(graph, from, to);
}

function addForwardTargets(graph, back, targets, from) {
  targets.forEach(addForwardTarget.bind(undefined, graph, back, from));
}

function gridForwardGraph(ids, out, back) {
  const graph = { inDegree: new Map(ids.map(zeroEntry)), out: emptyAdjacency(ids) };
  out.forEach(addForwardTargets.bind(undefined, graph, back));
  return graph;
}

function isGridRoot(inDegree, id) {
  return inDegree.get(id) === 0;
}

function visitGridTarget(inDegree, layer, queue, parentLayer, to) {
  layer.set(to, Math.max(layer.get(to), parentLayer + 1));
  const remaining = inDegree.get(to) - 1;
  inDegree.set(to, remaining);
  remaining === 0 && queue.push(to);
}

function visitGridLayer(graph, layer, queue, id) {
  const visit = visitGridTarget.bind(undefined, graph.inDegree, layer, queue, layer.get(id));
  graph.out.get(id).forEach(visit);
}

function gridLayers(ids, graph) {
  const layer = new Map(ids.map(zeroEntry));
  const queue = ids.filter(isGridRoot.bind(undefined, graph.inDegree));
  while (queue.length) visitGridLayer(graph, layer, queue, queue.shift());
  return layer;
}

function fixedGridCell(n) {
  return [n.id, { row: n.row, col: n.col }];
}

function gridCellKey({ row, col }) {
  return `${row},${col}`;
}

function addUnplacedNode(fixed, layer, byLayer, id) {
  if (fixed.has(id)) return;
  const l = layer.get(id);
  const entries = byLayer.get(l) || [];
  entries.push(id);
  byLayer.set(l, entries);
}

function groupGridLayers(ids, fixed, layer) {
  const byLayer = new Map();
  ids.forEach(addUnplacedNode.bind(undefined, fixed, layer, byLayer));
  return byLayer;
}

function firstFreeGridColumn(taken, row, start) {
  const prefix = `${row},`;
  let col = start;
  while (taken.has(prefix + col)) col += 1;
  return col;
}

function placeGridCell(grid, cursor, maxCols, id) {
  cursor.col = firstFreeGridColumn(grid.taken, cursor.row, cursor.col);
  if (maxCols && cursor.col >= maxCols) wrapGridRow(cursor, grid.taken);
  const cell = { row: cursor.row, col: cursor.col };
  grid.cells.set(id, cell);
  grid.taken.add(gridCellKey(cell));
  cursor.col += 1;
}

function wrapGridRow(cursor, taken) {
  cursor.row += 1;
  cursor.col = firstFreeGridColumn(taken, cursor.row, 0);
}

function numberOrder(a, b) {
  return a - b;
}

function placeGridLayer(grid, ids, row, maxCols) {
  const cursor = { row, col: 0 };
  ids.forEach(placeGridCell.bind(undefined, grid, cursor, maxCols));
  return cursor.row - row;
}

function placeGridLayers(fixed, byLayer, maxCols) {
  const grid = { cells: new Map(fixed), taken: new Set(Array.from(fixed.values(), gridCellKey)) };
  const ordered = [...byLayer.keys()].sort(numberOrder);
  let rowOffset = 0;
  for (const l of ordered) rowOffset += placeGridLayer(grid, byLayer.get(l), l + rowOffset, maxCols);
  return grid.cells;
}

function gridEntry(cells, id) {
  return [id, cells.get(id)];
}

export function autoGrid(nodes, edges = [], { maxCols } = {}) {
  const ids = nodes.map(nodeId);
  const out = gridAdjacency(ids, edges);
  const layers = gridLayers(ids, gridForwardGraph(ids, out, gridBackEdges(ids, out)));
  const fixed = new Map(nodes.filter(hasCell).map(fixedGridCell));
  const placed = placeGridLayers(fixed, groupGridLayers(ids, fixed, layers), maxCols);
  return new Map(ids.map(gridEntry.bind(undefined, placed)));
}
