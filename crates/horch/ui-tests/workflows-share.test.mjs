import assert from 'node:assert/strict';
import { test } from 'node:test';
import { ApiError, createApi } from '../ui/api.js';
import { canvasModel, offersAll, teammateChoices } from '../ui/views/workflows/cards.js';
import { NODE_H, placed } from '../ui/canvas/layout.js';
import { worldMarkup } from '../ui/canvas/markup.js';
import { setSkills, slugOf } from '../ui/views/workflows/graph.js';
import { noteOf, rowId, startOf, withoutRepeats } from '../ui/views/workflows/picker.js';
import { KEYS_MARKUP, inspectorMarkup, listMarkup, outlineMarkup, stateMarkup, toolbarMarkup } from '../ui/views/workflows/panels.js';
import { copyDialog, jsonDialog, leftToRight, previewMarkup, refusalMarkup } from '../ui/views/workflows/share-panels.js';
import { copyJson, judge, turnField } from '../ui/views/workflows/share.js';
import { adopt, change, copyName, createStore, graphOf, loadStore, openWorkflow, rankList, save, startNew, viewOf } from '../ui/views/workflows/store.js';
import * as state from '../ui/state.js';

const HOSTILE = '<img src=x onerror=alert(1)>';
const GATE = { ask: 'Approve the design?' };
const FIRST = {
  id: '01', title: 'Find the cause', skill: 'debug', skills: ['debug', 'tdd'], teammate: 'qa-engineer', phase: '01',
  goal: 'Show the bug.', rule: 'Change no product code.', done_when: 'The test is red.', review: 'none'
};
const SECOND = {
  id: '02', title: 'Repair it', skill: 'tdd', skills: ['tdd'], teammate: 'opus', phase: '02', goal: 'Repair the bug.', rule: 'Touch 1 module.', done_when: 'The test is green.',
  gate: GATE, review: 'full', when: 'web_ui = yes'
};
const COPY = { version: 1, id: 'my-fix', name: 'My fix', description: 'For a bug.', fork_of: 'wf-bug-fix', fork_revision: 'r0', nodes: [FIRST, SECOND], edges: [{ from: '01', to: '02' }] };
const ORIGINAL_ROW = { id: 'wf-bug-fix', name: 'Fix a bug', description: '', source: 'built-in', nodes: 2, problems: 0 };
const COPY_ROW = { id: 'my-fix', name: 'My fix', description: '', source: 'yours', nodes: 2, problems: 0 };
const PARTS = { skills: [{ id: 'debug', description: 'Find it', teammates: ['opus'] }, { id: 'tdd', description: 'Test first', teammates: ['opus'] }], teammates: [] };
const LINKS = { outgoing: [], incoming: [], teammates: [] };

const always = value => async () => value;
const yes = () => true;
const nothing = () => null;
const storage = () => ({ getItem: nothing, setItem: nothing, removeItem: nothing });

async function recorded(calls, answer, body) {
  calls.push(body);
  return answer;
}

const detailOf = (graph, source = 'yours') => ({ source, revision: 'r1', problems: [], hints: [], graph });
const ROWS = { workflows: [COPY_ROW, ORIGINAL_ROW] };
const LISTS = { canWrite: yes, workflows: always(ROWS), workflowParts: always(PARTS), graphSkill: always(LINKS) };
const savesInto = saved => recorded.bind(null, saved, { id: 'my-fix', revision: 'r2', problems: [], hints: [] });
const showsInto = shown => (id, options) => shown.push([id, options?.push ?? false]);
function contextWith({ graph = COPY, source, workflow = '', api = {} } = {}) {
  const [saved, shown] = [[], []];
  return {
    saved, shown, storage: storage(), state: { workflow }, showWorkflow: showsInto(shown),
    api: { ...LISTS,workflow: always(detailOf(graph, source)), saveWorkflow: savesInto(saved), ...api }
  };
}

async function storeWith(options) {
  const ctx = contextWith(options);
  const store = createStore();
  await loadStore(store, ctx);
  return { store, ctx };
}

