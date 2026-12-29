import assert from 'node:assert/strict';
import { test } from 'node:test';
import { ApiError } from '../ui/api.js';
import { NODE_H, freePlace } from '../ui/canvas/layout.js';
import { worldMarkup } from '../ui/canvas/markup.js';
import { fitted, opening } from '../ui/canvas/viewport.js';
import { canvasModel } from '../ui/views/workflows/cards.js';
import { addNode, connect, emptyGraph } from '../ui/views/workflows/graph.js';
import { startHistory } from '../ui/views/workflows/history.js';
import { knownLink, suggestionGroups } from '../ui/views/workflows/links.js';
import { inspectorMarkup, listMarkup, outlineMarkup, toolbarMarkup } from '../ui/views/workflows/panels.js';
import { linkedTeammates } from '../ui/views/workflows/parts.js';
import { change, createStore, discard, graphOf, hintsOf, isDirty, loadStore, openWorkflow, overwrite, problemsOf, save, startNew } from '../ui/views/workflows/store.js';

const HOSTILE = '<img src=x onerror=alert(1)>';
const SIZE = { width: 800, height: 560 };
const edge = (from, to, type) => ({ from, to, type, reason: `${from} ${type} ${to}` });
const TDD = {
  outgoing: [edge('tdd', 'check', 'composes_with'), edge('tdd', 'debug', 'depends_on'), edge('tdd', 'spec', 'similar_to'), edge('tdd', 'ship', 'conflicts_with')],
  incoming: [edge('plan', 'tdd', 'depends_on')], teammates: []
};
const node = (skill, place = {}) => ({ skill, teammate: 'opus', x: 0, y: 0, ...place });
const twoNodes = () => connect(addNode(addNode(emptyGraph(), node('tdd')), node('check', { x: 400 })), 'n1', 'n2').graph;
const named = (name, graph = twoNodes()) => ({ ...graph, name });

const PARTS = { skills: [{ id: 'tdd', description: 'Test first', teammates: ['zoe', 'amy', 'bob'] }, { id: 'check', description: '', teammates: ['opus'] }], teammates: [] };
const ON_DISK = { source: 'yours', revision: 'r1', problems: [], hints: [], graph: { ...named('Ship'), id: 'ship' } };
const ROW = { id: 'ship', name: 'Ship', description: '', source: 'yours', nodes: 2, problems: 0 };

class Memory {
  kept = new Map();

  getItem(key) {
    return this.kept.get(key) ?? null;
  }

  setItem(key, value) {
    this.kept.set(key, value);
  }

  removeItem(key) {
    this.kept.delete(key);
  }
}

const SAVED = { id: 'made-by-server', revision: 'r2', problems: [], hints: [] };
const always = value => async () => value;
async function recordSave(sent, answer, body) {
  sent.push(body);
  return answer(body);
}

const ROUTES = { list: [], disk: ON_DISK, parts: PARTS, links: TDD, save: always(SAVED) };
const diskAt = revision => ({ ...ON_DISK, revision });
const yes = () => true;
const readsOf = routes => ({
  workflows: always({ workflows: routes.list }), workflowParts: always(routes.parts), workflow: always(routes.disk), graphSkill: always(routes.links)
});
function contextWith(changes = {}, storage = new Memory()) {
  const routes = { ...ROUTES, ...changes };
  const sent = [];
  return { api: { ...readsOf(routes), canWrite: yes, saveWorkflow: recordSave.bind(null, sent, routes.save) }, storage, sent };
}

async function storeWith(ctx) {
  const store = createStore();
  await loadStore(store, ctx);
  return store;
}

async function storeWithGraph(routes) {
  const ctx = contextWith(routes);
  const store = await storeWith(ctx);
  change(store, named('My flow'));
  return { store, ctx };
}

const refuse = (status, message) => () => {
  throw new ApiError(message, status);
};

const inTurn = (...answers) => body => answers.shift()(body);

const placeOfRow = row => [row.id, row.place];
const groupParts = ({ title, rows }) => [title, rows.map(placeOfRow)];

test('a skill suggests what goes well, what it needs first and what replaces it', () => {
  const groups = suggestionGroups(TDD, 'out').map(groupParts);
  assert.deepEqual(groups, [['Goes well with', [['check', 'out'], ['plan', 'out']]], ['Needs first', [['debug', 'in']]], ['Instead of', [['spec', 'replace']]]]);
});

test('a wire shows its link of the skill graph in both directions and nothing without one', () => {
  const known = new Map([['tdd', TDD]]);
  assert.match(knownLink(known, 'tdd', 'check'), /tdd composes_with check/);
  assert.match(knownLink(known, 'check', 'tdd'), /tdd composes_with check/);
  assert.equal(knownLink(known, 'tdd', 'unknown'), '');
});

test('the teammate that links the skill most strongly comes first', () => {
  const known = new Map([['tdd', { teammates: [{ teammate: 'amy', strength: 'weak', class: 'gating' }, { teammate: 'zoe', strength: 'strong', class: 'gating' }, { teammate: 'gone', strength: 'strong', class: 'gating' }] }]]);
  assert.deepEqual(linkedTeammates(PARTS, known, 'tdd'), ['zoe', 'amy', 'bob']);
});

