import { SLUG_LENGTH, emptyGraph, slugOf } from './graph.js';
import { record, startHistory } from './history.js';
import { placed } from '../../canvas/layout.js';
import { kindOf, missingIn, sized, skillsOf } from './kinds.js';
import { EMPTY_PARTS, skillOf } from './parts.js';
import { matesToAsk } from './workers.js';

const LAST_KEY = 'horch.telemetry.workflow.last';
const DRAFT_KEY = 'horch.telemetry.workflow.draft';
const BAD_REQUEST = 400;
const CONFLICT = 409;
const NOT_FOUND = 404;
const YOURS = 'yours';

export const createStore = () => ({
  ctx: null, list: [], parts: EMPTY_PARTS, known: new Map(), choices: new Map(), request: null, search: '', ranked: [], selection: null, viewport: null,
  source: YOURS, id: '', saved: { graph: null, revision: null, problems: [], hints: [] }, history: startHistory(emptyGraph()),
  status: 'idle', message: '', field: '', notice: '', incoming: null, opened: false, turn: 0, isListOpen: false, isAboutOpen: false, openTeams: new Set()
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
  store.notice = '';
  setHistory(store, record(store.history, graph, group));
}

function show(store, { id, source, ...saved }) {
  Object.assign(store, {
    id, source, saved, history: startHistory(saved.graph), selection: null, viewport: null, ...QUIET, notice: '', opened: true, isListOpen: false, isAboutOpen: !id, openTeams: new Set()
  });
}

const newBase = () => ({ source: YOURS, revision: null, problems: [], hints: [], graph: emptyGraph() });

export function startNew(store) {
  show(store, { id: '', ...newBase() });
  forgetDraft(store);
  store.ctx.showWorkflow('', { push: true });
}

const placeFrom = places => (node, index) => ({ ...node, x: places[index].x, y: places[index].y });
const withPlaces = graph => ({ ...graph, nodes: graph.nodes.map(placeFrom(placed({ ...graph, nodes: graph.nodes.map(sized) }).nodes)) });
const opened = (id, body) => ({ id, source: body.source, revision: body.revision, problems: body.problems, hints: body.hints ?? [], graph: withPlaces(body.graph) });

export async function openWorkflow(store, id) {
  await readWorkflow(store, id);
  store.ctx.showWorkflow(store.id, { push: true });
}

async function readWorkflow(store, id, signal) {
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

async function openLast(store, signal) {
  const id = startId(store);
  return id ? readWorkflow(store, id, signal) : startNew(store);
}

const wantedId = store => store.ctx.state.workflow;
const readOrMiss = (store, id, signal) => readWorkflow(store, id, signal).then(() => true, nullOn404);
async function openWanted(store, signal, openOther) {
  const id = wantedId(store);
  if (await readOrMiss(store, id, signal)) return;
  await openOther(store, signal);
  store.notice = `No workflow has the id “${id}”.`;
}

const askForWanted = (store, wanted) => wanted && wanted !== store.id && (store.request ??= { id: wanted });
async function keepUnsaved(store, draft, signal) {
  const wanted = wantedId(store);
  await restoreDraft(store, draft, signal);
  askForWanted(store, wanted);
}

const openAddress = (store, signal) => wantedId(store) ? openWanted(store, signal, openLast) : openLast(store, signal);
async function openFirst(store, signal) {
  const draft = await readDraft(store);
  return draft ? keepUnsaved(store, draft, signal) : openAddress(store, signal);
}

const placeInView = ({ viewport, selection, isListOpen, isAboutOpen, openTeams }) => ({ viewport, selection, isListOpen, isAboutOpen, openTeams });
function showAgain(store, body) {
  const place = placeInView(store);
  show(store, opened(store.id, body));
  Object.assign(store, place);
}

const showOrLeave = (store, body) => body ? showAgain(store, body) : startNew(store);
async function readAgain(store, signal) {
  const { saved } = store;
  const body = await fetchKnown(store, store.id, signal);
  return !isDirty(store) && store.saved === saved && showOrLeave(store, body);
}
const refreshOpen = async (store, signal) => store.id && !isDirty(store) && readAgain(store, signal);
const isElsewhere = store => Boolean(wantedId(store)) && wantedId(store) !== store.id && !isDirty(store);
const reopen = (store, signal) => isElsewhere(store) ? openWanted(store, signal, refreshOpen) : refreshOpen(store, signal);

const readList = async (store, signal) => (await store.ctx.api.workflows(signal)).workflows;

export async function loadStore(store, ctx, signal) {
  store.ctx = ctx;
  [store.list, store.parts] = await Promise.all([readList(store, signal), ctx.api.workflowParts(signal)]);
  await (store.opened ? reopen(store, signal) : openFirst(store, signal));
  ctx.showWorkflow(store.id);
}

export function discard(store) {
  setHistory(store, startHistory(store.saved.graph));
  Object.assign(store, { ...QUIET, selection: null });
}

const sameName = (a, b) => a.trim().toLowerCase() === b.trim().toLowerCase();
const isTaken = (name, store, id) => store.list.some(other => other.id !== id && sameName(other.name, name));
const NAME_RULES = [
  [name => !name.trim(), 'Give the workflow a name first.'],
  [name => !slugOf(name), 'The name needs a letter from a to z or a digit.'],
  [name => slugOf(name).startsWith('wf-'), 'A name cannot start with "wf-". Built-in workflows use it.'],
  [isTaken, 'Another workflow already uses this name. Choose another name.']
];
export const nameRefusal = (store, name, id = '') => NAME_RULES.find(([applies]) => applies(name, store, id))?.[1] ?? '';

const copyEnding = number => number === 1 ? ' copy' : ` copy ${number}`;
const withEnding = (name, ending) => `${[...name].slice(0, SLUG_LENGTH - ending.length).join('').trimEnd()}${ending}`;
const numberedCopy = name => (_, index) => withEnding(name, copyEnding(index + 1));
const hasFreeId = (store, name) => store.list.every(({ id }) => id !== slugOf(name));
const isFree = store => name => !nameRefusal(store, name) && hasFreeId(store, name);
const NAMES_OF_A_WORKFLOW = 2;
export function copyName(store, name) {
  const names = Array.from({ length: NAMES_OF_A_WORKFLOW * store.list.length + 1 }, numberedCopy(name.trim()));
  return names.find(isFree(store)) ?? names[0];
}

const refusedName = store => nameRefusal(store, graphOf(store).name, store.id);
const nameRule = message => message && { message, field: 'name' };
const emptyRule = store => graphOf(store).nodes.length ? null : { message: 'Add a step first.', field: '' };
const brokenRule = store => nameRule(refusedName(store)) || emptyRule(store);

const present = fields => Object.fromEntries(Object.entries(fields).filter(([, value]) => value));
const skillsOnDisk = skills => skills?.length > 1 ? { skills } : {};
const placeOnDisk = ({ x, y }) => ({ x: Math.round(x), y: Math.round(y) });
const filledSkills = skills => skills?.length ? skills : undefined;
const memberOnDisk = ({ teammate, count, up_to, skills, runs_on }) => ({ teammate, count, ...present({ up_to, skills: filledSkills(skills), runs_on }) });
const PLANNER_KEYS = { orchestrator: ['prompt'], nobody: [], lead: ['teammate', 'skills', 'instructions', 'runs_on', 'fallback'] };
const WORKER_KEYS = PLANNER_KEYS.lead;
const picked = (worker, keys) => present(Object.fromEntries(keys.map(key => [key, key === 'skills' ? filledSkills(worker.skills) : worker[key]])));
const plannerOnDisk = planner => ({ by: planner.by, ...picked(planner, PLANNER_KEYS[planner.by]) });
const teamOnDisk = ({ goal, members, way, planner, at_least, combine }) => ({
  goal, members: members.map(memberOnDisk), way, planner: plannerOnDisk(planner), ...present({ at_least, combine: combine && picked(combine, WORKER_KEYS) })
});
const STEP_KEYS = ['phase', 'instructions', 'runs_on', 'fallback'];
const WORK_ON_DISK = {
  step: node => ({ skill: node.skill, ...skillsOnDisk(node.skills), teammate: node.teammate, ...picked(node, STEP_KEYS) }),
  orchestrator: ({ orchestrator: { prompt } }) => ({ orchestrator: { prompt } }),
  team: ({ team }) => ({ team: teamOnDisk(team) })
};
const workOnDisk = node => WORK_ON_DISK[kindOf(node)](node);
const onDisk = node => ({ id: node.id, ...workOnDisk(node), ...placeOnDisk(node) });
const fileOf = (graph, id) => ({ ...graph, id, name: graph.name.trim(), nodes: graph.nodes.map(onDisk) });

const isBadName = error => error.status === BAD_REQUEST && !error.problems.length;
const isNameRefusal = (store, error) => isBadName(error) || (error.status === CONFLICT && !store.id);
const nameFailure = error => ({ status: 'error', message: error.message, field: 'name' });
const otherFailure = error => ({ status: error.status === CONFLICT ? 'conflict' : 'error', message: error.message, field: '' });
const failure = (store, error) => isNameRefusal(store, error) ? nameFailure(error) : otherFailure(error);

function keepSaved(store, graph, body) {
  Object.assign(store, { id: body.id, ...QUIET, notice: '', saved: { graph, revision: body.revision, problems: body.problems, hints: body.hints ?? [] } });
  storageOf(store).setItem(LAST_KEY, body.id);
  syncDraft(store);
  store.ctx.showWorkflow(body.id);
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
  Object.assign(store, { status: 'saving', notice: '' });
  await store.ctx.api.saveWorkflow({ graph: file, revision }).then(keepAnswer(store, store.saved, graph), keepFailure(store));
  const isSaved = store.status === 'idle';
  await (isSaved && refreshList(store));
  return isSaved;
}

function refuseSave(store, rule) {
  Object.assign(store, { status: 'error', ...rule });
  return false;
}

const checkAndSend = (store, rule, revision) => rule ? refuseSave(store, rule) : send(store, revision);
export const save = async (store, revision = store.saved.revision) => store.status !== 'saving' && checkAndSend(store, brokenRule(store), revision);

const revisionOf = body => body?.revision ?? null;
export const overwrite = async store => fetchKnown(store, store.id).then(body => save(store, revisionOf(body)));

export async function adopt(store, { id }) {
  await refreshList(store);
  await openWorkflow(store, id);
}

const noHits = () => ({ hits: [] });
const idOf = hit => hit.id;
const rankedBy = (store, text, { hits }) => text === store.search ? hits.map(idOf) : store.ranked;
export async function rankList(store) {
  const text = store.search;
  const reply = await store.ctx.api.searchWorkflows({ q: text }).catch(noHits);
  store.ranked = rankedBy(store, text, reply);
}

export async function removeWorkflow(store) {
  await store.ctx.api.deleteWorkflow({ id: store.id, revision: store.saved.revision });
  startNew(store);
  await refreshList(store);
}

const partOf = node => node && JSON.stringify(workOnDisk(node));
const findNode = (graph, id) => graph?.nodes.find(node => node.id === id);
const isCurrent = store => ({ node }) => !node || partOf(findNode(store.saved.graph, node)) === partOf(findNode(graphOf(store), node));
export const problemsOf = store => store.saved.problems.filter(isCurrent(store));
export const hintsOf = store => store.saved.hints.filter(isCurrent(store));

const isSame = (a, b) => a.node === b.node && a.text.replace(/\.$/, '') === b.text;
const isSameAs = missing => problem => isSame(problem, missing);
const isNotIn = saved => missing => !saved.some(isSameAs(missing));
const shownProblems = store => {
  const saved = problemsOf(store);
  return [...saved, ...missingIn(graphOf(store)).filter(isNotIn(saved))];
};

export const viewOf = store => ({
  ...store, graph: graphOf(store), problems: shownProblems(store), hints: hintsOf(store), isDirty: isDirty(store),
  isEditable: canEdit(store), isWritable: canWrite(store), isBuiltIn: isBuiltIn(store)
});

const skillsIn = graph => [...new Set(graph.nodes.flatMap(skillsOf))];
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

const failedChoices = error => ({ error: error.message });
async function askChoices(store, teammate) {
  store.choices.set(teammate, null);
  store.choices.set(teammate, await store.ctx.api.workflowChoices(teammate).catch(failedChoices));
}

const isUnasked = store => name => !store.choices.has(name);
async function askAll(store, names) {
  await Promise.all(names.map(askChoices.bind(null, store)));
  await learnChoices(store);
  return true;
}
export async function learnChoices(store) {
  const missing = matesToAsk(graphOf(store), store.choices, store.selection).filter(isUnasked(store));
  return missing.length > 0 && askAll(store, missing);
}

const hasFailed = ([, choices]) => Boolean(choices?.error);
const forgetIn = store => ([name]) => store.choices.delete(name);
export const forgetFailedChoices = store => [...store.choices].filter(hasFailed).forEach(forgetIn(store));
