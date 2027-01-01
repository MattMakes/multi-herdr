import assert from 'node:assert/strict';
import { test } from 'node:test';
import { worldMarkup } from '../ui/canvas/markup.js';
import { canvasModel } from '../ui/views/workflows/cards.js';
import { addNode, connect, emptyGraph } from '../ui/views/workflows/graph.js';
import { inspectorMarkup, outlineMarkup } from '../ui/views/workflows/panels.js';
import { fixedRows } from '../ui/views/workflows/picker.js';
import { previewMarkup } from '../ui/views/workflows/share-panels.js';
import { change, createStore, loadStore, save, viewOf } from '../ui/views/workflows/store.js';
import { addMember, changeCount, dropMember, newTeam, openSize, setAtLeast, setCombine, setPlanner, setRange, setWay } from '../ui/views/workflows/team.js';

const HOSTILE = '<img src=x onerror=alert(1)>';
const PARTS = {
  skills: [{ id: 'tdd', description: '', category: 'testing', teammates: ['opus'] }],
  teammates: ['opus', 'researcher', 'debugger', 'technical-writer'].map(id => ({ id }))
};
const TEAM = {
  goal: 'Build it.', way: 'split', planner: { by: 'orchestrator' },
  members: [{ teammate: 'opus', count: 2, up_to: 4, skills: ['tdd'] }, { teammate: 'debugger', count: 1 }]
};
const team = changes => ({ team: { ...TEAM, ...changes }, x: 360, y: 0 });
const STEP = { skill: 'tdd', teammate: 'opus', x: 0, y: 0 };
const graphWith = changes => ({ ...connect(addNode(addNode(emptyGraph(), STEP), team(changes)), 'n1', 'n2').graph, name: 'Flow' });

