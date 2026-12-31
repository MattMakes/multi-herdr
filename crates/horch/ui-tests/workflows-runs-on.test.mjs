import assert from 'node:assert/strict';
import { test } from 'node:test';
import { canvasModel } from '../ui/views/workflows/cards.js';
import { addNode, emptyGraph, updateNode } from '../ui/views/workflows/graph.js';
import { inspectorMarkup, outlineMarkup } from '../ui/views/workflows/panels.js';
import { approve, chooseEffort, chooseModel, chooseTeammate, chosenText, goToDefault, modelName } from '../ui/views/workflows/runs-on.js';
import { change, createStore, learnChoices, loadStore, problemsOf, save, viewOf } from '../ui/views/workflows/store.js';

const RESERVED = 'fable is of the reserved tier fable, so it needs the approval of the operator';
const MONEY = 'pay can cost money outside your subscription';
const model = (name, efforts, needs_approval = null) => ({ model: name, efforts, needs_approval });
const OPUS = {
  teammate: 'opus', default: { harness: 'claude', model: 'opus', effort: 'max' }, fallback: 'codex-sol',
  harnesses: [
    { harness: 'claude', problem: null, unlisted: null, falls_away: [], models: [model('opus', ['high', 'max']), model('fable', ['high', 'max'], RESERVED)] },
    { harness: 'codex', problem: null, unlisted: null, falls_away: ['the hooks of this teammate', 'the MCP server godot'], models: [model('gpt-6', ['low', 'medium']), model('org/pay', ['low'], MONEY)] },
    { harness: 'pi', problem: 'pi is not on this computer; install it', unlisted: null, falls_away: [], models: [] },
    { harness: 'opencode', problem: null, unlisted: 'opencode gave no answer', falls_away: [], models: [] }
  ]
};
const SOL = { teammate: 'codex-sol', default: { harness: 'codex', model: 'gpt-6', effort: 'medium' }, fallback: null, harnesses: OPUS.harnesses };
const CHOICES = new Map([['opus', OPUS], ['codex-sol', SOL]]);
const STEP = { skill: 'tdd', teammate: 'opus', x: 0, y: 0 };
const graphWith = fields => ({ ...addNode(emptyGraph(), { ...STEP, ...fields }), name: 'Flow' });

const PARTS = { skills: [{ id: 'tdd', description: '', teammates: ['opus'] }], teammates: [{ id: 'opus' }, { id: 'codex-sol' }] };
const noStorage = { getItem: () => null, setItem() {}, removeItem() {} };
const answer = value => async () => value;
const choicesFor = asked => async teammate => {
  asked.push(teammate);
  return CHOICES.get(teammate) ?? Promise.reject(new Error('no such teammate'));
};
async function storeWith(fields, problems = []) {
  const [sent, asked] = [[], []];
  const store = createStore();
  const api = {
    workflows: answer({ workflows: [] }), workflowParts: answer(PARTS), canWrite: () => true, workflowChoices: choicesFor(asked),
    saveWorkflow: async body => {
      sent.push(body);
      return { id: 'flow', revision: 'r1', problems, hints: [] };
    }
  };
  await loadStore(store, { api, storage: noStorage, state: { workflow: '' }, showWorkflow() {} });
  change(store, graphWith(fields));
  return { store, sent, asked };
}
async function panelWith(fields) {
  const { store } = await storeWith(fields);
  store.selection = { node: 'n1' };
  await learnChoices(store);
  return inspectorMarkup(viewOf(store));
}

test('a chosen model names its harness, and a harness with an effort that is not there gets another one and says so', () => {
  const { worker, notice } = chooseModel(OPUS, STEP, 'run', 'codex/gpt-6');
  assert.deepEqual(worker.runs_on, { harness: 'codex', model: 'gpt-6', effort: 'medium' });
  assert.match(notice, /Codex has no effort “max” for GPT-6\. The effort is now medium\./);
});

test('a model id with a slash stays complete', () => {
  assert.equal(chooseModel(OPUS, STEP, 'run', 'codex/org/pay').worker.runs_on.model, 'org/pay');
});

test('the choice of a reserved model is the approval, and the next model needs its own', () => {
  const { worker } = chooseModel(OPUS, STEP, 'run', 'claude/fable');
  assert.deepEqual(worker.runs_on, { harness: 'claude', model: 'fable', approved: true });
  assert.deepEqual(chooseModel(OPUS, worker, 'run', 'claude/opus').worker.runs_on, { harness: 'claude', model: 'opus' });
});

test('an effort alone keeps the default model, and the default effort leaves nothing behind', () => {
  const worker = chooseEffort(STEP, 'run', 'high');
  assert.deepEqual(worker.runs_on, { effort: 'high' });
  assert.equal(chooseEffort(worker, 'run', '').runs_on, undefined);
});

