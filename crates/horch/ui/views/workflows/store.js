import { emptyGraph, slugOf } from './graph.js';
import { record, startHistory } from './history.js';
import { placed } from '../../canvas/layout.js';
import { EMPTY_PARTS, skillOf } from './parts.js';

const LAST_KEY = 'horch.telemetry.workflow.last';
const DRAFT_KEY = 'horch.telemetry.workflow.draft';
const BAD_REQUEST = 400;
const CONFLICT = 409;
const NOT_FOUND = 404;
const YOURS = 'yours';

export const createStore = () => ({
  ctx: null, list: [], parts: EMPTY_PARTS, known: new Map(), request: null, search: '', selection: null, viewport: null,
  source: YOURS, id: '', saved: { graph: null, revision: null, problems: [], hints: [] }, history: startHistory(emptyGraph()),
  status: 'idle', message: '', field: '', opened: false, turn: 0, isListOpen: false, isAboutOpen: false
});

export const graphOf = store => store.history.present;
export const isDirty = store => graphOf(store) !== store.saved.graph;
export const isBuiltIn = store => store.source !== YOURS;
export const canWrite = store => store.ctx.api.canWrite();
export const canEdit = store => canWrite(store) && !isBuiltIn(store);

const storageOf = store => store.ctx.storage;
const forgetDraft = store => storageOf(store).removeItem(DRAFT_KEY);
const draftOf = store => ({ id: store.id, revision: store.saved.revision, graph: graphOf(store) });
const keepDraft = store => storageOf(store).setItem(DRAFT_KEY, JSON.stringify(draftOf(store)));
const syncDraft = store => isDirty(store) ? keepDraft(store) : forgetDraft(store);

const nothing = () => null;
const parseDraft = async text => JSON.parse(text);
const isDraft = draft => Array.isArray(draft?.graph?.nodes) && Array.isArray(draft.graph.edges);
async function readDraft(store) {
  const draft = await parseDraft(storageOf(store).getItem(DRAFT_KEY)).catch(nothing);
  return isDraft(draft) ? draft : null;
}

export function setHistory(store, history) {
  store.history = history;
  syncDraft(store);
}

const QUIET = Object.freeze({ status: 'idle', message: '', field: '' });
const clearError = store => store.status === 'error' && Object.assign(store, QUIET);
export function change(store, graph, group) {
  clearError(store);
  setHistory(store, record(store.history, graph, group));
}

function show(store, { id, source, ...saved }) {
  Object.assign(store, {
    id, source, saved, history: startHistory(saved.graph), selection: null, viewport: null, ...QUIET, opened: true, isListOpen: false, isAboutOpen: !id
  });
}

const newBase = () => ({ source: YOURS, revision: null, problems: [], hints: [], graph: emptyGraph() });

export function startNew(store) {
  show(store, { id: '', ...newBase() });
  forgetDraft(store);
}

const opened = (id, body) => ({ id, source: body.source, revision: body.revision, problems: body.problems, hints: body.hints ?? [], graph: placed(body.graph) });

export async function openWorkflow(store, id, signal) {
  const turn = store.turn += 1;
  const body = await store.ctx.api.workflow(id, signal);
  if (turn !== store.turn) return;
  show(store, opened(id, body));
  storageOf(store).setItem(LAST_KEY, id);
  forgetDraft(store);
}

const nullOn404 = error => error.status === NOT_FOUND ? null : Promise.reject(error);
const fetchKnown = (store, id, signal) => id ? store.ctx.api.workflow(id, signal).catch(nullOn404) : null;

async function restoreDraft(store, draft, signal) {
  const body = await fetchKnown(store, draft.id, signal) ?? newBase();
  show(store, { ...opened(draft.id, body), revision: draft.revision });
  change(store, draft.graph);
}

const isListed = (store, id) => store.list.some(workflow => workflow.id === id);
const firstOf = (store, source) => store.list.find(workflow => workflow.source === source)?.id;
function startId(store) {
  const last = storageOf(store).getItem(LAST_KEY);
  return isListed(store, last) ? last : firstOf(store, YOURS);
}

async function openFirst(store, signal) {
  const draft = await readDraft(store);
  if (draft) return restoreDraft(store, draft, signal);
  const id = startId(store);
  return id ? openWorkflow(store, id, signal) : startNew(store);
}

function showAgain(store, body) {
  const { viewport, selection, isListOpen, isAboutOpen } = store;
  show(store, opened(store.id, body));
  Object.assign(store, { viewport, selection, isListOpen, isAboutOpen });
}

const showOrLeave = (store, body) => body ? showAgain(store, body) : startNew(store);
async function readAgain(store, signal) {
  const { saved } = store;
  const body = await fetchKnown(store, store.id, signal);
  return !isDirty(store) && store.saved === saved && showOrLeave(store, body);
}
const refreshOpen = async (store, signal) => store.id && !isDirty(store) && readAgain(store, signal);

const readList = async (store, signal) => (await store.ctx.api.workflows(signal)).workflows;

