import { duration, emptyState, esc, integer, pageHeading, projectNames, render as join, tipAttrs } from '../format.js';
import { apiFilter } from '../state.js';
import { rowSession } from '../tables.js';

const NONE = '-';
const MINUTE = 60000;
const DAY = 1440 * MINUTE;
const ID_CHARS = 8;
const SESSION_LIMIT = 1000;
const PROJECT_KEY = new Set(['project']);
const DAY_TEXT = /^\d{4}-\d{2}-\d{2}$/;
const NO_RECORD = 'No session record';
const SUMMARY_MARKS = {
  prompt_fallback: ['first prompt', 'No model summary: this is the first prompt of the session'],
  pending: ['summary pending', 'The model summary is not written yet: this is the first prompt of the session']
};

const HEAD = { title: 'Journal', intro: 'One day of fleet runs, tasks and operator sessions. Open work is at the top.' };

const dayParams = (ctx, day) => {
  const filter = apiFilter(ctx.state.filters, PROJECT_KEY);
  return { ...(day ? { date: day } : {}), ...(filter.length ? { filter } : {}) };
};

const sessionParams = day => ({ from: day.from, to: day.to, limit: SESSION_LIMIT });
const noRows = () => ({ rows: [] });
const recordPair = row => [row.session_id, row.record_id];
const recordMap = body => Object.fromEntries((body.rows ?? []).filter(row => row.session_id).map(recordPair));

async function fetchDay(ctx, day, signal) {
  const journal = await ctx.api.journal(dayParams(ctx, day), signal);
  const sessions = await ctx.api.sessions(sessionParams(journal), signal).catch(noRows);
  return { day: journal, records: recordMap(sessions) };
}

const offsetMinutes = text => {
  const [, sign, hours, minutes] = /^([+-])(\d{2}):(\d{2})$/.exec(text ?? '') ?? [null, '+', '0', '0'];
  return (sign === '-' ? -1 : 1) * (Number(hours) * 60 + Number(minutes));
};

const localIso = (at, day) => new Date(Date.parse(at) + offsetMinutes(day.offset) * MINUTE).toISOString();
const localText = (iso, day) => iso.slice(0, 10) === day.date ? iso.slice(11, 16) : `${iso.slice(0, 10)} ${iso.slice(11, 16)}`;
const clockOf = (at, day) => at && Number.isFinite(Date.parse(at)) ? localText(localIso(at, day), day) : NONE;
const untilOf = (entry, day) => entry.in_flight ? 'in flight' : clockOf(entry.ended_at, day);

const minutesSince = at => (Date.now() - Date.parse(at)) / MINUTE;
const shortAge = minutes => minutes < 60 ? `${Math.max(0, Math.floor(minutes))}m` : duration(minutes);
const elapsedOf = at => at ? shortAge(minutesSince(at)) : NONE;
const ageOf = at => at ? `${shortAge(minutesSince(at))} ago` : NONE;
const dash = value => value || NONE;
const isToday = day => Date.now() < Date.parse(day.to);

const recordOf = (records, ids) => [...ids].reverse().map(id => records[id]).find(Boolean);
const fleetRecord = (entry, data) => recordOf(data.records, entry.session_ids ?? []);
const operatorRecord = (entry, data) => data.records[entry.session_id];

const badge = text => `<span class="badge">${esc(text)}</span>`;
const toolBadge = name => name ? `<span class="badge tool-badge" ${tipAttrs(`Last tool ${name}`)}>${esc(name)}</span>` : NONE;
const shortId = id => `<span class="record-id" data-tip="${esc(id)}">${esc(String(id).slice(0, ID_CHARS))}</span>`;
const clipped = (text, wide = '') => `<span class="clip${wide}" data-tip="${esc(dash(text))}">${esc(dash(text))}</span>`;

const allFleet = day => [...day.runs.flatMap(run => run.tasks), ...day.standalone];
const openFleet = day => allFleet(day).filter(entry => entry.in_flight);
const openOperator = day => day.operator.filter(entry => entry.in_flight);
const doneCount = day => allFleet(day).filter(entry => entry.status === 'done').length;

