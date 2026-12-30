import { integer, money, pageHeading, utcDate } from '../format.js';
import { EVENT_KEYS, apiFilter, boardChoice, rememberBoard } from '../state.js';
import { esc, fmtSeconds, formatActions } from './runs/format.js';
import checkin from './runs/checkin.js';
import triage from './runs/triage.js';
import plan from './runs/plan.js';
import strip from './runs/strip.js';
import lanes from './runs/lanes.js';
import treemap from './runs/treemap.js';
import dives from './runs/dives.js';
import fileViewer from './runs/file-viewer.js';
import workflowGraph from './runs/workflow-graph.js';

const HEAD = { title: 'Runs', intro: 'Each task-ledger run: is it moving, where did the time go, and what to break down next.' };
const MODES = [['checkin', 'Check-in', checkin], ['triage', 'Triage', triage], ['plan', 'Plan', plan]];
const MODE_MODULES = Object.fromEntries(MODES.map(([id, , module]) => [id, module]));
const TABS = [['verdict', 'Verdict'], ['map', 'Map']];
const WORKFLOW_TAB = ['workflow', 'Workflow'];
const TASK_STATES = ['done', 'running', 'landing', 'queued', 'held', 'future', 'cancelled'];
const CHILDREN = [checkin, triage, plan, strip, lanes, treemap, dives, fileViewer];
const EMPTY = 'No task-ledger run yet. A run shows here once the orchestrator starts one with horch ledger run new, or a worker queues a solo task with horch ledger task.';
const NO_RUN = 'Pick a run from the list.';
const LIST_REFRESH_MS = 30000;
const BOARD_REFRESH_MS = 5000;

const runsOf = list => (list.workspaces ?? []).flatMap(group => group.runs ?? []);
const findRun = (list, slug) => runsOf(list).find(run => run.slug === slug);
const isActive = run => run?.status === 'active';
const defaultMode = (list, slug) => isActive(findRun(list, slug)) ? 'checkin' : 'plan';
const defaultScope = mode => mode === 'plan' ? 'project' : 'run';

function resolve(runs, list, storage) {
  const run = runs.run || list.default_run || '';
  const mode = runs.mode || defaultMode(list, run);
  return { ...runs, run, mode, board: boardChoice(runs.board, storage), scope: runs.scope || defaultScope(mode) };
}

const boardParams = state => ({ scope: state.scope, as_of: state.as_of });
const settle = promise => promise.then(data => ({ data }), error => ({ error }));
const noAgents = () => ({ rows: [] });
const unknownAgents = () => ({ rows: null });
const agentsFor = (ctx, list, state, signal) => isActive(findRun(list, state.run)) ? ctx.api.agents(signal).catch(unknownAgents) : Promise.resolve(noAgents());

const NO_BOARD = { board: null, boardError: '', agents: [], ...workflowGraph.NO_GRAPH };
const boardResult = ([board, agents, graph]) => ({ board: board.data ?? null, boardError: board.error?.message ?? '', agents: agents.rows, ...graph });
const loadedBoard = (ctx, list, state, signal) =>
  Promise.all([settle(ctx.api.runBoard(state.run, boardParams(state), signal)), agentsFor(ctx, list, state, signal), workflowGraph.load(ctx, state.run, signal)]).then(boardResult);
const boardOf = (ctx, list, state, signal) => state.run ? loadedBoard(ctx, list, state, signal) : Promise.resolve(NO_BOARD);

const diveOf = async (part, ctx, signal) => part.board && part.state.dive.length ? dives.load(part, ctx, signal) : null;

function keepList(store, list) {
  store.list = list;
  store.listAt = Date.now();
  return list;
}

function endListRequest(store) {
  store.listRequest = null;
}

function requestList(store, ctx) {
  store.listRequest ??= ctx.api.runsList({}).then(keepList.bind(null, store)).finally(endListRequest.bind(null, store));
  return store.listRequest;
}

