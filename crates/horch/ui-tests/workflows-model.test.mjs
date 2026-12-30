import assert from 'node:assert/strict';
import { test } from 'node:test';
import { addNode, connect, disconnect, emptyGraph, removeNode, updateNode } from '../ui/views/workflows/graph.js';
import { canRedo, canUndo, record, redo, startHistory, undo } from '../ui/views/workflows/history.js';
import { columnLayout } from '../ui/canvas/layout.js';

const withNodes = count => Array.from({ length: count }).reduce(graph => addNode(graph, { skill: 'tdd', teammate: 'opus', x: 0, y: 0 }), emptyGraph());
const linked = (graph, pairs) => pairs.reduce((next, [from, to]) => {
  const result = connect(next, from, to);
  assert.equal(result.refused, null, `${from} -> ${to}`);
  return result.graph;
}, graph);
const pairsOf = graph => graph.edges.map(edge => [edge.from, edge.to]);

test('1 node links to many nodes', () => {
  const pairs = [['n1', 'n2'], ['n1', 'n3'], ['n1', 'n4']];
  assert.deepEqual(pairsOf(linked(withNodes(4), pairs)), pairs);
});

test('many nodes link to 1 node', () => {
  const pairs = [['n1', 'n4'], ['n2', 'n4'], ['n3', 'n4']];
  assert.deepEqual(pairsOf(linked(withNodes(4), pairs)), pairs);
});

test('many nodes link to many nodes', () => {
  const pairs = [['n1', 'n3'], ['n1', 'n4'], ['n2', 'n3'], ['n2', 'n4']];
  assert.deepEqual(pairsOf(linked(withNodes(4), pairs)), pairs);
});

test('the link that closes a cycle is refused with the reason and changes nothing', () => {
  const graph = linked(withNodes(3), [['n1', 'n2'], ['n2', 'n3']]);
  const result = connect(graph, 'n3', 'n1');
  assert.match(result.refused, /cycle/);
  assert.equal(result.graph, graph);
});

test('a link to the same node and a second equal link are refused', () => {
  const graph = linked(withNodes(2), [['n1', 'n2']]);
  assert.match(connect(graph, 'n1', 'n1').refused, /itself/);
  assert.match(connect(graph, 'n1', 'n2').refused, /already/);
});

const laterPairs = (node, index, nodes) => nodes.slice(index + 1).map(later => [node.id, later.id]);
const idOf = node => node.id;

test('node 61 and link 401 are refused by the limits of the graph file', () => {
  const full = withNodes(60);
  assert.equal(addNode(full, { skill: 'tdd', teammate: 'opus', x: 0, y: 0 }), full);
  const pairs = full.nodes.flatMap(laterPairs).slice(0, 400);
  const next = connect(linked(full, pairs), 'n59', 'n60');
  assert.match(next.refused, /400/);
});

test('deleting a node deletes its links in both directions and keeps the others', () => {
  const graph = removeNode(linked(withNodes(4), [['n1', 'n2'], ['n2', 'n3'], ['n3', 'n4']]), 'n2');
  assert.deepEqual(graph.nodes.map(idOf), ['n1', 'n3', 'n4']);
  assert.deepEqual(pairsOf(graph), [['n3', 'n4']]);
});

test('a new node never takes the id of a node that is present', () => {
  const graph = addNode(removeNode(withNodes(3), 'n2'), { skill: 'check', teammate: 'opus', x: 0, y: 0 });
  assert.equal(new Set(graph.nodes.map(idOf)).size, 3);
});

test('disconnect removes only the named link', () => {
  const graph = disconnect(linked(withNodes(3), [['n1', 'n2'], ['n1', 'n3']]), 'n1', 'n2');
  assert.deepEqual(pairsOf(graph), [['n1', 'n3']]);
});

test('undo restores a deleted node with its links and redo deletes them again', () => {
  const before = linked(withNodes(2), [['n1', 'n2']]);
  const after = removeNode(before, 'n1');
  const undone = undo(record(startHistory(before), after));
  assert.deepEqual(undone.present, before);
  assert.deepEqual(redo(undone).present, after);
});

test('a new change after an undo drops the redo steps', () => {
  const start = startHistory(withNodes(1));
  const undone = undo(record(start, updateNode(start.present, 'n1', { x: 40 })));
  assert.equal(canRedo(undone), true);
  const changed = record(undone, updateNode(undone.present, 'n1', { x: 80 }));
  assert.equal(canRedo(changed), false);
  assert.equal(undo(changed).present.nodes[0].x, 0);
});

test('a change to the same graph adds no undo step', () => {
  const start = startHistory(withNodes(1));
  assert.equal(canUndo(record(start, start.present)), false);
});

test('the column of a node is its longest path from a start', () => {
  const graph = linked(withNodes(4), [['n1', 'n2'], ['n2', 'n3'], ['n1', 'n3'], ['n1', 'n4']]);
  const [first, second, third, fourth] = columnLayout(graph).nodes;
  assert.ok(first.x < second.x && second.x < third.x);
  assert.equal(fourth.x, second.x);
  assert.notEqual(fourth.y, second.y);
});
