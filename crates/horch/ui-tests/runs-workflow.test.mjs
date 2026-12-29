import assert from 'node:assert/strict';
import { test } from 'node:test';
import * as state from '../ui/state.js';
import { createRunsView } from '../ui/views/runs.js';
import { assertCleanRender, fixture } from './runs-real-shape.test.mjs';

const answerWith = value => () => Promise.resolve(value);
const phase = (number, phaseState, fields = {}) => ({
  id: `ship/0${number}`, title: `Phase ${number}`, state: phaseState, task: `T-${number}`, tasks: [`T-${number}`], teammate: 'opus', skills: ['tdd'], gate: null, failure: null, ...fields
});
const graph = (nodes, edges = []) => ({ schema_version: 1, workflows: [{ id: 'ship', name: 'Ship it' }], nodes, edges });
const NO_WORKFLOW = { schema_version: 1, workflows: [], nodes: [], edges: [] };

function contextOf(runWorkflow, query, stored = null) {
  const changes = [];
  const ctx = {
    api: { runsList: answerWith(fixture('runs.json')), runBoard: answerWith(fixture('board-active.json')), runMap: answerWith({ groups: [] }), agents: answerWith({ rows: [] }), runWorkflow },
    storage: { getItem: () => stored, setItem: () => undefined }, state: state.decode(query), setRuns: patch => changes.push(patch)
  };
  return { ctx, changes };
}

async function shown(runWorkflow, query = '?view=runs&board=workflow', stored = null) {
  const view = createRunsView();
  const { ctx, changes } = contextOf(runWorkflow, query, stored);
  return { view, ctx, changes, markup: view.render(await view.load(ctx), ctx) };
}

const unescaped = text => text.replaceAll('&quot;', '"').replaceAll('&#39;', "'").replaceAll('&lt;', '<').replaceAll('&gt;', '>').replaceAll('&amp;', '&');
const modelIn = markup => JSON.parse(unescaped(/data-model="([^"]*)"/.exec(markup)[1]));
const TAB = /id="rb-tab-workflow"/;
const VERDICT_ON = /id="rb-tab-verdict"[^>]*aria-pressed="true"/;

function assertVerdictOnly({ markup }) {
  assert.doesNotMatch(markup, TAB);
  assert.match(markup, VERDICT_ON);
}

test('a run without a workflow has no Workflow tab and opens Verdict when Workflow was asked for or remembered', async () => {
  assertVerdictOnly(await shown(answerWith(NO_WORKFLOW)));
  assertVerdictOnly(await shown(answerWith(NO_WORKFLOW), '?view=runs', 'workflow'));
});

test('a run of a workflow offers the Workflow tab beside the open Verdict tab', async () => {
  const { markup } = await shown(answerWith(graph([phase(1, 'queued')])), '?view=runs');
  assert.match(markup, TAB);
  assert.match(markup, VERDICT_ON);
  assert.doesNotMatch(markup, /<run-graph/);
});

const SHOWN_STATES = [
  [{ state: 'queued' }, 'Queued'], [{ state: 'gate-waiting', gate: 'Go?' }, 'Waits at a gate'], [{ state: 'active' }, 'Running'],
  [{ state: 'completed' }, 'Done'], [{ state: 'queued', failure: '3 attempts failed' }, 'Failed'], [{ state: 'cancelled' }, 'Cancelled']
];

const listIn = markup => markup.slice(markup.indexOf('rb-phases'));
const assertHas = (whole, part) => assert.ok(whole.includes(part), `${part} is not in ${whole}`);

async function assertStateInWords([fields, text]) {
  const { markup } = await shown(answerWith(graph([phase(1, fields.state, fields)])));
  const [node] = modelIn(markup).nodes;
  assertHas(node.label, `, ${text}, `);
  assertHas(node.foot, `</svg>${text}</span>`);
  assertHas(listIn(markup), `</svg>${text}</span>`);
  assertCleanRender(() => markup);
}

test('each node, its label and its list row say the state in words', () => Promise.all(SHOWN_STATES.map(assertStateInWords)));

test('the states of the phases are counted, and a failed phase is not counted as queued', async () => {
  const nodes = [phase(1, 'completed'), phase(2, 'active'), phase(3, 'queued', { failure: '3 attempts failed' }), phase(4, 'queued')];
  const { markup } = await shown(answerWith(graph(nodes)));
  const counted = [...markup.matchAll(/class="rb-count rb-phase-[^"]*">([^<]*)</g)].map(([, text]) => text);
  assert.deepEqual(counted, ['1 queued', '1 running', '1 done', '1 failed']);
});

test('nodes stand in columns after the phases they wait for, and only a failed one is an alert', async () => {
  const nodes = [phase(1, 'completed'), phase(2, 'queued', { failure: 'no' }), phase(3, 'queued')];
  const edges = [{ from: 'ship/01', to: 'ship/02' }, { from: 'ship/02', to: 'ship/03' }];
  const model = modelIn((await shown(answerWith(graph(nodes, edges)))).markup);
  const [first, second, third] = model.nodes;
  assert.ok(first.x < second.x && second.x < third.x);
  assert.deepEqual(model.nodes.map(node => node.isAlert), [false, true, false]);
  assert.deepEqual(model.wires.map(wire => [wire.from, wire.to]), [['ship/01', 'ship/02'], ['ship/02', 'ship/03']]);
});

const entryOf = ([, entry]) => entry;
const entriesIn = markup => [...markup.matchAll(/data-dive="([^"]*)"/g)].map(entryOf);

test('a node opens its newest task and the list opens each task of the phase', async () => {
  const { markup } = await shown(answerWith(graph([phase(1, 'active', { task: 'T-9', tasks: ['T-1', 'T-9'] })])));
  assert.match(modelIn(markup).nodes[0].foot, /data-action="run-dive" data-dive="task:T-9"[\s\S]* of 2 tasks/);
  assert.deepEqual(entriesIn(listIn(markup)), ['task:T-1', 'task:T-9']);
});

const EVIL = '<img src=x>';
const evilAnswer = { ...graph([phase(1, 'gate-waiting', { title: EVIL, teammate: EVIL, gate: EVIL })]), workflows: [{ id: 'ship', name: EVIL }] };

test('text of a workflow is escaped in the node, the heading and the list', async () => {
  const { markup } = await shown(answerWith(evilAnswer));
  const [node] = modelIn(markup).nodes;
  assert.ok(!markup.includes('<img'));
  assert.ok(!node.foot.includes('<img'));
});

const lockedLedger = () => Promise.reject(new Error('the ledger is locked'));

test('a failed request for the workflow says so in the tab and offers a retry', async () => {
  const { markup } = await shown(lockedLedger);
  assert.match(markup, /role="alert">Could not load the workflow of this run: the ledger is locked<\/p><button data-command="retry-view">/);
});

test('a chosen time says that the graph shows the present state', async () => {
  const answer = answerWith(graph([phase(1, 'queued')]));
  assert.match((await shown(answer, '?view=runs&board=workflow&as_of=2026-12-01T10:00:00Z')).markup, /shows the run as it is now/);
  assert.doesNotMatch((await shown(answer)).markup, /shows the run as it is now/);
});

test('a mode button leaves the Workflow tab, which has 1 content for each mode', async () => {
  const { view, ctx, changes } = await shown(answerWith(graph([phase(1, 'queued')])));
  view.actions['run-mode']({ dataset: { mode: 'triage' } }, ctx);
  assert.deepEqual(changes, [{ mode: 'triage', dive: [], board: 'verdict' }]);
});