const costParams = ({ board, state }) => ({ by: 'run', from: board.run.started_at, to: state.as_of, filter: apiFilter([['run', board.run.slug]], EVENT_KEYS) });
const fetchCost = async (part, ctx, signal) => ctx.api.breakdown(costParams(part), signal);
const costOf = (part, ctx, signal) => part.board ? settle(fetchCost(part, ctx, signal)) : null;

const listOf = (store, ctx) => store.list ? Promise.resolve(store.list) : requestList(store, ctx);

const isLost = part => part.state.board === 'workflow' && !workflowGraph.isPresent(part);
const withPresentTab = part => isLost(part) ? { ...part, state: { ...part.state, board: 'verdict' } } : part;

async function fetchBoard(ctx, list, signal) {
  const state = resolve(ctx.state.runs, list, ctx.storage);
  const part = withPresentTab({ list, state, ...await boardOf(ctx, list, state, signal) });
  const [diveData, mapData, cost] = await Promise.all([diveOf(part, ctx, signal), part.board ? treemap.load(part, ctx, signal) : null, costOf(part, ctx, signal)]);
  return { ...part, diveData, mapData, cost };
}

const fetchAll = async (store, ctx, signal) => fetchBoard(ctx, await listOf(store, ctx), signal);

const pressed = (value, current) => `aria-pressed="${value === current}"`;
const modeButton = current => ([id, title]) =>
  `<button id="rb-mode-${id}" data-action="run-mode" data-mode="${id}" ${pressed(id, current)}>${title}</button>`;
const tabButton = current => ([id, title]) =>
  `<button id="rb-tab-${id}" data-action="run-tab" data-board="${id}" ${pressed(id, current)}>${title}</button>`;
const tabsOf = data => workflowGraph.isPresent(data) ? [...TABS, WORKFLOW_TAB] : TABS;
const modeBar = ({ state, ...data }) =>
  `<div class="rb-bar"><div class="segmented rb-modes" role="group" aria-label="Mode">${MODES.map(modeButton(state.mode)).join('')}</div>`
  + `<div class="segmented rb-tabs" role="group" aria-label="Board">${tabsOf(data).map(tabButton(state.board)).join('')}</div></div>`;

const stageText = stageLine => (stageLine?.stages ?? []).map(stage => stage.name === stageLine.current ? `[${stage.name}]` : stage.name).join(' · ');
const stageBadge = stageLine => stageLine?.current ? `<span class="rb-pill">${esc(stageLine.current)}</span>` : '';
const headlineLine = headline => headline?.text ? `<span class="rb-run-headline">${esc(headline.text)}</span>` : '';
const runLabel = run => run.title ? `${run.slug} · ${run.title}` : run.slug;
const isStale = run => run.stale_days != null;
const isShown = run => !isStale(run);
const staleText = run => `stale · no activity for ${run.stale_days} d`;
const runNote = run => isStale(run) ? `<span class="rb-run-headline">${esc(staleText(run))}</span>` : headlineLine(run.headline);

const runItem = current => run =>
  `<li><button class="rb-run" id="rb-run-${esc(run.slug)}" data-action="run-pick" data-run="${esc(run.slug)}" ${pressed(run.slug, current)}>`
  + `<span class="rb-run-title"><span class="rb-run-slug">${esc(runLabel(run))}</span>${stageBadge(run.stage_line)}<span class="rb-status rb-status-${esc(run.status)}">${esc(run.status)}</span></span>`
  + `${runNote(run)}</button></li>`;

const totalRow = group => group.workspace_total_headline?.text
  ? `<p class="rb-ws-total"><strong>Workspace total</strong> <span>${esc(group.workspace_total_headline.text)}</span></p>` : '';
const orchestratorOf = group => group.orchestrator?.role ? `<small class="meta" data-tip="Live orchestrator of this workspace">● ${esc(group.orchestrator.role)}</small>` : '';
const isRawId = group => Boolean(group.workspace_id) && group.label === group.workspace_id;
const readableLabel = (group, runs) => `<span data-tip="Herdr workspace ${esc(group.workspace_id)}">${esc(runs[0].slug)} workspace</span>`;
const labelOf = (group, runs) => isRawId(group) ? readableLabel(group, runs) : esc(group.label);
const workspaceSection = (group, runs, current) =>
  `<section class="rb-ws"><h2>${labelOf(group, runs)} ${orchestratorOf(group)}</h2>${totalRow(group)}<ul class="rb-runs">${runs.map(runItem(current)).join('')}</ul></section>`;
