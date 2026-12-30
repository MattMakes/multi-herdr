import assert from 'node:assert/strict';
import { test } from 'node:test';
import { worldMarkup } from '../ui/canvas/markup.js';
import { joined } from '../ui/views/runs/team-phases.js';
import workflowGraph from '../ui/views/runs/workflow-graph.js';

const phase = (number, state, fields = {}) => ({
  id: `flow/0${number}`, title: `Phase ${number}`, state, task: `T-${number}`, tasks: [`T-${number}`], teammate: 'opus', skills: [], gate: null, failure: null,
  kind: 'step', node: null, members: [], ...fields
});
const member = (number, state, failure = null) => ({ task: `T-${number}`, teammate: 'debugger', state, failure });
const CREW = [member(11, 'completed'), member(12, 'active'), member(13, 'queued')];
const LEAD = phase(2, 'completed', { node: 'n3' });
const WORK = phase(3, 'active', { node: 'n3', kind: 'team', title: 'Team n3', teammate: 'team', members: CREW });
const COMBINER = phase(4, 'queued', { node: 'n3' });
const LINKS = [['flow/01', 'flow/02'], ['flow/02', 'flow/03'], ['flow/03', 'flow/04'], ['flow/04', 'flow/05']].map(([from, to]) => ({ from, to }));
const graphOf = (nodes, edges = []) => ({ schema_version: 1, workflows: [{ id: 'flow', name: 'Flow' }], nodes, edges });
const RUN = graphOf([phase(1, 'completed'), LEAD, WORK, COMBINER, phase(5, 'queued')], LINKS);

const idOf = node => node.id;
const teamOf = graph => graph.nodes.find(node => node.kind === 'team');
const rendered = graph => workflowGraph.render({ graph, graphError: '', state: { run: 'r' } });
const unescaped = text => text.replaceAll('&quot;', '"').replaceAll('&#39;', "'").replaceAll('&lt;', '<').replaceAll('&gt;', '>').replaceAll('&amp;', '&');
const modelIn = markup => JSON.parse(unescaped(/data-model="([^"]*)"/.exec(markup)[1]));
const cardIn = (markup, id) => modelIn(markup).nodes.find(node => node.id === id);
const listIn = markup => markup.slice(markup.indexOf('rb-phases'));

test('the phases of 1 team are 1 card, and the links go to it', () => {
  const graph = joined(RUN);
  assert.deepEqual(graph.nodes.map(idOf), ['flow/01', 'flow/n3', 'flow/05']);
  assert.deepEqual(graph.edges, [{ from: 'flow/01', to: 'flow/n3' }, { from: 'flow/n3', to: 'flow/05' }]);
  assert.deepEqual(teamOf(graph).tasks, ['T-2', 'T-3', 'T-4']);
});

const stateWith = (...states) => teamOf(joined(graphOf([{ ...LEAD, state: states[0] }, { ...WORK, state: states[1] }, { ...COMBINER, state: states[2] }]))).state;
test('the state of a team comes from all its phases', () => {
  assert.equal(stateWith('completed', 'completed', 'completed'), 'completed');
  assert.equal(stateWith('completed', 'queued', 'queued'), 'active');
  assert.equal(stateWith('queued', 'queued', 'queued'), 'queued');
  assert.equal(stateWith('completed', 'gate-waiting', 'queued'), 'gate-waiting');
  assert.equal(stateWith('cancelled', 'cancelled', 'cancelled'), 'cancelled');
});

test('a team opens its own ticket while the members work, and else the task of the phase that works now', () => {
  const started = { ...WORK, task: 'T-13', tasks: ['T-3', 'T-11', 'T-12', 'T-13'] };
  assert.equal(teamOf(joined(graphOf([LEAD, started, COMBINER]))).task, 'T-3');
  assert.equal(teamOf(joined(graphOf([LEAD, { ...WORK, state: 'completed' }, { ...COMBINER, state: 'active' }]))).task, 'T-4');
});

