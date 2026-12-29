export const NODE_W = 280;
export const NODE_H = 140;
export const PORT_Y = 66;
export const GRID = 20;
export const COLUMN = 400;
export const ROW = 180;

export const sourcesOf = (graph, id) => graph.edges.filter(edge => edge.to === id).map(edge => edge.from);
export const targetsOf = (graph, id) => graph.edges.filter(edge => edge.from === id).map(edge => edge.to);

const isPlaced = node => Number.isFinite(node.x) && Number.isFinite(node.y);

function depthOf(graph, depths, id) {
  if (depths.has(id)) return depths.get(id);
  depths.set(id, 0);
  const before = sourcesOf(graph, id).map(depthOf.bind(null, graph, depths));
  depths.set(id, 1 + Math.max(-1, ...before));
  return depths.get(id);
}

const idOf = node => node.id;
function depthsOf(graph) {
  const depths = new Map();
  graph.nodes.map(idOf).forEach(depthOf.bind(null, graph, depths));
  return depths;
}

const depthIn = depths => node => depths.get(node.id);
export const columnsOf = graph => Object.values(Object.groupBy(graph.nodes, depthIn(depthsOf(graph))));

const average = values => values.reduce((sum, value) => sum + value, 0) / values.length;
const averageRow = (rows, ids) => ids.length ? average(ids.map(id => rows.get(id))) : 0;
const byRowOfSources = (graph, rows) => (a, b) => averageRow(rows, sourcesOf(graph, a.id)) - averageRow(rows, sourcesOf(graph, b.id));

const centredRow = (index, count) => (index - (count - 1) / 2) * ROW;

const keepRow = (rows, count) => (node, index) => rows.set(node.id, centredRow(index, count));
const placeIn = (rows, index) => node => [node.id, { x: index * COLUMN, y: rows.get(node.id) }];
function placeColumn(graph, rows, column, index) {
  const sorted = column.toSorted(byRowOfSources(graph, rows));
  sorted.forEach(keepRow(rows, sorted.length));
  return sorted.map(placeIn(rows, index));
}

const movedTo = places => node => ({ ...node, ...places.get(node.id) });
export function columnLayout(graph) {
  const placeNext = placeColumn.bind(null, graph, new Map());
  const places = new Map(columnsOf(graph).flatMap(placeNext));
  return { ...graph, nodes: graph.nodes.map(movedTo(places)) };
}

export const placed = graph => graph.nodes.every(isPlaced) ? graph : columnLayout(graph);

export const snap = value => Math.round(value / GRID) * GRID;
const covers = place => node => Math.abs(node.x - place.x) < NODE_W && Math.abs(node.y - place.y) < NODE_H;
export function freePlace(nodes, place) {
  const blocker = nodes.find(covers(place));
  return blocker ? freePlace(nodes, { x: place.x, y: blocker.y + ROW }) : place;
}

export const outPort = node => ({ x: node.x + NODE_W, y: node.y + PORT_Y });
export const inPort = node => ({ x: node.x, y: node.y + PORT_Y });

const xOf = node => node.x;
const yOf = node => node.y;
export function boundsOf(nodes) {
  const xs = nodes.map(xOf);
  const ys = nodes.map(yOf);
  const [left, top] = [Math.min(...xs), Math.min(...ys)];
  return { left, top, width: Math.max(...xs) + NODE_W - left, height: Math.max(...ys) + NODE_H - top };
}

export const wirePath = (from, to) => {
  const bend = Math.max(40, Math.min(180, Math.abs(to.x - from.x) / 2));
  return `M${from.x} ${from.y}C${from.x + bend} ${from.y} ${to.x - bend} ${to.y} ${to.x} ${to.y}`;
};

const stepCost = ([dx, dy], from) => node => {
  const along = (node.x - from.x) * dx + (node.y - from.y) * dy;
  const aside = Math.abs((node.x - from.x) * dy) + Math.abs((node.y - from.y) * dx);
  return { node, along, cost: along + 2 * aside };
};
export const neighbour = (nodes, from, direction) =>
  nodes.map(stepCost(direction, from)).filter(step => step.along > 0).sort((a, b) => a.cost - b.cost)[0]?.node;