const answer = value => async () => value;
const noStorage = { getItem: () => null, setItem() {}, removeItem() {} };
const canWrite = () => true;
const saveInto = sent => async body => {
  sent.push(body);
  return { id: 'flow', revision: 'r1', problems: [], hints: [] };
};
async function storeWith(graph, selection = { node: 'n2' }) {
  const sent = [];
  const store = createStore();
  const api = { workflows: answer({ workflows: [] }), workflowParts: answer(PARTS), canWrite, saveWorkflow: saveInto(sent) };
  await loadStore(store, { api, storage: noStorage, state: { workflow: '' }, showWorkflow() {} });
  change(store, graph);
  store.selection = selection;
  return { store, sent };
}
const viewWith = async (graph, selection) => viewOf((await storeWith(graph, selection)).store);
const fieldsOf = markup => [...new Set([...markup.matchAll(/data-field="([^"]+)"/g)].map(match => match[1]))].sort();

test('the file holds only the keys of the contract, and never what the server only tells', async () => {
  const { store, sent } = await storeWith(graphWith({ reports_only: true, at_least: 2, members: [{ teammate: 'opus', count: 2, skills: [], runs_on: undefined }] }));
  await save(store);
  assert.deepEqual(sent[0].graph.nodes[1], {
    id: 'n2', team: { goal: 'Build it.', members: [{ teammate: 'opus', count: 2 }], way: 'split', planner: { by: 'orchestrator' }, at_least: 2 }, x: 360, y: 0
  });
});

test('the same task has no planner, a split has one, and each change says so', () => {
  const same = setWay(TEAM, 'same');
  assert.deepEqual(same.team.planner, { by: 'nobody' });
  assert.match(same.notice, /Nobody plans/);
  const split = setWay(same.team, 'split');
  assert.deepEqual(split.team.planner, { by: 'orchestrator' });
  assert.match(split.notice, /The orchestrator plans/);
});

test('nobody plans a split only as the same task, and a planner brings the split back', () => {
  const nobody = setPlanner(TEAM, 'nobody', 'opus');
  assert.equal(nobody.team.way, 'same');
  assert.equal(setPlanner(nobody.team, 'lead', 'opus').team.way, 'split');
  assert.equal(setPlanner({ ...TEAM, way: 'together' }, 'nobody', 'opus').team.way, 'together');
});

const upTo = member => member.up_to;
test('when nobody plans, each number is fixed and the page says it', () => {
  const { team: next, notice } = setPlanner(TEAM, 'nobody', 'opus');
  assert.deepEqual(next.members.map(upTo), [undefined, undefined]);
  assert.match(notice, /numbers are fixed/);
});

test('a lead gets a teammate, and the text of the orchestrator leaves with it', () => {
  assert.deepEqual(setPlanner({ ...TEAM, planner: { by: 'orchestrator', prompt: 'x' } }, 'lead', 'opus').team.planner, { by: 'lead', teammate: 'opus' });
});

test('the number of a member stays between 1 and the end of its range', () => {
  assert.equal(changeCount(TEAM, 1, -1).members[1].count, 1);
  assert.deepEqual(changeCount(changeCount(TEAM, 0, 1), 0, 1).members[0], { teammate: 'opus', count: 4, up_to: undefined, skills: ['tdd'] });
  assert.equal(setRange(TEAM, 1, 3).members[1].up_to, 3);
  assert.equal(setRange(TEAM, 0, 0).members[0].up_to, undefined);
  assert.equal(setRange(TEAM, 1, 1).members[1].up_to, undefined);
});

test('a new member is a teammate that the team does not have', () => {
  assert.equal(addMember(TEAM, ['opus', 'debugger', 'researcher']).members[2].teammate, 'researcher');
  assert.deepEqual(dropMember(TEAM, 0).members, [{ teammate: 'debugger', count: 1 }]);
});

test('waiting for all leaves no key, and combining has a teammate', () => {
  assert.equal(setAtLeast({ ...TEAM, at_least: 2 }, 0).at_least, undefined);
  assert.deepEqual(setCombine(TEAM, 'technical-writer').combine, { teammate: 'technical-writer' });
  assert.equal(setCombine(setCombine(TEAM, 'opus'), '').combine, undefined);
});

test('a new team after a step has 3 of its teammate and a lead, and without a step the orchestrator plans', () => {
  const after = newTeam(STEP, PARTS);
  assert.deepEqual([after.members, after.planner], [[{ teammate: 'opus', count: 3, skills: ['tdd'] }], { by: 'lead', teammate: 'opus' }]);
  assert.deepEqual([newTeam(null, PARTS).members[0].teammate, newTeam(null, PARTS).planner.by], ['researcher', 'orchestrator']);
});

const crewOfSix = (...members) => ({ way: 'split', planner: { by: 'orchestrator' }, members });
test('an open team is only as high as its rows, and a third line makes its own row higher', () => {
  const plain = openSize(crewOfSix({ teammate: 'opus', count: 6 }));
  const withModel = openSize(crewOfSix({ teammate: 'opus', count: 5 }, { teammate: 'debugger', count: 1, runs_on: { model: 'sol' } }));
  assert.deepEqual(plain, { w: 500, h: 374 });
  assert.equal(withModel.h - plain.h, 18);
});

test('a closed team shows each kind with its number, how it works and who plans', async () => {
  const card = canvasModel(await viewWith(graphWith())).nodes[1];
  assert.equal(card.note, '3 to 5 members');
  assert.equal(card.ports.out.label, '3 to 5 reports');
  assert.match(card.foot, /2 to 4 ×/);
  assert.match(card.foot, /debugger/);
  assert.match(card.foot, /Splits the goal/);
  assert.match(card.foot, /Planned by the orchestrator/);
  assert.equal(card.w, 332);
});

test('an open team shows each member, also the ones that the planner can add, and pushes its neighbor', async () => {
  const graph = connect(addNode(graphWith(), { ...STEP, x: 760 }), 'n2', 'n3').graph;
  const { store } = await storeWith(graph);
  store.openTeams.add('n2');
  const [, open, next] = canvasModel(viewOf(store)).nodes;
  assert.equal([...open.foot.matchAll(/data-wf="role"/g)].length, 5);
  assert.equal([...open.foot.matchAll(/is-maybe/g)].length, 2);
  assert.equal(next.x, 760 + open.w - 332);
  assert.equal(store.history.present.nodes[2].x, 760);
});

test('a missing goal and a team with no members show at once', async () => {
  const problemsIn = async changes => (await viewWith(graphWith(changes))).problems.map(problem => problem.text);
  assert.deepEqual(await problemsIn({ goal: '' }), ['write the goal of the team']);
  assert.deepEqual(await problemsIn({ members: [] }), ['add a member to the team']);
  assert.deepEqual(await problemsIn({}), []);
});

test('the panel of a team has each of its choices, and the panel of a member has no second choice', async () => {
  assert.deepEqual(fieldsOf(inspectorMarkup(await viewWith(graphWith()))), ['at-least', 'end', 'goal', 'link-in', 'link-out', 'plan-text', 'planner', 'way']);
  const member = inspectorMarkup(await viewWith(graphWith(), { node: 'n2', role: '0' }));
  assert.deepEqual(fieldsOf(member), ['range', 'teammate', 'up-to']);
  assert.match(member, /data-wf="back-to-team"/);
  assert.doesNotMatch(member, /If that is not available/);
});

test('a member with its own model says which teammate takes over', async () => {
  const members = [{ teammate: 'opus', count: 1, runs_on: { model: 'gpt-6', harness: 'codex' } }];
  const { store } = await storeWith(graphWith({ members }), { node: 'n2', role: '0' });
  store.choices.set('opus', { default: { harness: 'claude', model: 'opus', effort: 'high' }, fallback: 'codex-sol', harnesses: [] });
  assert.match(inspectorMarkup(viewOf(store)), /When this model is not available, codex-sol takes over\./);
});

async function assertHasSecondChoiceAndText(role) {
  const graph = graphWith({ planner: { by: 'lead', teammate: 'opus' }, combine: { teammate: 'debugger' } });
  const panel = inspectorMarkup(await viewWith(graph, { node: 'n2', role }));
  assert.match(panel, /If that is not available/);
  assert.ok(fieldsOf(panel).includes('instructions'));
}
test('a lead has a second choice and an optional text', () => assertHasSecondChoiceAndText('planner'));
test('a combiner has a second choice and an optional text', () => assertHasSecondChoiceAndText('combine'));

test('the texts of a team are plain text in the card, the panel, the text list and the preview', async () => {
  const graph = graphWith({ goal: HOSTILE, planner: { by: 'orchestrator', prompt: HOSTILE }, combine: { teammate: 'opus', instructions: HOSTILE } });
  const view = await viewWith(graph);
  const all = [worldMarkup(canvasModel(view)), inspectorMarkup(view), outlineMarkup(view), previewMarkup({ graph, problems: [], hints: [] }, [])];
  all.forEach(markup => assert.doesNotMatch(markup, /<img|undefined|\[object/));
  assert.equal([...all[3].matchAll(/&lt;img/g)].length, 3);
});

test('the text list says the members, who plans, what happens at the end, and opens each member', async () => {
  const outline = outlineMarkup(await viewWith(graphWith({ combine: { teammate: 'opus' }, at_least: 2 })));
  assert.match(outline, /2 to 4 × opus with tdd/);
  assert.match(outline, /Planned by the orchestrator/);
  assert.match(outline, /opus combines the reports/);
  assert.match(outline, /goes on with at least 2/);
  assert.match(outline, /id="wf-text-n2-0"/);
});

const firstKind = word => fixedRows(word)[0]?.kind;
test('the words of a swarm find the team', () => {
  assert.deepEqual(['swarm', 'fan out', 'parallel', 'team'].map(firstKind), ['team', 'team', 'team', 'team']);
});
