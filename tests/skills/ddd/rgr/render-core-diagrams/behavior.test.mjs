import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import { test } from 'node:test';
import { autoGrid } from '../../../../../skills/ddd-orchestrate/scripts/lib/render/core/grid.mjs';
import { layout, serializeLayout } from '../../../../../skills/ddd-orchestrate/scripts/lib/render/core/layout.mjs';
import { connectionPath } from '../../../../../skills/ddd-orchestrate/scripts/lib/render/core/route.mjs';
import { composeBody, fixedLayout } from '../../../../../skills/ddd-orchestrate/scripts/lib/render/diagrams/_compose.mjs';
import * as eventStorm from '../../../../../skills/ddd-orchestrate/scripts/lib/render/diagrams/event-storm.mjs';

const bin = new URL('../../../../../skills/ddd-orchestrate/scripts/bin/ddd.mjs', import.meta.url);
const usage = 'usage: ddd decision render <dir> <Did|step:Did> [--out FILE] [--no-png]\n';

function decisionCommand(args) {
  const result = spawnSync(process.execPath, [decodeURIComponent(bin.pathname), 'decision', 'render', ...args], { encoding: 'utf8' });
  return [result.status, result.stdout, result.stderr];
}

function decisionWorkspace(t) {
  const dir = fs.mkdtempSync(decodeURIComponent(new URL('./decision-workspace-', import.meta.url).pathname));
  t.after(fs.rmSync.bind(fs, dir, { recursive: true, force: true }));
  return dir;
}

function workspaceWithDecision(t) {
  const dir = decisionWorkspace(t);
  fs.mkdirSync(`${dir}/03-decompose`);
  const data = { decisions: [{ id: 'D1', question: 'Keep the design?', options: [] }] };
  fs.writeFileSync(`${dir}/03-decompose/decompose.json`, JSON.stringify(data));
  return dir;
}

function stormWorkspace() {
  return { steps: { discover: {
    phases: [{ id: 'start' }],
    actors: [{ id: 'buyer', name: 'Buyer' }],
    commands: [{ id: 'order', actor: 'buyer' }],
    events: [
      { id: 'ordered', phase: 'start', sequence: 1, triggered_by: 'order' },
      { id: 'paid', sequence: 2, triggered_by: 'order', actor: 'buyer' },
    ],
    policies: [{ id: 'policy', when: 'ordered', then: ['order'] }],
    read_models: [{ id: 'menu', informs: 'order' }],
  } } };
}

function placed(nid, x, y) {
  return [nid, { x, y, w: 144, h: 64 }];
}

function simpleGraph() {
  return { nodes: [{ id: 'a' }, { id: 'b' }], edges: [{ id: 'ab', from: 'a', to: 'b' }] };
}

function expectedLayout(name) {
  return JSON.stringify(JSON.parse(fs.readFileSync(new URL(`./${name}.json`, import.meta.url), 'utf8')));
}

test('autoGrid preserves fixed cells while wrapping a cyclic graph', () => {
  const nodes = [{ id: 'a' }, { id: 'b', row: 0, col: 0 }, { id: 'c' }, { id: 'd' }];
  const edges = [{ from: 'a', to: 'c' }, { from: 'c', to: 'a' }];
  assert.deepEqual([...autoGrid(nodes, edges, { maxCols: 2 })], [
    ['a', { row: 0, col: 1 }], ['b', { row: 0, col: 0 }], ['c', { row: 2, col: 0 }], ['d', { row: 1, col: 0 }],
  ]);
});

test('layout keeps valid previous coordinates and places a new connected node', async () => {
  const previous = { nodes: Object.fromEntries([placed('a', 40, 40)]) };
  const laid = await layout(simpleGraph(), { previous });
  assert.equal(serializeLayout(laid), expectedLayout('incremental'));
});

test('layout returns exact grid geometry with a malformed previous layout', async () => {
  const laid = await layout(simpleGraph(), { previous: '{', engine: 'grid' });
  assert.equal(serializeLayout(laid), expectedLayout('grid'));
});

test('layout snaps the ELK endpoints of a straight edge', async () => {
  const laid = await layout(simpleGraph(), { env: {} });
  assert.equal(serializeLayout(laid), expectedLayout('elk'));
});

test('connectionPath chooses a rounded corridor around a blocking box', () => {
  const from = { id: 'a', x: 0, y: 0, width: 40, height: 40, cx: 20, cy: 20 };
  const to = { ...from, id: 'b', x: 200, cx: 220 };
  const wall = { ...from, id: 'wall', x: 90, cx: 110 };
  const result = connectionPath(from, to, { obstacles: [wall] });
  assert.deepEqual(result, JSON.parse(expectedLayout('corridor')));
});

test('composeBody translates and orders the layers of a fragment', () => {
  const graph = { nodes: [{ id: 'a', label: 'A & B' }] };
  const nodes = new Map([placed('a', 8, 16)]);
  const laid = fixedLayout({ nodes, width: 200, height: 120 });
  const output = composeBody({ id: 'sample', graph }, laid, { dx: 8, dy: 4, underlay: ['<circle/>'], legend: false });
  assert.deepEqual(output, JSON.parse(expectedLayout('composition')));
});

test('event storm preserves graph order when a command triggers events in two lanes', () => {
  const spec = eventStorm.spec(stormWorkspace());
  assert.deepEqual(spec, JSON.parse(expectedLayout('storm-spec')));
});

test('event storm places a read model beside its command', () => {
  const { laid } = eventStorm.build(eventStorm.spec(stormWorkspace()));
  assert.equal(serializeLayout(laid), expectedLayout('storm-layout'));
});

test('decision render help prints its usage and succeeds', () => {
  assert.deepEqual(decisionCommand(['--help']), [0, usage, '']);
});

test('decision render rejects an unknown flag', () => {
  assert.deepEqual(decisionCommand(['--nope']), [2, '', usage + 'ddd decision render: error: unrecognized arguments: --nope\n']);
});

test('decision render rejects a missing decision id argument', () => {
  assert.deepEqual(decisionCommand(['workspace']), [2, '', usage + 'ddd decision render: error: expected <dir> and <Did>\n']);
});

test('decision render reports an unreadable glossary', (t) => {
  const dir = decisionWorkspace(t);
  fs.mkdirSync(`${dir}/glossary.md`);
  const expected = `ddd decision render: cannot load workspace ${dir}: EISDIR: illegal operation on a directory, read\n`;
  assert.deepEqual(decisionCommand([dir, 'D1', '--no-png']), [2, '', expected]);
});

test('decision render reports a missing decision in an empty workspace', (t) => {
  const dir = decisionWorkspace(t);
  const expected = `ddd decision render: decision D1 not found in ${dir}\n`;
  assert.deepEqual(decisionCommand([dir, 'D1', '--no-png']), [1, '', expected]);
});

test('decision render writes the requested SVG path and prints it', (t) => {
  const dir = workspaceWithDecision(t);
  const out = `${dir}/comparison.svg`;
  assert.deepEqual(decisionCommand([dir, 'decompose:D1', '--no-png', `--out=${out}`]), [0, `${out}\n`, '']);
  assert.equal(fs.existsSync(out), true);
});