test('a choice for the second teammate goes into the fallback and does not touch the first', () => {
  const { worker } = chooseModel(SOL, { ...STEP, runs_on: { effort: 'high' } }, 'alt', 'claude/fable');
  assert.deepEqual(worker.runs_on, { effort: 'high' });
  assert.deepEqual(worker.fallback, { runs_on: { harness: 'claude', model: 'fable', effort: 'high', approved: true } });
  assert.equal(goToDefault(worker, 'alt').fallback, undefined);
});

test('a new teammate drops the model of the old one, and the approval with it', () => {
  const before = { ...STEP, runs_on: { harness: 'claude', model: 'fable', approved: true }, fallback: { runs_on: { model: 'fable', approved: true } } };
  const after = chooseTeammate(before, 'run', 'codex-sol');
  assert.deepEqual([after.teammate, after.runs_on, after.fallback], ['codex-sol', undefined, undefined]);
  assert.deepEqual(chooseTeammate(before, 'alt', 'codex-sol').fallback, { teammate: 'codex-sol' });
});

test('an approval can be given to a model that the file already names', () => {
  const imported = { ...STEP, runs_on: { model: 'fable' } };
  assert.deepEqual(approve(imported, 'run').runs_on, { model: 'fable', approved: true });
});

test('the text of a choice fills in the default of the teammate', () => {
  assert.equal(chosenText(OPUS, { effort: 'high' }), 'Claude · Opus · high');
  assert.equal(chosenText(OPUS, { harness: 'codex', model: 'gpt-6' }), 'Codex · GPT-6 · max');
  assert.equal(chosenText(undefined, { model: 'gpt-6' }), 'GPT-6');
});

test('a model has the name that people use, and an id with a slash stays as it is', () => {
  assert.deepEqual(['sol', 'gemini-pro', 'gpt-6.2-sol', 'org/pay', undefined].map(modelName), ['Sol', 'Gemini Pro', 'GPT-6.2 Sol', 'org/pay', '']);
  assert.deepEqual(['claude-opus-5-6', 'claude-opus-5', 'gemini-3-pro'].map(modelName), ['Opus 5.6', 'Opus 5', 'Gemini 3 Pro']);
});

test('the file on disk holds the choice, and a step with no choice holds no new key', async () => {
  const { store, sent } = await storeWith({ runs_on: { model: 'sonnet' }, fallback: { teammate: 'codex-sol' } });
  await save(store);
  assert.deepEqual([sent[0].graph.nodes[0].runs_on, sent[0].graph.nodes[0].fallback], [{ model: 'sonnet' }, { teammate: 'codex-sol' }]);
  change(store, graphWith({ x: 40 }));
  await save(store);
  assert.deepEqual(Object.keys(sent[1].graph.nodes[0]).sort(), ['id', 'skill', 'teammate', 'x', 'y']);
});

test('a problem of the save leaves when the model changes', async () => {
  const { store } = await storeWith({ runs_on: { model: 'fable' } }, [{ node: 'n1', text: 'needs approval' }]);
  await save(store);
  assert.equal(problemsOf(store).length, 1);
  change(store, updateNode(store.history.present, 'n1', { runs_on: { model: 'fable', approved: true } }));
  assert.equal(problemsOf(store).length, 0);
});

test('the choices of a teammate are asked 1 time, also for the second teammate', async () => {
  const { store, asked } = await storeWith({});
  store.selection = { node: 'n1' };
  assert.equal(await learnChoices(store), true);
  assert.equal(await learnChoices(store), false);
  assert.deepEqual(asked, ['opus', 'codex-sol']);
});

test('only a card with a choice has a line for it, and it is higher', async () => {
  const cardFor = async fields => canvasModel(viewOf((await storeWith(fields)).store)).nodes[0];
  const [plain, chosen] = [await cardFor({}), await cardFor({ runs_on: { harness: 'codex', model: 'gpt-6' } })];
  assert.doesNotMatch(plain.foot, /cv-runs/);
  assert.match(chosen.foot, /Codex · GPT-6/);
  assert.match(chosen.label, /runs on Codex · GPT-6/);
  assert.equal(chosen.h - plain.h, 28);
});

test('the list has 1 group for each harness, marks a reserved model and disables a harness with a problem', async () => {
  const panel = await panelWith({});
  assert.match(panel, /<option value="claude\/fable">Claude · Fable · reserved, choosing it is your approval<\/option>/);
  assert.match(panel, /<option value="codex\/org\/pay">Codex · org\/pay · reserved, can cost money, choosing it is your approval<\/option>/);
  assert.match(panel, /<option disabled>Pi: pi is not on this computer; install it<\/option>/);
  assert.match(panel, /Default \(Claude · Opus\)/);
  assert.match(panel, /<optgroup label="Opencode"><option disabled>Some models can be missing: opencode gave no answer<\/option><\/optgroup>/);
});