const shownRuns = group => (group.runs ?? []).filter(isShown);
const workspace = current => group => shownRuns(group).length ? workspaceSection(group, shownRuns(group), current) : '';

const staleRuns = list => runsOf(list).filter(isStale);
const staleOpen = (data, runs) => data.staleOpen || runs.some(run => run.slug === data.state.run);
const staleGroup = (data, runs) =>
  `<details class="rb-ideas rb-stale"${openAttribute(staleOpen(data, runs))}><summary id="rb-stale" data-action="run-stale">Active runs with no activity for 24 h · ${runs.length}</summary><ul class="rb-runs">${runs.map(runItem(data.state.run)).join('')}</ul></details>`;
const stale = data => staleRuns(data.list).length ? staleGroup(data, staleRuns(data.list)) : '';

const ideaItem = idea =>
  `<li class="rb-idea"><span class="rb-run-slug">${esc(idea.slug)}</span><span class="meta">${esc(stageText(idea.stage_line))}</span><span class="rb-pill rb-pill-dim">${esc(idea.estimate || 'not estimated')}</span></li>`;
const ideaGroup = (items, isOpen) =>
  `<details class="rb-ideas"${openAttribute(isOpen)}><summary id="rb-ideas" data-action="run-ideas">Ideas before build (no run yet) · ${items.length}</summary><ul class="rb-runs">${items.map(ideaItem).join('')}</ul></details>`;
const ideas = data => data.list.pre_run_ideas?.length ? ideaGroup(data.list.pre_run_ideas, data.ideasOpen) : '';

const picker = data => `<div class="rb-picker" role="navigation" aria-label="Runs">${(data.list.workspaces ?? []).map(workspace(data.state.run)).join('')}${stale(data)}${ideas(data)}</div>`;

const countOf = tasks => state => [state, tasks.filter(task => task.state === state).length];
const hasCount = ([, count]) => count > 0;
const countText = ([state, count]) => `<span class="rb-count rb-count-${state}">${count} ${state}</span>`;
const counts = tasks => `<p class="rb-counts" role="status"><strong>${tasks.length} tasks</strong> ${TASK_STATES.map(countOf(tasks)).filter(hasCount).map(countText).join(' · ')}</p>`;
const branchOf = run => run.branch ? `<span class="meta">${esc(run.branch)}</span>` : '';
const openAttribute = isOpen => isOpen ? ' open' : '';

const NO_BILL = 'at list price. This is not a bill: the fleet runs on a subscription.';
const withoutPrice = events => events === 1 ? '1 event without a price' : `${integer(events)} events without a price`;
const isPriced = totals => totals.events > totals.unpriced_events;
const unpricedNote = ({ unpriced_events: events }) => events > 0 ? ` * ${withoutPrice(events)} ${events === 1 ? 'is' : 'are'} not in this total.` : '';
const pricedText = totals => `<strong>${esc(money(totals.cost_usd, totals.unpriced_events))}</strong> ${NO_BILL}${unpricedNote(totals)}`;
const totalCost = totals => isPriced(totals) ? pricedText(totals) : `The cost is not known: this run has ${withoutPrice(totals.unpriced_events)}.`;
const startsLate = (startsAt, run) => Boolean(startsAt) && utcDate(startsAt) > utcDate(run.started_at);
const lateNote = (startsAt, run) => startsLate(startsAt, run) ? ` The records start on ${utcDate(startsAt)}, after the start of the run.` : '';
const exploreButton = ({ board: { run }, state }) =>
  `<button class="rb-link" id="rb-cost" data-action="run-cost" data-run="${esc(run.slug)}" data-from="${esc(run.started_at)}" data-to="${esc(state.as_of)}">Open in Explore</button>`;
