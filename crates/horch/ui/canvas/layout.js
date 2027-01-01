export const NODE_W = 280;
export const NODE_H = 140;
export const PORT_Y = 66;
export const GRID = 20;
export const COLUMN = 360;
export const ROW = 180;
const COLUMN_GAP = COLUMN - NODE_W;
const ROW_GAP = ROW - NODE_H;

export const widthOf = node => node.w ?? NODE_W;
export const heightOf = node => node.h ?? NODE_H;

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

const stackHeight = nodes => nodes.reduce((sum, node) => sum + heightOf(node) + ROW_GAP, 0);
const rowIn = sorted => (node, index) => [node.id, stackHeight(sorted.slice(0, index)) - stackHeight(sorted.slice(1)) / 2];

const placeIn = (rows, x) => node => [node.id, { x, y: rows.get(node.id) }];
function placeColumn(graph, { rows, places, x }, column) {
  const sorted = column.toSorted(byRowOfSources(graph, rows));
  const allRows = new Map([...rows, ...sorted.map(rowIn(sorted))]);
  return { rows: allRows, places: [...places, ...sorted.map(placeIn(allRows, x))], x: x + Math.max(...sorted.map(widthOf)) + COLUMN_GAP };
}

const movedTo = places => node => ({ ...node, ...places.get(node.id) });
export function columnLayout(graph) {
  const { places } = columnsOf(graph).reduce(placeColumn.bind(null, graph), { rows: new Map(), places: [], x: 0 });
  return { ...graph, nodes: graph.nodes.map(movedTo(new Map(places))) };
}

export const snap = value => Math.round(value / GRID) * GRID;
const overlaps = (start, length, otherStart, otherLength) => start < otherStart + otherLength && otherStart < start + length;
const covers = card => node => overlaps(node.x, widthOf(node), card.x, widthOf(card)) && overlaps(node.y, heightOf(node), card.y, heightOf(card));
export function freePlace(nodes, card) {
  const blocker = nodes.find(covers(card));
  return blocker ? freePlace(nodes, { ...card, y: blocker.y + heightOf(blocker) + ROW_GAP }) : { x: card.x, y: card.y };
}

const START = { x: -COLUMN, y: 0 };
export const columnAfter = node => node.x + widthOf(node) + COLUMN_GAP;
const isOneOf = ids => ({ id }) => ids.includes(id);
function placeAfterSource(graph, nodes, node) {
  const source = nodes.find(isOneOf(sourcesOf(graph, node.id))) ?? START;
  return [...nodes, { ...node, ...freePlace(nodes, { ...node, x: columnAfter(source), y: source.y }) }];
}

const isMissing = node => !isPlaced(node);
const withId = node => [node.id, node];
function placeMissing(graph) {
  const missing = columnsOf(graph).flat().filter(isMissing);
  const all = missing.reduce(placeAfterSource.bind(null, graph), graph.nodes.filter(isPlaced));
  return { ...graph, nodes: graph.nodes.map(movedTo(new Map(all.map(withId)))) };
}

export const placed = graph => graph.nodes.some(isPlaced) ? placeMissing(graph) : columnLayout(graph);

export const outPort = node => ({ x: node.x + widthOf(node), y: node.y + PORT_Y });
export const inPort = node => ({ x: node.x, y: node.y + PORT_Y });

const xOf = node => node.x;
const yOf = node => node.y;
const rightOf = node => node.x + widthOf(node);
const bottomOf = node => node.y + heightOf(node);
export function boundsOf(nodes) {
  const [left, top] = [Math.min(...nodes.map(xOf)), Math.min(...nodes.map(yOf))];
  return { left, top, width: Math.max(...nodes.map(rightOf)) - left, height: Math.max(...nodes.map(bottomOf)) - top };
}

const bendOf = (from, to) => Math.max(40, Math.min(180, Math.abs(to.x - from.x) / 2));
export const wirePath = (from, to) => {
  const bend = bendOf(from, to);
  return `M${from.x} ${from.y}C${from.x + bend} ${from.y} ${to.x - bend} ${to.y} ${to.x} ${to.y}`;
};