const stat = ([label, value, tip]) => `<div class="stat" ${tipAttrs(tip)}><small>${esc(label)}</small><strong>${esc(integer(value))}</strong></div>`;
const statRows = day => [
  ['In flight', openFleet(day).length + openOperator(day).length, 'Fleet tasks and operator sessions open now'],
  ['Completed tasks', doneCount(day), 'Fleet tasks done on this day'],
  ['Operator sessions', day.operator.length, 'Sessions you ran outside the fleet on this day']
];
const summaryStrip = day => `<div class="card stats journal-stats" data-part="summary">${join(statRows(day), stat)}</div>`;

const head = (name, note) => `<div class="section-head"><div><h2>${esc(name)}</h2><p>${esc(note)}</p></div></div>`;

const openButton = (record, label, inner) =>
  record ? `<button class="text-button" data-session="${esc(record)}" aria-label="Open session ${esc(label)}">${inner}</button>` : `<span ${tipAttrs(NO_RECORD)}>${inner}</span>`;

const facts = rows => `<dl class="flight-facts">${rows.map(([label, value]) => `<div><dt>${esc(label)}</dt><dd>${value}</dd></div>`).join('')}</dl>`;
const liveFacts = (startedAt, live) => facts([
  ['Elapsed', esc(elapsedOf(startedAt))],
  ['Last hook', esc(ageOf(live?.last_hook_at))],
  ['Last tool', toolBadge(live?.last_tool_name)]
]);
const flightLine = text => `<p class="flight-line" data-tip="${esc(dash(text))}">${esc(dash(text))}</p>`;
const flightHead = (kind, harness) => `<div class="flight-head"><span class="meta">${esc(kind)}</span>${badge(dash(harness))}</div>`;

const taskLabel = entry => [entry.task_id, entry.title].filter(Boolean).join(' ');
const fleetCard = (entry, i, scope) => `<article class="flight-card">${flightHead('Fleet task', entry.harness)}` +
  `<h3>${openButton(fleetRecord(entry, scope.data), taskLabel(entry), esc(taskLabel(entry)))}</h3>` +
  `<p class="meta">${esc(dash(entry.role))}</p>${liveFacts(entry.started_at, entry.live)}${flightLine(entry.live?.progress_line)}</article>`;

const projectLabel = (project, names) => names.get(project) ?? project;
const operatorCard = (entry, i, scope) => `<article class="flight-card">${flightHead('Operator session', entry.harness)}` +
  `<h3>${openButton(operatorRecord(entry, scope.data), entry.session_id, esc(dash(projectLabel(entry.project, scope.names))))}</h3>` +
  `<p class="meta">${esc(entry.session_id)}</p>${liveFacts(entry.started_at, entry.live)}${flightLine(entry.live?.prompt_line)}</article>`;

const flightBody = cards => cards ? `<div class="flight-grid">${cards}</div>` : emptyState('Nothing is in flight.');
const flightCards = scope => join(openFleet(scope.data.day), fleetCard, scope) + join(openOperator(scope.data.day), operatorCard, scope);
const flightSection = scope =>
  `<section class="card" data-part="flight">${head('In Flight', 'Open fleet tasks and operator sessions · ages update live')}${flightBody(flightCards(scope))}</section>`;

const rowOpen = record => record ? rowSession(record) : '';
const headCell = text => `<th>${esc(text)}</th>`;
const tableOf = (label, headings, rows) =>
  `<div class="table-scroll journal-table" aria-label="${esc(label)}"><table><thead><tr>${join(headings, headCell)}</tr></thead><tbody>${rows}</tbody></table></div>`;

const TASK_HEADINGS = ['Task', 'Title', 'Role', 'Harness', 'Start', 'End', 'Status', 'Summary'];
const taskRow = (entry, i, data) => `<tr ${rowOpen(fleetRecord(entry, data))}><td>${esc(dash(entry.task_id))}</td><td>${clipped(entry.title, ' clip-wide')}</td>` +
  `<td>${clipped(entry.role)}</td><td>${esc(dash(entry.harness))}</td><td>${esc(clockOf(entry.started_at, data.day))}</td>` +
  `<td>${esc(untilOf(entry, data.day))}</td><td>${esc(dash(entry.status))}</td><td>${clipped(entry.summary, ' clip-wide')}</td></tr>`;
const taskTable = (tasks, data) => tableOf('fleet tasks table', TASK_HEADINGS, join(tasks, taskRow, data));