test('the first save sends no revision and takes the id from the answer', async () => {
  const { store, ctx } = await storeWithGraph();
  assert.equal(await save(store), true);
  assert.equal(ctx.sent[0].revision, null);
  assert.equal(store.id, 'made-by-server');
  assert.equal(isDirty(store), false);
});

test('a rename keeps the id and sends the revision that was opened', async () => {
  const ctx = contextWith({ list: [ROW] });
  const store = await storeWith(ctx);
  change(store, { ...graphOf(store), name: 'Other name' });
  await save(store);
  assert.equal(ctx.sent[0].graph.id, 'ship');
  assert.equal(ctx.sent[0].revision, 'r1');
});

test('a change on disk gives a conflict that keeps the changes, and replacing sends the new revision', async () => {
  const ctx = contextWith({ list: [ROW], save: inTurn(refuse(409, 'changed'), always(SAVED)) });
  const store = await storeWith(ctx);
  change(store, { ...graphOf(store), name: 'Mine' });
  assert.equal(await save(store), false);
  assert.equal(store.status, 'conflict');
  assert.equal(graphOf(store).name, 'Mine');
  ctx.api.workflow = always(diskAt('r9'));
  await overwrite(store);
  assert.equal(ctx.sent[1].revision, 'r9');
});

test('a name that the server refuses shows its reason at the name field', async () => {
  const { store } = await storeWithGraph({ save: refuse(400, 'the name is taken') });
  await save(store);
  assert.deepEqual([store.field, store.message], ['name', 'the name is taken']);
});

const refusedField = async name => {
  const { store, ctx } = await storeWithGraph({ list: [{ ...ROW, name: 'SHIP' }] });
  startNew(store);
  change(store, named(name));
  return [await save(store), store.field, ctx.sent.length];
};

test('a missing, a reserved and a taken name are refused before the server is asked', async () => {
  const answers = await Promise.all([' ', '???', 'wf-mine', 'ship'].map(refusedField));
  assert.deepEqual(answers, Array(4).fill([false, 'name', 0]));
});

test('unsaved work comes back in a new page and a discard forgets it', async () => {
  const storage = new Memory();
  change(await storeWith(contextWith({}, storage)), named('Half done'));
  const back = await storeWith(contextWith({}, storage));
  assert.equal(graphOf(back).name, 'Half done');
  assert.equal(isDirty(back), true);
  discard(back);
  assert.equal(graphOf(await storeWith(contextWith({}, storage))).name, '');
});

test('a problem and a hint leave a node when the node changes', async () => {
  const marks = [{ node: 'n1', text: 'bad' }, { node: null, text: 'all' }];
  const ctx = contextWith({ list: [ROW], disk: { ...ON_DISK, problems: marks, hints: marks } });
  const store = await storeWith(ctx);
  assert.equal(problemsOf(store).length, 2);
  change(store, { ...graphOf(store), nodes: graphOf(store).nodes.map(item => ({ ...item, teammate: 'zoe' })) });
  assert.deepEqual([problemsOf(store), hintsOf(store)], [[marks[1]], [marks[1]]]);
});

test('opening another workflow drops the place and the zoom of the last one', async () => {
  const store = await storeWith(contextWith({ list: [ROW] }));
  store.viewport = { x: 9, y: 9, zoom: 2 };
  await openWorkflow(store, 'ship');
  assert.equal(store.viewport, null);
});

const hostileNode = item => ({ ...item, skill: HOSTILE, teammate: HOSTILE, instructions: HOSTILE });
function hostileView() {
  const graph = { ...twoNodes(), name: HOSTILE, description: HOSTILE, nodes: twoNodes().nodes.map(hostileNode) };
  const marks = [{ node: 'n1', text: HOSTILE }];
  const list = [{ ...ROW, name: HOSTILE }];
  return { ...createStore(), graph, parts: PARTS, problems: marks, hints: marks, list, isEditable: true, isWritable: true, history: startHistory(graph), isDirty: true };
}
const panelFor = view => selection => inspectorMarkup({ ...view, selection });

test('no text of a graph becomes markup', () => {
  const view = hostileView();
  const panels = [null, { node: 'n1' }, { edge: { from: 'n1', to: 'n2' } }].map(panelFor(view));
  const markup = [worldMarkup(canvasModel(view)), listMarkup(view), toolbarMarkup(view), outlineMarkup(view), ...panels].join('');
  assert.doesNotMatch(markup, /<img/);
  assert.match(markup, /&lt;img/);
});

const columnAt = (_, index) => ({ id: `n${index}`, x: index * 400, y: 0 });
const chain = length => Array.from({ length }, columnAt);

test('few nodes open at 100 percent from their start', () => {
  assert.deepEqual(opening(chain(5), SIZE), { zoom: 1, x: 48, y: 210 });
});

test('a long graph opens readable from its start and fit shows the whole of it', () => {
  assert.deepEqual(opening(chain(12), SIZE), { zoom: 0.75, x: 48, y: 227.5 });
  assert.ok(fitted(chain(12), SIZE).zoom < 0.75);
});

test('a new node never covers a node that is present', () => {
  const nodes = [{ x: 0, y: 0 }, { x: 100, y: 180 }];
  const place = freePlace(nodes, { x: 20, y: 20 });
  assert.ok(nodes.every(item => Math.abs(item.y - place.y) >= NODE_H));
  assert.deepEqual(freePlace(nodes, { x: 600, y: 0 }), { x: 600, y: 0 });
});
