import assert from 'node:assert/strict';
import path from 'node:path';
import { test } from 'node:test';
import { fileURLToPath, pathToFileURL } from 'node:url';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const LAYOUT = path.resolve(HERE, '..', '..', '..', 'skills', 'ddd-orchestrate', 'scripts', 'lib', 'render', 'core', 'layout.mjs');

const twoNodeGraph = () => ({
  nodes: [
    { id: 'billing', label: 'Billing', kind: 'context' },
    { id: 'ordering', label: 'Ordering', kind: 'context' },
  ],
  edges: [{ id: 'ordering-billing', from: 'ordering', to: 'billing', kind: 'event' }],
  groups: [],
});

test('layout loads the gzipped elkjs bundle and lays out 1 graph with ELK', async () => {
  const { elkAvailable, layout } = await import(pathToFileURL(LAYOUT).href);
  const env = {};
  assert.equal(elkAvailable({ env }), true);
  const laid = await layout(twoNodeGraph(), { engine: 'elk', env });
  assert.equal(laid.engine, 'elk', laid.warnings.join('; '));
  assert.deepEqual([...laid.nodes.keys()].sort(), ['billing', 'ordering']);
  assert.ok(laid.edges.get('ordering-billing').points.length >= 2);
  assert.ok(laid.width > 0 && laid.height > 0);
});