const withSelection = (store, selection) => viewOf(Object.assign(store, { selection }));
const textOf = markup => markup.replace(/<[^>]*>/g, ' ').replace(/\s+/g, ' ');

test('a saved copy keeps the link to its original and sends no text of the original', async () => {
  const { store, ctx } = await storeWith();
  change(store, { ...graphOf(store), description: 'Changed.' });
  await save(store);
  const { graph } = ctx.saved[0];
  assert.deepEqual([graph.fork_of, graph.fork_revision], ['wf-bug-fix', 'r0']);
  assert.deepEqual(Object.keys(graph.nodes[0]).sort(), ['id', 'phase', 'skill', 'skills', 'teammate', 'x', 'y']);
  assert.equal(graph.nodes[1].phase, '02');
});

test('a save that runs takes away the advice to save first', async () => {
  const { store } = await storeWith();
  change(store, { ...graphOf(store), description: 'Changed.' });
  store.notice = 'Save first.';
  const saving = save(store);
  assert.equal(textOf(stateMarkup(viewOf(store))).trim(), 'Saving…');
  await saving;
});

test('a fresh copy has no places and gets a layout like a built-in workflow', async () => {
  const { store } = await storeWith();
  const [first, second] = graphOf(store).nodes;
  assert.ok(first.x < second.x);
});

test('a copy gets a free name', async () => {
  const { store } = await storeWith();
  assert.equal(copyName(store, 'Fix a bug'), 'Fix a bug copy');
  store.list.push({ ...COPY_ROW, id: 'x', name: 'fix a BUG copy' });
  assert.equal(copyName(store, 'Fix a bug'), 'Fix a bug copy 2');
});

test('a copy of a workflow with the longest name still fits the limit of a name', async () => {
  const { store } = await storeWith();
  assert.ok(copyName(store, 'n'.repeat(80)).length <= 80);
});

test('a suggested name gives an id that no other workflow has, also when the names are long', async () => {
  const { store } = await storeWith();
  const long = 'n'.repeat(80);
  const first = copyName(store, long);
  store.list.push({ ...COPY_ROW, id: slugOf(first), name: first });
  const second = copyName(store, long);
  assert.equal(first, `${'n'.repeat(58)} copy`);
  assert.equal(second, `${'n'.repeat(56)} copy 2`);
});

test('a suggested name never cuts a sign in 2 parts', async () => {
  const { store } = await storeWith();
  assert.ok(copyName(store, `ab${'😀'.repeat(70)}`).isWellFormed());
});

test('a copy of a workflow that no live test proved says so in the list and in the search', async () => {
  const { store } = await storeWith();
  store.list = [{ ...COPY_ROW, not_fired: true }, { ...COPY_ROW, id: 'other', name: 'Other fix' }];
  const marks = search => listMarkup(viewOf(Object.assign(store, { search }))).match(/Not proven by a live test/g);
  assert.equal(marks('')?.length, 1);
  assert.equal(marks('fix')?.length, 1);
});

test('the state line names the hints of the last save, so that a lost approval is not silent', async () => {
  const { store } = await storeWith();
  const stateWith = (problems, hints) => {
    store.saved = { ...store.saved, problems, hints };
    return stateMarkup(viewOf(store));
  };
  const lost = { node: null, text: 'these phases no longer wait for the approval of phase 03 (Verdict): 04 (Build)' };
  assert.doesNotMatch(stateWith([], []), /<button/);
  assert.match(stateWith([], [lost]), /<button[^>]*data-wf="problems"[^>]*>Saved, 1 hint</);
  assert.match(stateWith([{ node: null, text: 'x' }], [lost, lost]), />Saved as a draft, 1 problem, 2 hints</);
  store.source = 'built-in';
  assert.match(stateWith([], [lost]), /<button[^>]*data-wf="problems"[^>]*>1 hint</);
});

test('the copy dialog is filled with the free name and says that the original stays', () => {
  const markup = copyDialog({ from: 'wf-bug-fix', source: HOSTILE, name: 'Fix a bug copy' });
  assert.match(markup, /value="Fix a bug copy"/);
  assert.match(textOf(markup), /original stays as it is/);
  assert.doesNotMatch(markup, /<img/);
});