test('a remark on a model that is not chosen stands only in the list', async () => {
  const outside = (await panelWith({})).replace(/<select[\s\S]*?<\/select>/g, '');
  assert.doesNotMatch(outside, /reserved|cost money|missing|Without on/);
});

test('a reserved model without an approval says so and has a button, and an approved one says that it is approved', async () => {
  const [open, approved] = [await panelWith({ runs_on: { model: 'fable' } }), await panelWith({ runs_on: { model: 'fable', approved: true } })];
  assert.match(open, /is not approved/);
  assert.match(open, /data-wf="approve"/);
  assert.doesNotMatch(approved, /data-wf="approve"/);
  assert.match(approved, /Fable is a reserved model\. This choice is your approval/);
  assert.match(approved, /selected>Claude · Fable · reserved<\/option>/);
});

test('a missing approval is said 1 time, and other problems of the step stay', async () => {
  const approval = 'Runs on, primary opus: fable is of the reserved tier fable, so it needs the approval of the operator; choose another model';
  const { store } = await storeWith({ runs_on: { model: 'fable' } }, [{ node: 'n1', text: approval }, { node: 'n1', text: 'the link is wrong' }]);
  await save(store);
  store.selection = { node: 'n1' };
  await learnChoices(store);
  const panel = inspectorMarkup(viewOf(store));
  assert.doesNotMatch(panel, /needs the approval of the operator/);
  assert.match(panel, /Fable is a reserved model and it is not approved/);
  assert.match(panel, /The link is wrong/);
  assert.match(outlineMarkup(viewOf(store)), /needs the approval of the operator/);
});

test('a choice shows what falls away, and 2 choices on 1 harness give a warning', async () => {
  const panel = await panelWith({ runs_on: { harness: 'codex', model: 'gpt-6', effort: 'low' } });
  assert.match(panel, /Without on Codex: the hooks of this teammate, the MCP server godot\./);
  assert.match(panel, /Both choices use Codex\. When Codex is not available, this step cannot start\./);
  assert.doesNotMatch(await panelWith({}), /Both choices use|Without on/);
});

test('a model that is not in the list stays selected and says that it is not here', async () => {
  assert.match(await panelWith({ runs_on: { harness: 'codex', model: 'old-1' } }), /<option value="codex\/old-1" selected>Codex · Old 1 \(not here\)<\/option>/);
});

test('choices that do not load show the reason and a button to ask again', async () => {
  const panel = await panelWith({ teammate: 'gone' });
  assert.match(panel, /The models did not load: No such teammate\./);
  assert.match(panel, /data-wf="ask-again"/);
});

test('the text list says the choice', async () => {
  const { store } = await storeWith({ runs_on: { harness: 'codex', model: 'gpt-6' } });
  assert.match(outlineMarkup(viewOf(store)), /Runs on Codex · GPT-6/);
});

const PI_CHOICES = {
  teammate: 'pi',
  default: { harness: 'pi', model: null, effort: 'low' },
  fallback: null,
  harnesses: [
    {
      harness: 'pi',
      problem: null,
      unlisted: null,
      falls_away: [],
      models: [
        { model: 'localbox/m-local', efforts: ['low'], needs_approval: null, locality: 'local' },
        { model: 'cloudbox/m-free', efforts: ['low'], needs_approval: null, locality: 'remote' },
        { model: 'cloudbox/m-paid', efforts: ['low'], needs_approval: MONEY, locality: 'remote' },
      ],
    },
  ],
};

const PI_FIXTURE = {
  load: {
    api: {
      workflows: answer({ workflows: [] }),
      workflowParts: answer({ skills: [{ id: 'tdd', description: '', teammates: ['pi'] }], teammates: [{ id: 'pi' }] }),
      canWrite: () => true,
      workflowChoices: answer(PI_CHOICES),
      saveWorkflow: async () => ({ id: 'flow', revision: 'r1', problems: [], hints: [] }),
    },
    storage: noStorage,
    state: { workflow: '' },
    showWorkflow() {},
  },
  step: { skill: 'tdd', teammate: 'pi', x: 0, y: 0 },
};

async function piPanel() {
  const store = createStore();
  await loadStore(store, PI_FIXTURE.load);
  change(store, { ...addNode(emptyGraph(), PI_FIXTURE.step), name: 'Flow' });
  store.selection = { node: 'n1' };
  await learnChoices(store);
  return inspectorMarkup(viewOf(store));
}

test('pi models show local or remote and remote paid models keep the cost remark', async () => {
  const panel = await piPanel();
  assert.match(panel, /<option value="pi\/localbox\/m-local">Pi · localbox\/m-local · local<\/option>/);
  assert.match(panel, /<option value="pi\/cloudbox\/m-free">Pi · cloudbox\/m-free · remote<\/option>/);
  assert.match(panel, /<option value="pi\/cloudbox\/m-paid">Pi · cloudbox\/m-paid · remote · reserved, can cost money, choosing it is your approval<\/option>/);
});