const counted = (count, word) => `${integer(count)} ${word}${count === 1 ? '' : 's'}`;
const isWebUrl = text => /^https?:\/\//.test(text ?? '');
const prLink = url => isWebUrl(url) ? ` · <a href="${esc(url)}" rel="noreferrer" target="_blank">PR</a>` : '';
const runMeta = (run, names) => `<p class="meta run-meta">${esc(names.get(run.project) ?? run.project)} · ${esc(dash(run.branch))}${prLink(run.pr_url)}</p>`;
const openAttr = (id, closed) => closed.has(id) ? '' : ' open';

const runCard = (run, i, scope) => `<details class="card run-card"${openAttr(run.run_id, scope.closed)} data-run="${esc(run.run_id)}">` +
  `<summary><h3>${esc(run.title || run.slug)}</h3>${badge(run.status)}<span class="meta">${esc(counted(run.tasks.length, 'task'))}</span></summary>` +
  `${runMeta(run, scope.names)}${taskTable(run.tasks, scope.data)}</details>`;

const standaloneDetails = (entries, scope) => `<details class="card run-card"${openAttr('standalone', scope.closed)} data-run="standalone">` +
  `<summary><h3>Standalone sessions</h3><span class="meta">${esc(counted(entries.length, 'session'))}</span></summary>${taskTable(entries, scope.data)}</details>`;
const standaloneCard = scope => scope.data.day.standalone.length ? standaloneDetails(scope.data.day.standalone, scope) : '';

const runCards = scope => join(scope.data.day.runs, runCard, scope) + standaloneCard(scope);
const runsSection = scope =>
  `<section class="stack" data-part="runs">${head('Fleet Runs', 'Each run with its tasks · open a row for its session')}${runCards(scope) || emptyState('No fleet runs on this day.')}</section>`;

const summaryMark = source => SUMMARY_MARKS[source] ? ` <span class="summary-mark" ${tipAttrs(SUMMARY_MARKS[source][1])}>${esc(SUMMARY_MARKS[source][0])}</span>` : '';
const sessionCell = (entry, record) => record ? shortId(entry.session_id) : `${shortId(entry.session_id)} <span class="meta" ${tipAttrs(NO_RECORD)}>no record</span>`;

const OPERATOR_HEADINGS = ['Harness', 'Project', 'Start', 'End', 'Session', 'Summary'];
const operatorRow = (entry, i, { data, names }) => `<tr ${rowOpen(operatorRecord(entry, data))}><td>${badge(entry.harness)}</td>` +
  `<td>${clipped(projectLabel(entry.project, names), ' clip-wide')}</td><td>${esc(clockOf(entry.started_at, data.day))}</td><td>${esc(untilOf(entry, data.day))}</td>` +
  `<td>${sessionCell(entry, operatorRecord(entry, data))}</td><td class="summary-cell">${clipped(entry.summary, ' clip-wide')}${summaryMark(entry.summary_source)}</td></tr>`;

const operatorBody = rows => rows ? tableOf('operator sessions table', OPERATOR_HEADINGS, rows) : emptyState('No operator sessions on this day.');
const operatorSection = scope =>
  `<section class="card" data-part="operator">${head('Operator Sessions', 'Sessions you ran yourself · a mark shows a first prompt in place of a summary')}${operatorBody(join(scope.data.day.operator, operatorRow, scope))}</section>`;

const knownProjects = ctx => ctx.snapshot?.filter_options?.projects ?? [];
const projectOf = item => item.project;
const dayProjects = day => [...day.runs.map(projectOf), ...day.operator.map(projectOf)].filter(Boolean);
const namesOf = (ctx, day) => projectNames([...knownProjects(ctx), ...dayProjects(day)]);

const scopeOf = (data, ctx, closed) => ({ data, closed, names: namesOf(ctx, data.day) });
const sections = scope => [summaryStrip(scope.data.day), flightSection(scope), runsSection(scope), operatorSection(scope)].join('');
const bodyHtml = (data, ctx, closed = new Set()) => sections(scopeOf(data, ctx, closed));