test('a team card says how many are done, who works and who waits', () => {
  const card = cardIn(rendered(RUN), 'flow/n3');
  assert.match(card.foot, /1 of 3 done/);
  assert.match(card.foot, /1 works, 1 waits for a free place/);
  assert.equal(card.foot.match(/class="rb-member /g).length, 3);
  assert.match(card.label, /1 of 3 done/);
  assert.equal(card.shape, 'team');
});

test('a member that failed makes the team an alert with its reason', () => {
  const failed = { ...WORK, members: [member(11, 'completed'), member(12, 'queued', 'the build does not pass')] };
  const markup = rendered(graphOf([failed]));
  assert.equal(cardIn(markup, 'flow/n3').isAlert, true);
  assert.match(cardIn(markup, 'flow/n3').foot, /1 failed/);
  assert.equal(listIn(markup).split('the build does not pass').length - 1, 1);
});

test('the list says why the lead of a team failed', () => {
  const list = listIn(rendered(graphOf([{ ...LEAD, state: 'queued', failure: 'no plan' }, WORK])));
  assert.equal(list.split('no plan').length - 1, 1);
});

test('the list opens each task of a team 1 time', () => {
  const started = { ...WORK, tasks: ['T-3', 'T-11', 'T-12', 'T-13'] };
  const list = listIn(rendered(graphOf([LEAD, started, COMBINER])));
  const opened = [...list.matchAll(/data-dive="task:([^"]*)"/g)].map(([, task]) => task);
  assert.deepEqual(opened, ['T-2', 'T-3', 'T-4', 'T-11', 'T-12', 'T-13']);
});

test('an orchestrator step has its own shape and says that the orchestrator works on it', () => {
  const markup = rendered(graphOf([phase(1, 'active', { kind: 'orchestrator', node: 'n2', teammate: 'orchestrator' })]));
  const [card] = modelIn(markup).nodes;
  assert.equal(card.shape, 'orchestrator');
  assert.match(card.label, /The orchestrator works on it/);
  assert.match(worldMarkup(modelIn(markup)), /cv-node-orchestrator/);
});

const DECIDE = phase(1, 'completed', { kind: 'orchestrator', node: 'n2', title: 'Decide n2', teammate: 'orchestrator' });
test('no title of an orchestrator step or a team is an internal id', () => {
  const markup = rendered(graphOf([DECIDE, WORK], [{ from: 'flow/01', to: 'flow/03' }]));
  assert.deepEqual(modelIn(markup).nodes.map(node => node.title), ['Orchestrator', 'Team']);
  assert.doesNotMatch(listIn(markup), /Decide n2|Team n3/);
  assert.match(listIn(markup), /Starts after step 1, Orchestrator</);
});

test('an orchestrator step shows its prompt, and a team its goal', () => {
  const decide = { ...DECIDE, title: 'Orchestrator: Pick 1 of the designs' };
  const markup = rendered(graphOf([decide, { ...WORK, title: 'Team: Find: what breaks' }]));
  const { nodes } = modelIn(markup);
  assert.deepEqual(nodes.map(node => node.title), ['Orchestrator', 'Team']);
  assert.deepEqual(nodes.map(lineOf), ['Pick 1 of the designs', 'Find: what breaks']);
  assert.match(nodes[1].label, /Find: what breaks/);
  assert.match(listIn(markup), />Pick 1 of the designs<[\s\S]*>Find: what breaks</);
});

const lineOf = card => /<p class="cv-line"[^>]*>([^<]*)</.exec(card.foot)[1];
const skillCard = fields => modelIn(rendered(graphOf([phase(1, 'queued', fields)]))).nodes[0];
test('a skill step has the skill as its title and the teammate below', () => {
  const card = skillCard({ title: 'tdd by opus', skills: ['tdd'] });
  assert.deepEqual([card.title, lineOf(card)], ['tdd', 'opus']);
});

test('a skill step names its other skills, and the teammate that took over', () => {
  const card = skillCard({ title: 'tdd by opus', teammate: 'codex-sol', skills: ['tdd', 'debug'] });
  assert.deepEqual([card.title, lineOf(card)], ['tdd', 'codex-sol · debug']);
});

test('a phase with an own title keeps it, with all its skills below', () => {
  const card = skillCard({ title: 'Build it', skills: ['tdd'] });
  assert.deepEqual([card.title, lineOf(card)], ['Build it', 'opus · tdd']);
});

test('an answer without the new keys shows each phase as before', () => {
  const old = ({ kind, node, members, ...rest }) => rest;
  const graph = graphOf([phase(1, 'completed'), phase(2, 'active')].map(old), [LINKS[0]]);
  assert.deepEqual(joined(graph).nodes.map(idOf), ['flow/01', 'flow/02']);
  assert.equal(modelIn(rendered(graph)).nodes[0].shape, undefined);
});

test('2 workflows of 1 run can have the same step id', () => {
  const other = { ...WORK, id: 'other/01' };
  assert.deepEqual(joined(graphOf([WORK, other])).nodes.map(idOf), ['flow/n3', 'other/n3']);
});

test('the text of a member is plain text', () => {
  const evil = { ...WORK, members: [{ task: 'T-9', teammate: '<img src=x>', state: 'queued', failure: '<img src=y>' }] };
  assert.doesNotMatch(rendered(graphOf([evil])), /<img/);
});