const knownCost = (part, { totals, data_starts_at: startsAt }) => totals.events > 0
  ? `${totalCost(totals)}${lateNote(startsAt, part.board.run)} ${exploreButton(part)}` : 'No cost is recorded for this run.';
const costText = part => part.cost.error ? `Could not read the cost of this run: ${esc(part.cost.error.message)}` : knownCost(part, part.cost.data);
const costLine = part => `<p class="rb-cost">${costText(part)}</p>`;

const runHead = part => {
  const { run, tasks = [] } = part.board;
  return `<div class="rb-head"><h2>${esc(run.slug)}</h2><span class="rb-status rb-status-${esc(run.status)}">${esc(run.status)}</span>${branchOf(run)}</div>${counts(tasks)}${costLine(part)}`;
};

const mapTab = (part, ctx, module) => `${module.banner?.(part, ctx) ?? ''}${strip.render(part, ctx)}${treemap.render(part, ctx)}`;
const verdictTab = (part, ctx, module) => module.render(part, ctx);
const TAB_CONTENT = { verdict: verdictTab, map: mapTab, workflow: workflowGraph.render };
const content = (part, ctx) => part.state.dive.length ? dives.render(part, ctx) : TAB_CONTENT[part.state.board](part, ctx, MODE_MODULES[part.state.mode]);
const boardFailed = data => `<section class="card rb-card"><p class="form-error" role="alert">Could not load run ${esc(data.state.run)}: ${esc(data.boardError)}</p><button data-command="retry-view">Retry</button></section>`;
const noRun = () => `<section class="card rb-card"><p class="note">${esc(NO_RUN)}</p></section>`;
const boardPart = (data, ctx) => `${runHead(data)}${modeBar(data)}<div class="rb-content">${content(data, ctx)}</div>`;
const mainOf = (data, ctx) => data.board ? boardPart(data, ctx) : (data.boardError ? boardFailed(data) : noRun());
const isEmpty = list => !runsOf(list).length && !list.pre_run_ideas?.length;
const emptyCard = () => `<section class="card rb-empty"><p class="note">${esc(EMPTY)}</p></section>`;
const body = (data, ctx) => isEmpty(data.list) ? emptyCard() : `<div class="rb-layout">${picker(data)}<div class="rb-main">${mainOf(data, ctx)}</div></div>`;

async function load(store, ctx, signal) {
  store.seq += 1;
  store.data = await fetchAll(store, ctx, signal);
  store.boardAt = Date.now();
  return store.data;
}

const isBoardRun = (run, board) => run.run_id === board.run.run_id;
const withBoardHeadline = board => run => isBoardRun(run, board) ? { ...run, headline: board.headline } : run;
const headlinesOf = runs => runs.map(run => run.headline).filter(Boolean);
const totalOf = runs => headlinesOf(runs).length > 1 ? { text: workspaceTotalText(headlinesOf(runs)) } : null;
const freshGroup = (group, board) => {
  const runs = group.runs.map(withBoardHeadline(board));
  return { ...group, runs, workspace_total_headline: totalOf(runs) };
};
const holdsBoardRun = (group, board) => (group.runs ?? []).some(run => isBoardRun(run, board));
const groupWithBoardHeadline = board => group => holdsBoardRun(group, board) ? freshGroup(group, board) : group;
const isLiveBoard = data => Boolean(data.board?.headline?.text) && !data.state.as_of;
const listWithBoardHeadline = (list, data) => isLiveBoard(data) ? { ...list, workspaces: (list.workspaces ?? []).map(groupWithBoardHeadline(data.board)) } : list;
const shown = store => ({ ...store.data, list: listWithBoardHeadline(store.list ?? store.data.list, store.data), ideasOpen: store.ideasOpen, staleOpen: store.staleOpen });

