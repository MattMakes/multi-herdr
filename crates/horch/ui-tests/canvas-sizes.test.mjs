import assert from 'node:assert/strict';
import { test } from 'node:test';
import { COLUMN, NODE_H, NODE_W, ROW, boundsOf, columnLayout, freePlace, outPort, routesOf } from '../ui/canvas/layout.js';
import { homeOf, makeRoom, spread } from '../ui/canvas/spread.js';
import { hiddenNodes, revealing } from '../ui/canvas/viewport.js';

const DESK = { width: 804, height: 570 };
const BIG = { w: 500, h: 400 };
const byId = node => [node.id, node];
const placesOf = nodes => Object.fromEntries(nodes.map(({ id, x, y }) => [id, [x, y]]));
const fan = middle => ({
  nodes: [{ id: 'a' }, { id: 'b', ...middle }, { id: 'c' }, { id: 'd' }],
  edges: [['a', 'b'], ['a', 'c'], ['b', 'd'], ['c', 'd']].map(([from, to]) => ({ from, to }))
});

test('cards without a size keep the places of the fixed grid', () => {
  assert.deepEqual(placesOf(columnLayout(fan({})).nodes), { a: [0, 0], b: [COLUMN, -ROW / 2], c: [COLUMN, ROW / 2], d: [2 * COLUMN, 0] });
});

test('a large card pushes the card below it and the next column', () => {
  const { b, c, d } = placesOf(columnLayout(fan(BIG)).nodes);
  assert.equal(c[1] - b[1], BIG.h + ROW - NODE_H);
  assert.equal(d[0] - b[0], BIG.w + COLUMN - NODE_W);
});

test('a free place is outside of a large card', () => {
  assert.deepEqual(freePlace([{ id: 'a', x: 0, y: 0, ...BIG }], { x: 400, y: 200 }), { x: 400, y: BIG.h + ROW - NODE_H });
});

test('the bounds and the out port follow the size of the card', () => {
  const card = { id: 'a', x: 10, y: 20, ...BIG };
  assert.deepEqual(boundsOf([card]), { left: 10, top: 20, width: 500, height: 400 });
  assert.equal(outPort(card).x, 510);
});

test('a wire goes around a large card', () => {
  const nodes = [{ id: 'a', x: 0, y: 0 }, { id: 'b', x: COLUMN, y: -300, ...BIG }, { id: 'c', x: 1000, y: 0 }];
  const [{ ring }] = routesOf(new Map(nodes.map(byId)), [{ from: 'a', to: 'c' }]);
  assert.ok(ring.y <= -300 || ring.y >= 100);
});

test('a card that is larger than the canvas shows its start', () => {
  const { x, y } = revealing({ x: 0, y: 0, zoom: 1 }, { x: 600, y: 500, w: 900, h: 900 }, DESK);
  assert.deepEqual([x + 600, y + 500], [48, 48]);
});

test('a large card is past the edge when a small one is not', () => {
  const port = { x: 0, y: 0, zoom: 1 };
  assert.equal(hiddenNodes([{ id: 'a', x: 400, y: 0 }], port, DESK).right, 0);
  assert.equal(hiddenNodes([{ id: 'a', x: 400, y: 0, ...BIG }], port, DESK).right, 1);
});

const TEAM = { id: 'team', x: 360, y: 0, w: 280, h: 200, open: BIG };
const CROWD = [{ id: 'before', x: 0, y: 0 }, TEAM, { id: 'below', x: 360, y: 240 }, { id: 'after', x: 720, y: 0 }];

test('an open team pushes what is right of it and below it, and nothing else', () => {
  assert.deepEqual(placesOf(spread(CROWD)), { before: [0, 0], team: [360, 0], below: [360, 440], after: [940, 0] });
  assert.deepEqual(placesOf(CROWD).after, [720, 0]);
});

test('an open team keeps the distance between all cards below it', () => {
  const nodes = [...CROWD, { id: 'deep', x: 360, y: 460 }];
  assert.deepEqual([placesOf(spread(nodes)).below[1], placesOf(spread(nodes)).deep[1]], [440, 660]);
});

test('a card that grows moves the cards below it by the same height', () => {
  const grown = makeRoom(CROWD, 'team', { w: 280, h: 264 });
  assert.deepEqual(placesOf(grown), { before: [0, 0], team: [360, 0], below: [360, 304], after: [720, 0] });
  assert.equal(makeRoom(CROWD, 'team', { w: 280, h: 160 }), CROWD);
});

const withoutOpen = ({ open, ...node }) => node;
test('a team that is not open moves nothing', () => {
  const closed = CROWD.map(withoutOpen);
  assert.deepEqual(spread(closed), closed);
});

test('2 open teams in a row add their widths', () => {
  const nodes = [TEAM, { ...TEAM, id: 'second', x: 720 }, { id: 'last', x: 1080, y: 0 }];
  assert.equal(placesOf(spread(nodes)).last[0], 1080 + 2 * (BIG.w - 280));
});

const viewAfter = (id, home) => placesOf(spread(CROWD.map(node => node.id === id ? { ...node, ...home } : node)))[id];
const comesBack = (id, x, y) => assert.deepEqual(viewAfter(id, homeOf(CROWD, { id }, { x, y })), [x, y]);

test('a card that a person moves beside an open team stays where it was dropped', () => {
  comesBack('after', 960, 40);
  comesBack('below', 380, 480);
});

test('a card that leaves the area of an open team stays where it was dropped', () => {
  comesBack('after', 0, 300);
  comesBack('before', 1000, 200);
});
