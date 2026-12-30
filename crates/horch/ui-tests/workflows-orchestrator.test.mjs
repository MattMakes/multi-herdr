import assert from 'node:assert/strict';
import { test } from 'node:test';
import { worldMarkup } from '../ui/canvas/markup.js';
import { canvasModel } from '../ui/views/workflows/cards.js';
import { addNode, addWork, connect, emptyGraph } from '../ui/views/workflows/graph.js';
import { inspectorMarkup, outlineMarkup } from '../ui/views/workflows/panels.js';
import { fixedRows, pickerLabel, startOf } from '../ui/views/workflows/picker.js';
import { previewMarkup } from '../ui/views/workflows/share-panels.js';
import { change, createStore, learnChoices, learnLinks, loadStore, save, viewOf } from '../ui/views/workflows/store.js';

const PARTS = { skills: [{ id: 'tdd', description: '', teammates: ['opus'] }], teammates: [{ id: 'opus' }] };
const STEP = { skill: 'tdd', teammate: 'opus', x: 0, y: 0 };
const HOSTILE = '<img src=x onerror=alert(1)>';
const orchestrator = (prompt, more = {}) => ({ orchestrator: { prompt }, x: 360, y: 0, ...more });
const graphWith = prompt => ({ ...connect(addNode(addNode(emptyGraph(), STEP), orchestrator(prompt)), 'n1', 'n2').graph, name: 'Flow' });

const answer = value => async () => value;
const noStorage = { getItem: () => null, setItem() {}, removeItem() {} };
const canWrite = () => true;
const saveInto = (sent, problems) => async body => {
  sent.push(body);
  return { id: 'flow', revision: 'r1', problems, hints: [] };
};
async function storeWith(graph, problems = []) {
  const sent = [];
  const store = createStore();
  const api = { workflows: answer({ workflows: [] }), workflowParts: answer(PARTS), canWrite, saveWorkflow: saveInto(sent, problems), graphSkill: answer({ outgoing: [], incoming: [], teammates: [] }) };
  await loadStore(store, { api, storage: noStorage, state: { workflow: '' }, showWorkflow() {} });
  change(store, graph);
  store.selection = { node: 'n2' };
  return { store, sent };
}
const viewWith = async (graph, problems) => viewOf((await storeWith(graph, problems)).store);

test('the file holds only the keys of an orchestrator step', async () => {
  const { store, sent } = await storeWith(graphWith('Pick 1 design.'));
  await save(store);
  assert.deepEqual(sent[0].graph.nodes[1], { id: 'n2', orchestrator: { prompt: 'Pick 1 design.' }, x: 360, y: 0 });
});

test('no link of the skill graph and no model is asked for an orchestrator step', async () => {
  const { store } = await storeWith({ ...addNode(emptyGraph(), orchestrator('Pick.')), name: 'Flow' });
  assert.deepEqual([await learnLinks(store), await learnChoices(store)], [false, false]);
});

test('the card says its kind, its prompt and its ports, and has its own shape', async () => {
  const view = await viewWith(graphWith(`Pick 1 design. ${HOSTILE}`));
  const [, card] = canvasModel(view).nodes;
  assert.deepEqual([card.title, card.ports.in.label, card.ports.out.label], ['Orchestrator', 'Reports', 'Decision']);
  const markup = worldMarkup(canvasModel(view));
  assert.match(markup, /cv-node-orchestrator/);
  assert.match(markup, /Pick 1 design\./);
  assert.doesNotMatch(markup, /<img/);
});

test('an empty prompt shows at once, before a save, and 1 time after it', async () => {
  const view = await viewWith(graphWith(' '));
  assert.equal(canvasModel(view).nodes[1].isAlert, true);
  assert.match(canvasModel(view).nodes[1].foot, /No prompt yet/);
  const { store } = await storeWith(graphWith(''), [{ node: 'n2', text: 'write the prompt of the orchestrator' }]);
  await save(store);
  assert.equal(viewOf(store).problems.length, 1);
});

test('the panel has the prompt, what the step passes on and its links, and no teammate, skill or model', async () => {
  const panel = inspectorMarkup(await viewWith(graphWith(`Pick. ${HOSTILE}`)));
  const fields = [...panel.matchAll(/data-field="([^"]+)"/g)].map(match => match[1]).sort();
  assert.deepEqual(fields, ['link-in', 'link-out', 'prompt']);
  assert.match(panel, /A decision with reasons\. The next steps read it\./);
  assert.doesNotMatch(panel, /<img|undefined/);
});

test('the text list has the prompt and the actions of an orchestrator step', async () => {
  const outline = outlineMarkup(await viewWith(graphWith('Pick 1 design.')));
  assert.match(outline, /Orchestrator \(n2\)/);
  assert.match(outline, /Prompt: Pick 1 design\./);
  assert.match(outline, /id="wf-text-add-n2"/);
  assert.doesNotMatch(outline, /undefined|missing/);
});

test('the preview of an import shows the complete prompt as plain text, and the model of a step', () => {
  const graph = graphWith(`Pick. ${HOSTILE}`);
  const [step, ...others] = graph.nodes;
  const preview = previewMarkup({ graph: { ...graph, nodes: [{ ...step, runs_on: { model: 'fable' } }, ...others] }, problems: [], hints: [] }, []);
  assert.match(preview, /Pick\. &lt;img src=x/);
  assert.match(preview, /Runs on Fable\./);
  assert.doesNotMatch(preview, /<img|undefined/);
});

test('the list to add starts with the orchestrator, also when a person types its word', () => {
  const start = startOf({ parts: { skills: [{ id: 'tdd', description: '' }] }, known: new Map() }, null, true);
  assert.equal(start.groups[0].rows[0].id, 'Orchestrator');
  assert.equal(fixedRows('decide')[0].kind, 'orchestrator');
  assert.deepEqual(fixedRows('tdd'), []);
  assert.equal(pickerLabel({ name: 'tdd (n1)', side: 'out' }), 'Add after tdd (n1)');
});

const groupTitle = ({ title }) => title;
test('a list that only adds a skill to a step has no orchestrator', () => {
  const start = startOf({ parts: { skills: [{ id: 'tdd', description: '' }] }, known: new Map() }, null, false);
  assert.deepEqual(start.groups.map(groupTitle), ['Skills']);
});

test('an orchestrator step that is added after a step is linked and beside it', () => {
  const near = { id: 'n1', side: 'out', isWire: false };
  const graph = addWork(addNode(emptyGraph(), STEP), { orchestrator: { prompt: '' } }, { near, spot: { x: 0, y: 0 } }, 'out');
  assert.deepEqual(graph.edges, [{ from: 'n1', to: 'n2' }]);
  assert.deepEqual([graph.nodes[1].x, graph.nodes[1].y], [360, 0]);
});