const PART_SEPARATOR = ' · ';
const FURTHEST_FROM_LANDING_FIRST = ['PR not opened yet', 'PR open, merge not recorded yet', 'run not closed yet'];
const firstMatch = (rules, value) => rules.find(([applies]) => applies(value))[1](value);
const always = () => true;
const sumOf = (headlines, read) => headlines.reduce((sum, headline) => sum + read(headline), 0);
const effortOf = headlines => ({
  done: sumOf(headlines, h => h.done_by_work_time.done_tasks),
  doneWork: sumOf(headlines, h => h.done_by_work_time.done_work_s),
  open: sumOf(headlines, h => h.left.open_tasks),
  thin: sumOf(headlines, h => h.left.thin_open_count),
  rough: sumOf(headlines, h => h.left.rough_open_count),
  openWork: sumOf(headlines, h => h.left.open_p50_s)
});

const isUnknownShare = effort => effort.thin > 0 || effort.doneWork + effort.openWork === 0;
const roundedShare = effort => Math.min(99, Math.floor((effort.doneWork * 200 + effort.doneWork + effort.openWork) / (2 * (effort.doneWork + effort.openWork))));
const knownShare = effort => isUnknownShare(effort) ? null : roundedShare(effort);
const percentDone = effort => effort.done + effort.open === 0 ? null : (effort.open === 0 ? 100 : knownShare(effort));
const roughTasks = count => count === 1 ? '1 task rough' : `${count} tasks rough`;
const taskCount = effort => `${effort.done}/${effort.done + effort.open} tasks`;
const percentText = (effort, pct) => effort.rough
  ? `about ${pct} % done by work time (${taskCount(effort)}, ${roughTasks(effort.rough)})`
  : `${pct} % done by work time (${taskCount(effort)})`;
const doneText = effort => percentDone(effort) === null ? `no estimate (${taskCount(effort)})` : percentText(effort, percentDone(effort));

const workerTime = seconds => `${fmtSeconds(Math.ceil(seconds / 60) * 60)} of worker time`;
const aboutWorkerTime = seconds => seconds === 0 ? 'under 1 m' : `about ${workerTime(seconds)}`;
const tasksLeft = count => count === 1 ? '1 task left' : `${count} tasks left`;
const OPEN_LEFT_TEXTS = [
  [effort => effort.thin === effort.open, () => 'no estimate'],
  [effort => effort.thin > 0, effort => `at least ${workerTime(effort.openWork)} (${effort.thin} no estimate)`],
  [effort => effort.rough > 0, effort => `${aboutWorkerTime(effort.openWork)} (${roughTasks(effort.rough)})`],
  [always, effort => aboutWorkerTime(effort.openWork)]
];
const openLeftText = effort => `${tasksLeft(effort.open)}, ${firstMatch(OPEN_LEFT_TEXTS, effort)}`;
const leftText = effort => effort.open === 0 ? tasksLeft(0) : openLeftText(effort);

const recordedWaits = headline => headline.waits_on_you.recorded_count;
const WAIT_SOURCES = ['questions', 'gates'];
const isUnrecordedIn = headlines => source => headlines.some(headline => headline.waits_on_you.unrecorded_sources.includes(source));
const waitsCountText = (count, unrecorded) => count === 0 && unrecorded.length ? `waits on you: 0 held (${unrecorded.join('/')} not recorded yet)` : `waits on you: ${count}`;
const waitsText = headlines => waitsCountText(sumOf(headlines, recordedWaits), WAIT_SOURCES.filter(isUnrecordedIn(headlines)));

const landingRank = waitsFor => FURTHEST_FROM_LANDING_FIRST.indexOf(waitsFor);
const furthestFromLanding = (left, right) => landingRank(right) < landingRank(left) ? right : left;
const doneTotal = (gates, waits) => gates.length
  ? { status: 'run_gate_not_run', gate: parallelTotal(gates) }
  : { status: 'tasks_done', waits_for: waits.reduce(furthestFromLanding) };
const DONE_PARTS = { run_gate_not_run: total => ['gate', total.gate], tasks_done: total => ['wait', total.waits_for] };
const donePart = total => DONE_PARTS[total.status]?.(total);
const isMissing = part => !part;
const isKind = kind => ([key]) => key === kind;
const partValue = ([, value]) => value;
const valuesOf = (parts, kind) => parts.filter(isKind(kind)).map(partValue);
const doneOf = parts => parts.some(isMissing) ? null : doneTotal(valuesOf(parts, 'gate'), valuesOf(parts, 'wait'));
const allTasksDone = totals => doneOf(totals.map(donePart));