test('the reply of a copy opens the new workflow and shows it in the address', async () => {
  const { store, ctx } = await storeWith({ source: 'built-in' });
  ctx.api.workflow = always(detailOf(COPY));
  await adopt(store, { id: 'new-copy' });
  assert.equal(store.id, 'new-copy');
  assert.equal(viewOf(store).isEditable, true);
  assert.equal(ctx.shown.at(-1)[0], 'new-copy');
});

const firstGroup = match => match[1];
const fieldsOf = markup => [...markup.matchAll(/data-field="([^"]+)"/g)].map(firstGroup).sort();
const assertHasEach = (text, parts) => parts.forEach(part => assert.ok(text.includes(part), part));

test('a node of a copy shows its gate, review, condition and rule as text, and fields only for what can change', async () => {
  const { store } = await storeWith();
  const markup = inspectorMarkup(withSelection(store, { node: '02' }));
  assertHasEach(textOf(markup), ['Approve the design?', 'web_ui = yes', 'Touch 1 module.', 'Repair the bug.', 'The test is green.', 'Full, at most 3 rounds']);
  assert.deepEqual(fieldsOf(markup), ['instructions', 'link-in', 'link-out', 'mate', 'teammate']);
});

test('a node with no gate and no condition claims none of them', async () => {
  const { store } = await storeWith();
  assert.doesNotMatch(textOf(inspectorMarkup(withSelection(store, { node: '01' }))), /approval|Runs only when/);
});

test('the panel of a copy names its original', async () => {
  const { store } = await storeWith();
  assert.match(textOf(inspectorMarkup(withSelection(store, null))), /Copy of Fix a bug/);
});

test('the name of a node on the canvas says its links by name, its gate, its review and its condition', async () => {
  const { store } = await storeWith();
  const { label } = canvasModel(viewOf(store)).nodes[1];
  assertHasEach(label, ['Repair it (02)', 'opus', 'tdd', 'starts after Find the cause (01)', 'Approve the design?', 'Full, at most 3 rounds', 'web_ui = yes']);
});

const tagsIn = markup => markup.match(/<span class="cv-tag [^]*?<\/span>/g) ?? [];

test('a card says each fact of its node in a word', async () => {
  const { store } = await storeWith();
  const tags = tagsIn(worldMarkup(canvasModel(viewOf(store))));
  assert.equal(textOf(tags.join('')).trim(), 'Approval Review Condition');
  assert.match(tags[0], /cv-tag-gate.*aria-label="Waits for your approval: Approve the design\?"/);
});

test('the text list gives each node its teammate, skills, links, gate, review and problems', async () => {
  const { store } = await storeWith();
  store.saved.problems = [{ node: '02', text: 'the phase is gone' }];
  const text = textOf(outlineMarkup(viewOf(store)));
  for (const part of ['Find the cause (01)', 'qa-engineer', 'debug, tdd', 'Leads to Repair it (02)', 'Starts after Find the cause (01)', 'Approve the design?', 'Full, at most 3 rounds', 'The phase is gone']) assert.ok(text.includes(part), part);
});

const labelsOf = markup => [...markup.matchAll(/<(?:button|input)[^>]*>/g)].map(([tag]) => /aria-label="([^"]*)"/.exec(tag)?.[1]).filter(Boolean);
const idsOf = markup => [...markup.matchAll(/ id="([^"]*)"/g)].map(match => match[1]);
const controlCount = markup => markup.match(/<(?:button|input)/g).length;

test('each control of the text list has its own id and a name with its node, also for 2 nodes with 1 skill', async () => {
  const twin = id => ({ id, skill: 'tdd', teammate: 'opus', x: 0, y: 0 });
  const { store } = await storeWith({ graph: { ...COPY, nodes: [twin('n1'), twin('n2')], edges: [{ from: 'n1', to: 'n2' }] } });
  const markup = outlineMarkup(viewOf(store));
  const [labels, ids] = [labelsOf(markup), idsOf(markup)];
  assert.equal(labels.length, controlCount(markup));
  assert.equal(new Set(labels).size, labels.length);
  assert.equal(ids.length, controlCount(markup));
  assert.equal(new Set(ids).size, ids.length);
});

