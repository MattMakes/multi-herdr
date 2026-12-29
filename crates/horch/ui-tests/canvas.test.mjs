import assert from 'node:assert/strict';
import { test } from 'node:test';
import { COLUMN, NODE_H, NODE_W, ROW, columnLayout, inPort, outPort, routesOf } from '../ui/canvas/layout.js';
import { fitted, hiddenNodes, opening, paged, zoomedAt } from '../ui/canvas/viewport.js';

const DESK = { width: 804, height: 570 };
const PHONE = { width: 356, height: 460 };
const COUNT = 60;

const columnAt = (_, index) => ({ id: `n${index + 1}`, x: index * COLUMN, y: 0 });
const chainOf = length => Array.from({ length }, columnAt);
const cellAt = (_, index) => ({ id: `n${index + 1}`, x: (index % 10) * COLUMN, y: Math.floor(index / 10) * ROW });
const grid = Array.from({ length: COUNT }, cellAt);

const pair = ([from, to]) => ({ from: `n${from}`, to: `n${to}` });
const graphOf = (count, pairs) => ({ nodes: Array.from({ length: count }, (_, index) => ({ id: `n${index + 1}` })), edges: pairs.map(pair) });
const ADD_A_FEATURE = graphOf(6, [[1, 2], [2, 3], [2, 4], [3, 4], [2, 5], [4, 5], [4, 6], [5, 6], [1, 6]]);
const byId = node => [node.id, node];
const routed = ({ nodes, edges }) => routesOf(new Map(nodes.map(byId)), edges);

const between = (a, b, t) => a + (b - a) * t;
function onCurve(points, t) {
  if (points.length === 1) return points[0];
  const closer = points.slice(1).map((point, index) => ({ x: between(points[index].x, point.x, t), y: between(points[index].y, point.y, t) }));
  return onCurve(closer, t);
}
const STEPS = Array.from({ length: 101 }, (_, index) => index / 100);
function pointsOf(path) {
  const numbers = path.match(/-?[\d.]+/g).map(Number);
  const corners = Array.from({ length: numbers.length / 2 }, (_, index) => ({ x: numbers[2 * index], y: numbers[2 * index + 1] }));
  const curves = Array.from({ length: (corners.length - 1) / 3 }, (_, index) => corners.slice(3 * index, 3 * index + 4));
  return curves.flatMap(curve => STEPS.map(step => onCurve(curve, step)));
}
const isInside = point => node => point.x > node.x && point.x < node.x + NODE_W && point.y > node.y && point.y < node.y + NODE_H;
const crosses = nodes => ({ path }) => pointsOf(path).some(point => nodes.some(isInside(point)));

const isShown = (port, size) => node => {
  const [left, top] = [node.x * port.zoom + port.x, node.y * port.zoom + port.y];
  return left >= 0 && top >= 0 && left + NODE_W * port.zoom <= size.width && top + NODE_H * port.zoom <= size.height;
};
const allShown = (nodes, port, size) => nodes.every(isShown(port, size));

test('a wire that skips a column of the computed layout crosses no card', () => {
  const graph = columnLayout(ADD_A_FEATURE);
  assert.deepEqual(routed(graph).filter(crosses(graph.nodes)), []);
});

test('a wire goes around a card that a person put in its way', () => {
  const nodes = [{ id: 'n1', x: 0, y: 0 }, { id: 'n2', x: 460, y: 40 }, { id: 'n3', x: 440, y: 220 }, { id: 'n4', x: 920, y: 20 }];
  assert.deepEqual(routed({ nodes, edges: [pair([1, 4])] }).filter(crosses(nodes)), []);
});

test('2 wires around the same card do not share a line', () => {
  const nodes = chainOf(4);
  const [first, second] = routed({ nodes, edges: [[1, 3], [2, 4]].map(pair) });
  assert.notEqual(first.ring.y, second.ring.y);
});

test('a wire still starts and ends at its ports', () => {
  const nodes = chainOf(3);
  const points = pointsOf(routed({ nodes, edges: [pair([1, 3])] })[0].path);
  assert.deepEqual([points[0], points.at(-1)], [outPort(nodes[0]), inPort(nodes[2])]);
});

test('the rings of 2 wires that cross are on their own wires and not at the crossing', () => {
  const nodes = [{ id: 'n1', x: 0, y: 0 }, { id: 'n2', x: 0, y: ROW }, { id: 'n3', x: COLUMN, y: 0 }, { id: 'n4', x: COLUMN, y: ROW }];
  const [down, up] = routed({ nodes, edges: [[1, 4], [2, 3]].map(pair) });
  assert.ok(up.ring.y - down.ring.y > 40);
  assert.ok(down.ring.x < (NODE_W + COLUMN) / 2);
});

test('fit shows each of 60 nodes on a phone', () => {
  assert.ok(allShown(grid, fitted(grid, PHONE), PHONE));
});

test('a zoom out below the limit of the buttons does not zoom in', () => {
  const port = fitted(grid, PHONE);
  assert.equal(zoomedAt(port, { x: 0, y: 0 }, 1 / 1.2).zoom, port.zoom);
  assert.ok(zoomedAt(port, { x: 0, y: 0 }, 1.2).zoom > port.zoom);
});

test('few nodes open complete when they stay readable', () => {
  const size = { width: 1120, height: 570 };
  const port = opening(chainOf(3), { width: 900, height: 570 });
  assert.ok(port.zoom >= 0.75 && port.zoom < 1);
  assert.ok(allShown(chainOf(3), port, { width: 900, height: 570 }));
  assert.equal(opening(chainOf(5), size).zoom, 1);
});

test('a long workflow names the nodes outside each edge', () => {
  const nodes = chainOf(10);
  assert.deepEqual(hiddenNodes(nodes, opening(nodes, DESK), DESK), { left: 0, up: 0, down: 0, right: 7 });
  assert.deepEqual(hiddenNodes(grid, fitted(grid, DESK), DESK), { left: 0, up: 0, down: 0, right: 0 });
});

function walk(nodes, port, size, side, seen = []) {
  const next = [...seen, ...nodes.filter(isShown(port, size)).map(node => node.id)];
  return hiddenNodes(nodes, port, size)[side] && seen.length < 99 ? walk(nodes, paged(nodes, port, size, side), size, side, next) : { port, seen: new Set(next) };
}

test('the edge button leads through all nodes to the end, and back to the start', () => {
  const nodes = chainOf(10);
  const there = walk(nodes, opening(nodes, DESK), DESK, 'right');
  assert.equal(there.seen.size, 10);
  const back = walk(nodes, there.port, DESK, 'left');
  assert.equal(back.seen.size, 10);
  assert.equal(hiddenNodes(nodes, back.port, DESK).left, 0);
});

test('the edge button moves on when 1 node is wider than the canvas', () => {
  const nodes = chainOf(2);
  const { port } = walk(nodes, { x: 48, y: 48, zoom: 2 }, PHONE, 'right');
  assert.equal(hiddenNodes(nodes, port, PHONE).right, 0);
});