const TURN = 60;
const CLEARANCE = 10;
const LANE_GAP = 10;
const LANES_BESIDE = 8;
const SAMPLES = Array.from({ length: 41 }, (_, index) => index / 40);

const curveValue = (start, startPull, endPull, end, t) =>
  (1 - t) ** 3 * start + 3 * (1 - t) ** 2 * t * startPull + 3 * (1 - t) * t ** 2 * endPull + t ** 3 * end;
const pointOn = (from, to) => t => ({
  x: curveValue(from.x, from.x + bendOf(from, to), to.x - bendOf(from, to), to.x, t), y: curveValue(from.y, from.y, to.y, to.y, t)
});

const isUnder = card => ({ x, y }) => x > card.x - CLEARANCE && x < rightOf(card) + CLEARANCE && y > card.y - CLEARANCE && y < bottomOf(card) + CLEARANCE;
const isCrossedBy = points => card => points.some(isUnder(card));
const isBetween = (from, to) => card => card.x < to.x && rightOf(card) > from.x;
const hasRoomToTurn = (from, to) => to.x - from.x > 2 * TURN;
const isFreeOf = cards => y => cards.every(card => y <= card.y - CLEARANCE || y >= bottomOf(card) + CLEARANCE);
const isApartFrom = (lanes, from, to) => y => lanes.every(lane => lane.y !== y || lane.to <= from.x || lane.from >= to.x);

const laneAt = middle => (_, index) => middle + Math.ceil(index / 2) * (index % 2 ? -LANE_GAP : LANE_GAP);
const distanceTo = middle => card => Math.abs(card.y - middle) + heightOf(card) + CLEARANCE;
const laneCount = reach => 2 * Math.ceil(reach / LANE_GAP + LANES_BESIDE) + 1;
function lanesAround(from, to, cards) {
  const middle = Math.round((from.y + to.y) / 2 / LANE_GAP) * LANE_GAP;
  const length = laneCount(Math.max(...cards.map(distanceTo(middle))));
  return Array.from({ length }, laneAt(middle)).filter(isFreeOf(cards));
}

function laneFor(from, to, cards, lanes) {
  const free = lanesAround(from, to, cards);
  return free.slice(0, LANES_BESIDE).find(isApartFrom(lanes, from, to)) ?? free[0];
}

const directRoute = (from, to) => ({ path: wirePath(from, to), ring: pointOn(from, to)(1 / 3) });
function laneRoute(from, to, y) {
  const [start, end] = [{ x: from.x + TURN, y }, { x: to.x - TURN, y }];
  return { path: wirePath(from, start) + wirePath(start, end) + wirePath(end, to), ring: { x: from.x + (to.x - from.x) / 3, y } };
}

const routeIn = (places, cards, lanes) => wire => {
  const [from, to] = [outPort(places.get(wire.from)), inPort(places.get(wire.to))];
  const between = cards.filter(isBetween(from, to));
  const isCrossed = hasRoomToTurn(from, to) && between.some(isCrossedBy(SAMPLES.map(pointOn(from, to))));
  if (!isCrossed) return directRoute(from, to);
  const y = laneFor(from, to, between, lanes);
  lanes.push({ y, from: from.x, to: to.x });
  return laneRoute(from, to, y);
};
export const routesOf = (places, wires) => wires.map(routeIn(places, [...places.values()], []));

const stepCost = ([dx, dy], from) => node => {
  const along = (node.x - from.x) * dx + (node.y - from.y) * dy;
  const aside = Math.abs((node.x - from.x) * dy) + Math.abs((node.y - from.y) * dx);
  return { node, along, cost: along + 2 * aside };
};
export const neighbour = (nodes, from, direction) =>
  nodes.map(stepCost(direction, from)).filter(step => step.along > 0).sort((a, b) => a.cost - b.cost)[0]?.node;