const MATES = Array.from({ length: 12 }, (_, index) => `mate-${index}`);
const manyParts = { skills: [{ id: 'tdd', description: 'Test first', teammates: MATES }], teammates: [] };
const manyNodes = Array.from({ length: 60 }, (_, index) => ({ id: `n${index}`, skill: 'tdd', teammate: 'mate-3', x: 0, y: 0 }));
const valuesOf = markup => [...markup.matchAll(/<option value="([^"]*)"/g)].map(match => match[1]);
const withMates = nodes => storeWith({ graph: { ...COPY, nodes, edges: [] }, api: { workflowParts: always(manyParts) } });

test('a canvas of 60 nodes holds 1 teammate option for each node, not each teammate of each skill', async () => {
  const { store } = await withMates(manyNodes);
  const markup = worldMarkup(canvasModel(viewOf(store)));
  assert.equal(markup.match(/<select /g).length, 60);
  assert.deepEqual(valuesOf(markup), manyNodes.map(() => 'mate-3'));
});

test('a node offers each linked teammate on demand and keeps its present one chosen', async () => {
  const { store } = await withMates(manyNodes);
  const markup = teammateChoices(viewOf(store), manyNodes[0]);
  assert.deepEqual(valuesOf(markup).sort(), [...MATES].sort());
  assert.match(markup, /<option value="mate-3" selected>/);
});

test('a node with no teammate asks for a choice before and after its options are filled', async () => {
  const empty = { ...manyNodes[0], teammate: '' };
  const { store } = await withMates([empty]);
  assert.deepEqual(valuesOf(worldMarkup(canvasModel(viewOf(store)))), ['']);
  assert.equal(valuesOf(teammateChoices(viewOf(store), empty)).length, MATES.length + 1);
});

test('a built-in workflow offers a copy and the JSON, and no edit', async () => {
  const { store } = await storeWith({ source: 'built-in' });
  const markup = toolbarMarkup(viewOf(store));
  for (const id of ['wf-copy', 'wf-export', 'wf-copy-json']) assert.match(markup, new RegExp(`id="${id}"`));
  assert.doesNotMatch(markup, /id="wf-(save|add|undo)"/);
});

test('a page that only reads keeps the export and refuses the copy with the reason', async () => {
  const { store } = await storeWith({ api: { canWrite: () => false } });
  const markup = toolbarMarkup(viewOf(store));
  assert.match(markup, /id="wf-copy" disabled aria-describedby="wf-read-only"/);
  assert.doesNotMatch(markup, /id="wf-export"[^>]*disabled/);
});

test('the state says what was copied beside the state of the save', async () => {
  const { store } = await storeWith();
  store.notice = 'Copied the JSON.';
  assert.match(textOf(stateMarkup(viewOf(store))), /Saved.*Copied the JSON\./);
});

const CHECKED = { graph: { ...COPY, nodes: [{ ...FIRST, instructions: `Line 1\n${HOSTILE}` }, SECOND] }, problems: [{ node: '02', text: 'no such teammate' }], hints: [], suggested_name: 'My fix 2' };

test('the preview of an import shows each instruction in full as text, and says that agents follow it', () => {
  const markup = previewMarkup(CHECKED, []);
  assert.doesNotMatch(markup, /<img/);
  assert.match(markup, /Line 1\n&lt;img src=x/);
  for (const part of ['Agents will follow this text', 'My fix', 'qa-engineer', 'debug, tdd', 'No such teammate']) assert.ok(textOf(markup).includes(part), part);
});

test('the preview makes a character visible that a person cannot see', () => {
  const graph = { name: 'Odd', nodes: [{ ...FIRST, instructions: 'safe\u202Etxt\u200B' }], edges: [] };
  assert.match(previewMarkup({ graph, problems: [], hints: [] }, []), /safe\[U\+202E\]txt\[U\+200B\]/);
});

const TURNED = 'a\u202Eb \u2066\u05D0';