const KNOWN_RANGE = new Set(['range', 'about', 'at_least']);
const HAS_GAPS = new Set(['at_least', 'no_estimate', 'not_estimated', 'abandoned']);
const widerBound = (bound, total) => bound ? [Math.max(bound[0], total.low_s), Math.max(bound[1], total.high_s)] : [total.low_s, total.high_s];
function addTotal(acc, total) {
  if (total.status === 'run_gate_not_run') return addTotal(acc, total.gate);
  return {
    bound: KNOWN_RANGE.has(total.status) ? widerBound(acc.bound, total) : acc.bound,
    partial: acc.partial || HAS_GAPS.has(total.status),
    rough: acc.rough + (total.status === 'about' ? total.rough_tasks : 0),
    missing: [...acc.missing, ...(total.missing ?? [])]
  };
}
const missingOf = acc => [...new Set(acc.missing)].sort();
const rangeOf = acc => ({ low_s: acc.bound[0], high_s: acc.bound[1] });
const BOUND_TOTALS = [
  [acc => acc.partial, acc => ({ status: 'at_least', ...rangeOf(acc), missing: missingOf(acc) })],
  [acc => acc.rough > 0, acc => ({ status: 'about', ...rangeOf(acc), rough_tasks: acc.rough })],
  [always, acc => ({ status: 'range', ...rangeOf(acc) })]
];
const boundTotal = acc => firstMatch(BOUND_TOTALS, acc);
const accTotal = acc => acc.bound ? boundTotal(acc) : { status: 'no_estimate', missing: missingOf(acc) };
const EMPTY_ACC = { bound: null, partial: false, rough: 0, missing: [] };
const unlandedOf = totals => totals.filter(total => total.status !== 'landed');
const openTotal = totals => allTasksDone(totals) ?? accTotal(totals.reduce(addTotal, EMPTY_ACC));
const parallelTotal = totals => unlandedOf(totals).length ? openTotal(unlandedOf(totals)) : { status: 'landed' };

const span = total => total.low_s === total.high_s ? fmtSeconds(total.low_s) : `${fmtSeconds(total.low_s)} to ${fmtSeconds(total.high_s)}`;
const TOTAL_TEXTS = {
  run_gate_not_run: total => `all tasks done${PART_SEPARATOR}run gate not run yet, ${landsInText(total.gate)}`,
  range: span,
  about: total => `about ${span(total)} (${roughTasks(total.rough_tasks)})`,
  at_least: total => `at least ${span(total)}`,
  no_estimate: () => 'no estimate',
  not_estimated: () => 'not estimated',
  tasks_done: total => `all tasks done${PART_SEPARATOR}${total.waits_for}`,
  landed: () => 'merged',
  abandoned: () => 'abandoned'
};
const totalText = total => TOTAL_TEXTS[total.status](total);
const LANDS_IN_TEXTS = { range: total => `lands in ${totalText(total)}`, about: total => `lands in ${totalText(total)}`, at_least: total => `lands in ${totalText(total)}`, no_estimate: () => 'lands in: no estimate' };
const landsInText = total => (LANDS_IN_TEXTS[total.status] ?? totalText)(total);

const landsTotal = headline => headline.lands_in.total;

function workspaceTotalText(headlines) {
  const effort = effortOf(headlines);
  const lands = parallelTotal(headlines.map(landsTotal));
  return [doneText(effort), leftText(effort), landsInText(lands), waitsText(headlines)].join(PART_SEPARATOR);
}

function render(store, data, ctx) {
  store.data = data ?? store.data;
  store.markup = body(shown(store), ctx);
  return `${pageHeading(HEAD.title, HEAD.intro)}<div data-part="runs">${store.markup}</div>`;
}