export async function loadStore(store, ctx, signal) {
  store.ctx = ctx;
  [store.list, store.parts] = await Promise.all([readList(store, signal), ctx.api.workflowParts(signal)]);
  await (store.opened ? refreshOpen(store, signal) : openFirst(store, signal));
}

export function discard(store) {
  setHistory(store, startHistory(store.saved.graph));
  Object.assign(store, { ...QUIET, selection: null });
}

const sameName = (a, b) => a.trim().toLowerCase() === b.trim().toLowerCase();
const isTaken = (graph, store) => store.list.some(other => other.source === YOURS && other.id !== store.id && sameName(other.name, graph.name));
const SAVE_RULES = [
  [graph => !graph.name.trim(), 'Give the workflow a name first.', 'name'],
  [graph => !slugOf(graph.name), 'The name needs a letter from a to z or a digit.', 'name'],
  [graph => slugOf(graph.name).startsWith('wf-'), 'A name cannot start with "wf-". Built-in workflows use it.', 'name'],
  [isTaken, 'Another workflow already uses this name. Choose another name.', 'name'],
  [graph => !graph.nodes.length, 'Add a skill first.', '']
];
const brokenRule = store => SAVE_RULES.find(([applies]) => applies(graphOf(store), store));

const onDisk = ({ id, skill, teammate, instructions, x, y }) => ({ id, skill, teammate, ...(instructions ? { instructions } : {}), x: Math.round(x), y: Math.round(y) });
const fileOf = (graph, id) => ({ ...graph, id, name: graph.name.trim(), nodes: graph.nodes.map(onDisk) });

const isNameRefusal = (store, error) => error.status === BAD_REQUEST || (error.status === CONFLICT && !store.id);
const nameFailure = error => ({ status: 'error', message: error.message, field: 'name' });
const otherFailure = error => ({ status: error.status === CONFLICT ? 'conflict' : 'error', message: error.message, field: '' });
const failure = (store, error) => isNameRefusal(store, error) ? nameFailure(error) : otherFailure(error);

function keepSaved(store, graph, body) {
  Object.assign(store, { id: body.id, ...QUIET, saved: { graph, revision: body.revision, problems: body.problems, hints: body.hints ?? [] } });
  storageOf(store).setItem(LAST_KEY, body.id);
  syncDraft(store);
}

const keepList = store => list => {
  store.list = list;
};
const keepOldList = () => {};
const refreshList = store => readList(store).then(keepList(store), keepOldList);

const keepAnswer = (store, saved, graph) => body => store.saved === saved && keepSaved(store, graph, body);
const keepFailure = store => error => Object.assign(store, failure(store, error));
async function send(store, revision) {
  const graph = graphOf(store);
  const file = fileOf(graph, store.id || slugOf(graph.name));
  store.status = 'saving';
  await store.ctx.api.saveWorkflow({ graph: file, revision }).then(keepAnswer(store, store.saved, graph), keepFailure(store));
  const isSaved = store.status === 'idle';
  await (isSaved && refreshList(store));
  return isSaved;
}

function refuseSave(store, [, message, field]) {
  Object.assign(store, { status: 'error', message, field });
  return false;
}

const checkAndSend = (store, rule, revision) => rule ? refuseSave(store, rule) : send(store, revision);
export const save = async (store, revision = store.saved.revision) => store.status !== 'saving' && checkAndSend(store, brokenRule(store), revision);

const revisionOf = body => body?.revision ?? null;
export const overwrite = async store => fetchKnown(store, store.id).then(body => save(store, revisionOf(body)));

export async function removeWorkflow(store) {
  await store.ctx.api.deleteWorkflow({ id: store.id, revision: store.saved.revision });
  startNew(store);
  await refreshList(store);
}

const partOf = node => node && [node.skill, node.teammate, node.instructions ?? ''].join('\u0000');
const findNode = (graph, id) => graph?.nodes.find(node => node.id === id);
const isCurrent = store => ({ node }) => !node || partOf(findNode(store.saved.graph, node)) === partOf(findNode(graphOf(store), node));
export const problemsOf = store => store.saved.problems.filter(isCurrent(store));
export const hintsOf = store => store.saved.hints.filter(isCurrent(store));

export const viewOf = store => ({
  ...store, graph: graphOf(store), problems: problemsOf(store), hints: hintsOf(store), isDirty: isDirty(store),
  isEditable: canEdit(store), isWritable: canWrite(store), isBuiltIn: isBuiltIn(store)
});

const skillsIn = graph => [...new Set(graph.nodes.flatMap(node => node.skills ?? [node.skill]))];
async function learn(store, id) {
  store.known.set(id, null);
  const detail = await store.ctx.api.graphSkill(id, {}).catch(nothing);
  store.known.set(id, detail);
}

const isUnknown = store => id => !store.known.has(id) && Boolean(skillOf(store.parts, id));
export async function learnLinks(store, ids = skillsIn(graphOf(store))) {
  const missing = ids.filter(isUnknown(store));
  await Promise.all(missing.map(learn.bind(null, store)));
  return missing.length > 0;
}