test('a character that turns the text around is written as its JSON escape, with the same value', () => {
  const text = JSON.stringify({ t: TURNED });
  assert.equal(leftToRight(text), '{"t":"a\\u202Eb \\u2066\u05D0"}');
  assert.deepEqual(JSON.parse(leftToRight(text)), { t: TURNED });
});

test('the text to copy by hand holds no character that turns it around', () => {
  const markup = jsonDialog({ text: JSON.stringify({ t: TURNED }), refusal: 'no' });
  assert.match(markup, /a\\u202Eb/);
  assert.doesNotMatch(markup, /\p{Bidi_Control}/u);
});

const emptyField = { value: '', setSelectionRange() {} };
const emptyDialog = { querySelector: () => emptyField };
const dialogInto = opened => markup => opened.push(textOf(markup)) && emptyDialog;
async function copyWith(copyLater) {
  const { store, ctx } = await storeWith({ api: { exportWorkflow: always({ text: '{"a":1}' }) } });
  const [opened, told] = [[], []];
  store.editor = { tell: text => told.push(text) };
  Object.assign(ctx, { copyLater, openDialog: dialogInto(opened) });
  await copyJson(store);
  return { opened, told };
}

test('Copy JSON shows the JSON also when the clipboard takes it', async () => {
  const { opened, told } = await copyWith(always(undefined));
  assert.match(opened[0], /Copied the JSON.*on your clipboard.*\{&quot;a&quot;:1\}/);
  assert.deepEqual(told, ['Copied the JSON.']);
});

test('Copy JSON gives the reason and the text when the browser refuses the clipboard', async () => {
  const { opened, told } = await copyWith(refusing(new Error('not allowed')));
  assert.match(opened[0], /by hand.*Not allowed\..*\{&quot;a&quot;:1\}/);
  assert.deepEqual(told, ['']);
});

const fieldWith = (value, selectionStart) => ({ value, selectionStart, setSelectionRange(...range) { this.range = range; } });

test('a pasted text is shown left to right and keeps the cursor at its place', () => {
  const field = fieldWith('a\u202Eb', 2);
  turnField(field);
  assert.deepEqual([field.value, field.range], ['a\\u202Eb', [7, 7]]);
});

test('a text with nothing to turn is not written again', () => {
  const field = Object.freeze({ value: 'plain', selectionStart: 2 });
  assert.equal(turnField(field), 'plain');
});

test('a refused import shows each place and its repair as text', () => {
  const markup = refusalMarkup([{ node: 'n2', text: HOSTILE }, { node: null, text: 'the file closes a cycle' }]);
  assert.doesNotMatch(markup, /<img/);
  assert.match(textOf(markup), /Step n2/);
  assert.match(textOf(markup), /The file closes a cycle\./);
});

function gate() {
  const { promise, resolve } = Promise.withResolvers();
  return { promise, resolve };
}

test('a slow check of an older text never replaces the check of the newer one', async () => {
  const [slow, fast] = [gate(), gate()];
  const answers = [slow.promise, fast.promise];
  const { store } = await storeWith({ api: { checkImport: () => answers.shift() } });
  store.incoming = { turn: 0, checked: null };
  const [older, newer] = [judge(store, 'old'), judge(store, 'new')];
  fast.resolve(CHECKED);
  await newer;
  slow.resolve({ ...CHECKED, suggested_name: 'Old' });
  assert.equal(await older, null);
  assert.equal(store.incoming.checked.text, 'new');
});

const refusing = error => () => Promise.reject(error);

test('a refused text cannot be imported and gives the problems of the server', async () => {
  const error = Object.assign(new ApiError('refused', 400), { problems: [{ node: 'n1', text: 'bad' }] });
  const { store } = await storeWith({ api: { checkImport: refusing(error) } });
  store.incoming = { turn: 0, checked: { text: 'before' } };
  const answer = await judge(store, '{');
  assert.deepEqual(answer.refused, error.problems);
  assert.equal(store.incoming.checked, null);
});

test('a check that the server cannot do gives its reason', async () => {
  const { store } = await storeWith({ api: { checkImport: refusing(new ApiError('HTTP 503', 503)) } });
  store.incoming = { turn: 0, checked: null };
  assert.deepEqual((await judge(store, 'x')).refused, [{ node: null, text: 'HTTP 503' }]);
});