const focusedId = box => box.ownerDocument?.activeElement?.closest?.('[data-part="runs"] [id]')?.id;
const refocus = (box, id) => id && box.querySelector(`#${CSS.escape(id)}`)?.focus({ preventScroll: true });

function rewrite(store, box, markup) {
  if (!box || markup === store.markup) return;
  const id = focusedId(box);
  store.markup = markup;
  box.innerHTML = markup;
  refocus(box, id);
}

function showLatest(store, ctx, root, data) {
  store.data = data;
  rewrite(store, root.querySelector('[data-part="runs"]'), body(shown(store), ctx));
}

const show = (store, seq, ctx, root, data) => seq === store.seq && showLatest(store, ctx, root, data);
const keepShown = () => undefined;
const isFresh = run => isActive(run) && !isStale(run);
const isLive = store => Boolean(store.data?.board) && isFresh(findRun(store.list ?? store.data.list, store.data.state.run)) && !store.data.state.as_of && !store.data.state.dive.length;

function endBoardRequest(store) {
  store.boardRequest = null;
}

function refreshBoard(store, ctx, root) {
  store.seq += 1;
  store.boardAt = Date.now();
  const shownLatest = show.bind(null, store, store.seq, ctx, root);
  store.boardRequest = fetchBoard(ctx, store.list ?? store.data.list).then(shownLatest, keepShown).finally(endBoardRequest.bind(null, store));
  return store.boardRequest;
}

const repaintList = (store, ctx, root) => store.data && showLatest(store, ctx, root, store.data);
const listIsOld = store => !store.listRequest && Date.now() - (store.listAt ?? 0) >= LIST_REFRESH_MS;
const refreshList = (store, ctx, root) => requestList(store, ctx).then(repaintList.bind(null, store, ctx, root), keepShown);
const boardIsOld = store => Date.now() - store.boardAt >= BOARD_REFRESH_MS;
const boardDue = store => isLive(store) && !store.boardRequest && boardIsOld(store);

function live(store, ctx, root) {
  const list = listIsOld(store) ? refreshList(store, ctx, root) : undefined;
  const board = boardDue(store) ? refreshBoard(store, ctx, root) : undefined;
  return Promise.all([list, board]);
}

const pickRun = (element, ctx) => ctx.navigateToRun({ run: element.dataset.run });
const isOnWorkflow = ctx => boardChoice(ctx.state.runs.board, ctx.storage) === 'workflow';
const leaveWorkflow = ctx => isOnWorkflow(ctx) ? { board: 'verdict' } : {};
const pickMode = (element, ctx) => ctx.setRuns({ mode: element.dataset.mode, dive: [], ...leaveWorkflow(ctx) }, { push: true });

function pickTab(element, ctx) {
  rememberBoard(ctx.storage, element.dataset.board);
  ctx.setRuns({ board: element.dataset.board, dive: [] }, { push: true });
}

const ownActions = {
  'run-pick': pickRun,
  'run-cost': (element, ctx) => ctx.openRunCost(element.dataset),
  'run-mode': pickMode,
  'run-tab': pickTab,
  'run-dive': (element, ctx) => ctx.pushDive(element.dataset.dive),
  'run-back': (element, ctx) => ctx.popDive()
};

const childActions = () => Object.assign({}, ...CHILDREN.map(child => child.actions ?? {}));

function toggleIdeas(store, element) {
  store.ideasOpen = !element.closest('details').open;
}

function toggleStale(store, element) {
  store.staleOpen = !element.closest('details').open;
}

export function createRunsView() {
  const store = { data: null, markup: '', seq: 0, ideasOpen: false, staleOpen: false, list: null, listAt: 0, listRequest: null, boardRequest: null, boardAt: 0 };
  return {
    ...HEAD,
    headings: ['.rb-dive h1', '.rb-main h2'],
    load: load.bind(null, store),
    render: render.bind(null, store),
    live: live.bind(null, store),
    actions: { ...childActions(), ...formatActions, ...ownActions, 'run-ideas': toggleIdeas.bind(null, store), 'run-stale': toggleStale.bind(null, store) }
  };
}

export default createRunsView();
