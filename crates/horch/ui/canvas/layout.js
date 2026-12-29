export const NODE_W = 280;
export const NODE_H = 140;
export const PORT_Y = 66;
export const GRID = 20;
export const COLUMN = 400;
export const ROW = 180;

export const sourcesOf = (graph, id) => graph.edges.filter(edge => edge.to === id).map(edge => edge.from);
export const targetsOf = (graph, id) => graph.edges.filter(edge => edge.from === id).map(edge => edge.to);

const isPlaced = node => Number.isFinite(node.x) && Number.isFinite(node.y);

function depthsOf(graph) {
  const depths = new Map();
  const depthOf = id => {
    if (depths.has(id)) return depths.get(id);
    depths.set(id, 0);
    depths.set(id, 1 + Math.max(-1, ...sourcesOf(graph, id).map(depthOf)));
    return depths.get(id);
  };
  graph.nodes.forEach(node => depthOf(node.id));
  return depths;
}

export function columnsOf(graph) {
  const depths = depthsOf(graph);
  return Object.values(Object.groupBy(graph.nodes, node => depths.get(node.id)));
}

const average = values => values.reduce((sum, value) => sum + value, 0) / values.length;

function byRowOfSources(graph, rows) {
  const rowOf = node => {
    const sources = sourcesOf(graph, node.id);
    return sources.length ? average(sources.map(id => rows.get(id))) : 0;
  };
  return (a, b) => rowOf(a) - rowOf(b);
}

const centredRow = (index, count) => (index - (count - 1) / 2) * ROW;

function placeColumn(graph, rows, column, index) {
  const sorted = column.toSorted(byRowOfSources(graph, rows));
  sorted.forEach((node, row) => rows.set(node.id, centredRow(row, sorted.length)));
  return sorted.map(node => [node.id, { x: index * COLUMN, y: rows.get(node.id) }]);
}

export function columnLayout(graph) {
  const rows = new Map();
  const places = new Map(columnsOf(graph).flatMap((column, index) => placeColumn(graph, rows, column, index)));
  return { ...graph, nodes: graph.nodes.map(node => ({ ...node, ...places.get(node.id) })) };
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

export function boundsOf(nodes) {
  const xs = nodes.map(node => node.x);
  const ys = nodes.map(node => node.y);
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