const reply = (status, body, headers) => async () => new Response(body, { status, headers });

test('an export gives the bytes and the file name of the server', async () => {
  const headers = { 'Content-Disposition': 'attachment; filename="my-fix.workflow.json"' };
  const api = createApi({ fetch: reply(200, '{ "a": 1 }\n', headers) });
  assert.deepEqual(await api.exportWorkflow('my-fix'), { name: 'my-fix.workflow.json', text: '{ "a": 1 }\n' });
});

test('a refused export gives the reason of the server', async () => {
  const api = createApi({ fetch: reply(404, '{"error":"no such workflow"}') });
  await assert.rejects(api.exportWorkflow('gone'), { message: 'no such workflow', status: 404 });
});

test('a refused import carries the problems of the server', async () => {
  const api = createApi({ fetch: reply(400, '{"error":"refused","problems":[{"node":null,"text":"bad"}]}'), token: 't' });
  await assert.rejects(api.checkImport({ text: '' }), { problems: [{ node: null, text: 'bad' }] });
});

test('the address holds the open workflow, only in its view', () => {
  const opened = state.decode('?view=workflows&workflow=my-fix');
  assert.equal(opened.workflow, 'my-fix');
  assert.equal(state.encode(opened), '?view=workflows&workflow=my-fix');
  assert.equal(state.encode(state.setView(opened, 'overview')), '');
  assert.equal(state.decode('?view=runs&workflow=my-fix').workflow, '');
});

test('the address decides which workflow opens first', async () => {
  const asked = [];
  const { store } = await storeWith({ workflow: 'wf-bug-fix', api: { workflow: recorded.bind(null, asked, detailOf(COPY)) } });
  assert.deepEqual([asked, store.id], [['wf-bug-fix'], 'wf-bug-fix']);
});

test('Back to another workflow opens it in the same view', async () => {
  const { store, ctx } = await storeWith();
  await loadStore(store, { ...ctx, state: { workflow: 'wf-bug-fix' } });
  assert.equal(store.id, 'wf-bug-fix');
});

test('an address with an unknown workflow opens another one and says so', async () => {
  const missing = id => id === 'gone' ? Promise.reject(new ApiError('no', 404)) : Promise.resolve(detailOf(COPY));
  const { store } = await storeWith({ workflow: 'gone', api: { workflow: missing } });
  assert.equal(store.id, 'my-fix');
  assert.match(store.notice, /gone/);
});

test('unsaved work is not lost when the address names another workflow', async () => {
  const draft = JSON.stringify({ id: 'my-fix', revision: 'r1', graph: { ...COPY, name: 'Half done' } });
  const ctx = contextWith({ workflow: 'wf-bug-fix' });
  ctx.storage.getItem = key => key.endsWith('draft') ? draft : null;
  const store = createStore();
  await loadStore(store, ctx);
  assert.equal(graphOf(store).name, 'Half done');
  assert.deepEqual(store.request, { id: 'wf-bug-fix' });
});

const placeOf = ({ x, y }) => ({ x, y });

test('a node without a place goes beside its source and moves no other node', () => {
  const graph = placed({ nodes: [{ id: 'a', x: 40, y: 60 }, { id: 'b' }, { id: 'c', x: 400, y: 60 }], edges: [{ from: 'a', to: 'b' }] });
  const [a, b, c] = graph.nodes;
  assert.deepEqual([placeOf(a), placeOf(c)], [{ x: 40, y: 60 }, { x: 400, y: 60 }]);
  assert.ok(b.x > a.x && Math.abs(b.y - c.y) >= NODE_H);
});

test('a skill joins and leaves a node, and the first one stays its main skill', () => {
  const grown = setSkills(COPY, '02', ['tdd', 'debug', 'tdd']).nodes[1];
  assert.deepEqual([grown.skill, grown.skills], ['tdd', ['tdd', 'debug']]);
  const { skill, skills } = setSkills(COPY, '01', ['tdd']).nodes[0];
  assert.deepEqual([skill, skills], ['tdd', ['tdd']]);
});