const nextAttr = day => isToday(day) ? ' disabled' : '';
const dayBar = day => `<div class="day-bar" data-part="day-bar" role="group" aria-label="Journal day">` +
  `<button id="journal-prev" data-action="dayStep" data-step="-1" aria-label="Previous day">&lt;</button>` +
  `<input type="date" id="journal-day" data-action="pickDay" value="${esc(day.date)}" aria-label="Day">` +
  `<button id="journal-today" data-action="today">Today</button>` +
  `<button id="journal-next" data-action="dayStep" data-step="1" aria-label="Next day"${nextAttr(day)}>&gt;</button>` +
  `<span class="meta">UTC${esc(day.offset)}</span></div>`;

const render = (data, ctx) =>
  `${pageHeading(HEAD.title, HEAD.intro)}<div class="stack">${dayBar(data.day)}<div class="stack" data-part="journal">${bodyHtml(data, ctx)}</div></div>`;

async function load(store, ctx, signal) {
  store.seq += 1;
  store.data = await fetchDay(ctx, store.day, signal);
  return store.data;
}

const closedRuns = body => new Set([...body.querySelectorAll('details.run-card:not([open])')].map(node => node.dataset.run));
const focusedSession = (body, doc) => body.contains?.(doc?.activeElement) ? doc.activeElement.dataset?.session : undefined;
const sessionNode = (body, id) => [...body.querySelectorAll('[data-session]')].find(node => node.dataset.session === id);
const refocus = (body, id) => id && sessionNode(body, id)?.focus({ preventScroll: true });

function paintBody(root, data, ctx) {
  const body = root.querySelector('[data-part="journal"]');
  const focused = focusedSession(body, root.ownerDocument);
  body.innerHTML = bodyHtml(data, ctx, closedRuns(body));
  refocus(body, focused);
}

const isTyping = (root, input) => root.ownerDocument?.activeElement === input;

function paintBar(root, day) {
  const input = root.querySelector('#journal-day');
  input.value = isTyping(root, input) ? input.value : day.date;
  root.querySelector('#journal-next').disabled = isToday(day);
}

const isShown = root => root.querySelector('[data-part="journal"]') !== null;

function paint(store, root, data, ctx) {
  store.data = data;
  if (!isShown(root)) return;
  paintBody(root, data, ctx);
  paintBar(root, data.day);
}

function begin(store) {
  store.controller?.abort();
  store.controller = new AbortController();
  store.seq += 1;
  store.inflight += 1;
  return store.seq;
}

const settle = promise => promise.then(data => ({ data }), error => ({ error }));

const deliver = (store, plan, outcome) => outcome.error ? plan.onError(outcome.error) : paint(store, plan.root, outcome.data, plan.ctx);

async function request(store, plan) {
  const seq = begin(store);
  const outcome = await settle(fetchDay(plan.ctx, store.day, store.controller.signal));
  store.inflight -= 1;
  return seq === store.seq ? deliver(store, plan, outcome) : undefined;
}

function restoreDay(store, ctx, previous, error) {
  store.day = previous;
  ctx.toast(`Journal failed: ${error.message}`);
}

function change(store, ctx, element, day) {
  const onError = restoreDay.bind(null, store, ctx, store.day);
  store.day = day;
  return request(store, { ctx, root: element.closest('#view'), onError });
}

const ignore = () => {};
const live = (store, ctx, root) => store.data && !store.inflight ? request(store, { ctx, root, onError: ignore }) : undefined;

const shiftDay = (date, step) => new Date(Date.parse(`${date}T00:00:00Z`) + step * DAY).toISOString().slice(0, 10);
const shownDay = store => store.data?.day.date ?? store.day;
const dayStep = (store, element, ctx) => change(store, ctx, element, shiftDay(shownDay(store), Number(element.dataset.step)));
const pickDay = (store, element, ctx) => DAY_TEXT.test(element.value) ? change(store, ctx, element, element.value) : undefined;
const today = (store, element, ctx) => change(store, ctx, element, '');

const bindEntry = store => ([name, handle]) => [name, handle.bind(null, store)];
const bindAll = (actions, store) => Object.fromEntries(Object.entries(actions).map(bindEntry(store)));

export function createJournalView() {
  const store = { day: '', data: null, seq: 0, inflight: 0, controller: null };
  return { ...HEAD, load: load.bind(null, store), render, live: live.bind(null, store), actions: bindAll({ dayStep, pickDay, today }, store) };
}

export default createJournalView();
