import assert from 'node:assert/strict';
import { test } from 'node:test';
import { makeTeam, teamRefusal, toggled } from '../ui/views/workflows/make-team.js';
import { marksMarkup, outlineMarkup } from '../ui/views/workflows/panels.js';
import { createStore, viewOf } from '../ui/views/workflows/store.js';
import { startHistory } from '../ui/views/workflows/history.js';

const step = (id, teammate, skill, more = {}) => ({ id, teammate, skill, x: 360, y: 0, ...more });
const edge = ([from, to]) => ({ from, to });
const graphOf = (nodes, pairs = []) => ({ version: 1, id: '', name: 'Flow', description: '', nodes, edges: pairs.map(edge) });
const FAN = graphOf([
  step('n1', 'opus', 'plan', { x: 0 }), step('n2', 'opus', 'tdd', { instructions: 'The parser.' }), step('n3', 'opus', 'tdd', { y: 200, instructions: 'The page.' }),
  step('n4', 'debugger', 'debug', { y: 400 }), step('n5', 'opus', 'check', { x: 720 })
], [['n1', 'n2'], ['n1', 'n3'], ['n1', 'n4'], ['n2', 'n5'], ['n3', 'n5'], ['n4', 'n5']]);
const IDS = ['n2', 'n3', 'n4'];

const idOf = node => node.id;
const hasId = id => node => node.id === id;
const teamIn = ({ graph, id }) => graph.nodes.find(hasId(id)).team;

test('equal teammates become 1 kind with a number, and the links go to the team', () => {
  const { graph, id } = makeTeam(FAN, IDS);
  assert.deepEqual(teamIn({ graph, id }).members, [{ teammate: 'opus', count: 2, skills: ['tdd'] }, { teammate: 'debugger', count: 1, skills: ['debug'] }]);
  assert.deepEqual(graph.edges, [{ from: 'n1', to: id }, { from: id, to: 'n5' }]);
  assert.deepEqual(graph.nodes.map(idOf), ['n1', 'n5', id]);
});

test('the instructions of the steps become the instructions for the plan', () => {
  const { planner } = teamIn(makeTeam(FAN, IDS));
  assert.equal(planner.by, 'orchestrator');
  assert.match(planner.prompt, /opus with tdd: The parser\.\n.*opus with tdd: The page\./);
});

test('1 teammate with 2 skills is 1 member with both', () => {
  const graph = graphOf([step('n1', 'opus', 'tdd'), step('n2', 'opus', 'debug')]);
  assert.deepEqual(makeTeam(graph, ['n1', 'n2']).graph.nodes[0].team.members, [{ teammate: 'opus', count: 2, skills: ['tdd', 'debug'] }]);
});

const refusalFor = (first, second, pairs) => teamRefusal(graphOf([step('n1', 'opus', 'tdd', first), step('n2', 'opus', 'debug', second)], pairs), ['n1', 'n2']);

test('steps that cannot be a team give the reason', () => {
  assert.equal(refusalFor({}, {}), '');
  assert.match(refusalFor({}, {}, [['n1', 'n2']]), /debug \(n2\) starts after tdd \(n1\)\. Members of a team work at the same time\./);
  assert.match(refusalFor({ skills: ['a', 'b'] }, { skills: ['c', 'd'] }), /4 skills.*at most 3/);
  assert.match(refusalFor({ runs_on: { model: 'fable' } }, {}), /different models.*A team can hold a teammate only once/);
  assert.match(refusalFor({ instructions: 'x'.repeat(2100) }, { instructions: 'x'.repeat(2100) }), /4000 characters/);
  assert.match(refusalFor({ phase: '01' }, {}), /comes from the original/);
});

test('an orchestrator step cannot be a member', () => {
  const mixed = graphOf([step('n1', 'opus', 'tdd'), { id: 'n2', orchestrator: { prompt: '' }, x: 0, y: 0 }]);
  assert.match(teamRefusal(mixed, ['n1', 'n2']), /only steps with a skill/);
});

const numberedStep = (_, index) => step(`n${index}`, 'opus', 'tdd');
const THIRTEEN = Array.from({ length: 13 }, numberedStep);
test('more than 12 steps are refused', () => {
  assert.match(teamRefusal(graphOf(THIRTEEN), THIRTEEN.map(idOf)), /12 members is the most/);
});

test('a dependency through a step that is not selected is refused too', () => {
  const graph = graphOf([step('n1', 'opus', 'tdd'), step('n2', 'opus', 'plan'), step('n3', 'debugger', 'debug')], [['n1', 'n2'], ['n2', 'n3']]);
  assert.match(teamRefusal(graph, ['n1', 'n3']), /starts after/);
});

test('an approval and a second choice do not go into the team, and the page says so', () => {
  const graph = graphOf([step('n1', 'opus', 'tdd', { runs_on: { model: 'fable', approved: true }, fallback: { teammate: 'debugger' } })]);
  const { graph: next, notice } = makeTeam(graph, ['n1']);
  assert.deepEqual(next.nodes[0].team.members[0].runs_on, { model: 'fable' });
  assert.match(notice, /approve the model again/);
  assert.match(notice, /second choice/);
});

test('a step is marked and cleared again, and the last one leaves nothing', () => {
  assert.deepEqual(toggled(['n1'], 'n2'), ['n1', 'n2']);
  assert.deepEqual(toggled(['n1', 'n2'], 'n1'), ['n2']);
  assert.deepEqual(toggled(undefined, 'n1'), ['n1']);
});

const canWrite = () => true;
const viewWith = many => viewOf({ ...createStore(), ctx: { api: { canWrite } }, history: startHistory(FAN), selection: { node: many.at(-1), many } });

test('2 selected steps show their number with the action, and a refusal disables it', () => {
  assert.equal(marksMarkup(viewWith(['n2'])), '');
  assert.match(marksMarkup(viewWith(IDS)), /3 steps selected/);
  assert.doesNotMatch(marksMarkup(viewWith(IDS)), /id="wf-make-team"[^>]* disabled/);
  const refused = marksMarkup(viewWith(['n1', 'n2']));
  assert.match(refused, /starts after/);
  assert.match(refused, /id="wf-make-team"[^>]* disabled/);
});

test('the text list selects steps with boxes', () => {
  const outline = outlineMarkup(viewWith(['n2', 'n3']));
  assert.match(outline, /id="wf-mark-n2"[^>]* checked/);
  assert.doesNotMatch(outline, /id="wf-mark-n4"[^>]* checked/);
  assert.match(outline, /id="wf-text-make-team"/);
});