test('the search finds a workflow by meaning in the order of the server, and a draft by its text', async () => {
  const { store } = await storeWith({ api: { searchWorkflows: always({ hits: [{ id: 'z' }, { id: 'my-fix' }] }) } });
  store.list.push({ ...COPY_ROW, id: 'z', name: 'Zebra' }, { ...COPY_ROW, id: 'd', name: 'A crash draft' });
  store.search = 'crash';
  await rankList(store);
  const ids = [...listMarkup(viewOf(store)).matchAll(/data-id="([^"]+)"/g)].map(match => match[1]);
  assert.deepEqual(ids, ['z', 'my-fix', 'd']);
});

test('a search puts the best match first, also when it is built-in, and names the source of each match', async () => {
  const { store } = await storeWith({ api: { searchWorkflows: always({ hits: [{ id: 'wf-bug-fix' }, { id: 'my-fix' }] }) } });
  store.search = 'regression';
  await rankList(store);
  assert.match(textOf(listMarkup(viewOf(store))), /Results.*Fix a bug.*Built-in.*My fix.*Yours/);
});

test('the list without a search has a group for each source', async () => {
  const { store } = await storeWith();
  assert.match(textOf(listMarkup(viewOf(store))), /Yours.*My fix.*Built-in.*Fix a bug/);
});

test('a closed teammate list says how to load the other teammates', async () => {
  const { store } = await withMates(manyNodes.slice(0, 1));
  const hint = /<option disabled>Focus this list for more teammates<\/option>/;
  assert.match(worldMarkup(canvasModel(viewOf(store))), hint);
  assert.doesNotMatch(teammateChoices(viewOf(store), manyNodes[0]), hint);
});

const viewWith = count => ({ graph: { nodes: manyNodes.slice(0, count) } });

test('a graph of 20 nodes fills each teammate list, and a larger one only on demand', () => {
  assert.equal(offersAll(viewWith(20)), true);
  assert.equal(offersAll(viewWith(21)), false);
});

const groupWith = (title, place) => ({ title, rows: [{ kind: 'skill', id: 'tdd', place }] });

test('a row of the skill search has the same id in each list, and is there 1 time', () => {
  const [first, last, ...others] = withoutRepeats([groupWith('A', 'in'), groupWith('B', 'in'), groupWith('C', null)]);
  assert.deepEqual([first.title, rowId(first.rows[0])], ['A', 'wf-option-in-tdd']);
  assert.deepEqual([last.title, rowId(last.rows[0])], ['C', 'wf-option-skill-tdd']);
  assert.deepEqual(others, []);
});

const manySkills = Array.from({ length: 30 }, (_, index) => ({ id: `s${index}`, description: '' }));

test('an empty search for a skill shows 10 skills and says how to find the others', () => {
  const start = startOf({ parts: { skills: manySkills }, known: new Map() }, null);
  assert.equal(start.groups.at(-1).rows.length, 10);
  assert.match(start.note, /Type to search all 30 skills/);
});

test('the key l says where it goes', () => {
  assert.match(textOf(KEYS_MARKUP), /Go to “Add a step after”/);
});

test('a search that is no longer wanted changes nothing', async () => {
  const slow = gate();
  const { store } = await storeWith({ api: { searchWorkflows: () => slow.promise } });
  store.search = 'old';
  const ranking = rankList(store);
  store.search = 'new';
  slow.resolve({ hits: [{ id: 'my-fix' }] });
  await ranking;
  assert.deepEqual(store.ranked, []);
});

test('the search for a skill says how many results it has', () => {
  assert.equal(noteOf({ hits: [1, 2] }), '2 results');
  assert.match(noteOf({ hits: [] }), /No skill/);
});

test('each opened workflow goes into the address, and a new one leaves it empty', async () => {
  const { store, ctx } = await storeWith();
  await openWorkflow(store, 'wf-bug-fix');
  startNew(store);
  assert.deepEqual(ctx.shown.slice(-2), [['wf-bug-fix', true], ['', true]]);
});
