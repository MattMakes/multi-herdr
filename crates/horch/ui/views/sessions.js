import { timeline } from '../charts.js';
import { clock, colorClass, esc, integer, money, projectNames, shortDate, utcDate } from '../format.js';
import { applyPlan, livePlan, liveTable, matchesFilters, sameRows } from '../live.js';
import { eventQuery, iso, timeWindow } from '../state.js';
import { rowSession, shownRows, table } from '../tables.js';

const DAY = 86400000;
const PAGE_SIZE = 200;
const TIMELINE_LIMIT = 1000;
const SEARCH_DELAY_MS = 250;
const RECORDS = 'session records';
const LIVE = 'live sessions';
const LIVE_LIMIT = 10;
const DASH = '—';
const SORT_HOOK = `<button data-sort="${RECORDS}"`;
const SORT_ACTION = `<button data-action="sortRecords" data-sort="${RECORDS}"`;
const SEARCH_FIELDS = ['role', 'teammate', 'via', 'agent', 'model', 'phase', 'plan', 'run', 'task_head', 'project', 'record_id'];
const STATE_WORDS = { done: 'DONE', failed: 'Failed', planned: 'Planned' };

const freshQuery = () => ({ q: '', sort: { index: 1, direction: -1 }, offset: 0, day: null });

const viaBadge = via => via ? ` <span class="badge" data-tip="Ran as ${esc(via)}">&gt;${esc(via)}</span>` : '';
const roleTip = row => [row.role, row.teammate].filter(Boolean).join(' · ');
const swatch = (name, roster) => `<span class="swatch ${colorClass(name, roster)}"></span>`;
const roleButton = (row, roster) =>
  `<button class="text-button" data-session="${esc(row.record_id)}" aria-label="Open session ${esc(row.role)}">${swatch(row.teammate, roster)}<span class="clip" data-tip="${esc(roleTip(row))}">${esc(row.role)}</span></button>`;
const roleHtml = roster => (_, row) => roleButton(row, roster) + viaBadge(row.via);
const runOrPlan = row => row.run ?? row.plan ?? null;
const runPlanHtml = (_, row) => `<span class="clip clip-wide" data-tip="${esc(`Run ${row.run ?? DASH} · plan ${row.plan ?? DASH}`)}">${esc(runOrPlan(row) ?? DASH)}</span>`;
const liveWord = row => row.idle ? 'Idle' : 'Live';
export const stateWord = row => row.live ? liveWord(row) : STATE_WORDS[row.status] ?? 'Closed';
const startText = value => `${shortDate(value)} ${clock(value)}`;
const minutesText = value => Number.isFinite(value) ? value.toFixed(1) : DASH;
const costText = (value, row) => money(value, row.unpriced_events);
const projectOf = names => row => names.get(row.project) ?? row.project ?? null;

const recordColumns = (names, roster) => [
  { key: 'role', label: 'Role', value: row => row.role, html: roleHtml(roster) },
  { key: 'started_at', label: 'Start (UTC)', value: row => row.started_at, format: startText },
  { key: 'project', label: 'Project', value: projectOf(names), tip: 'Project base name' },
  { key: 'model', label: 'Model', value: row => row.model, clip: true },
  { key: 'phase', label: 'Phase', value: row => row.phase, clip: true },
  { key: 'run', label: 'Run / Plan', value: runOrPlan, html: runPlanHtml },
  { key: 'fresh', label: 'Fresh', value: row => row.fresh, format: integer },
  { key: 'cache_read', label: 'Cache read', value: row => row.tokens.cache_read, format: integer },
  { key: 'output', label: 'Output', value: row => row.tokens.output, format: integer },
  { key: 'cost', label: 'Cost', value: row => row.cost_usd, format: costText, bar: true },
  { key: 'minutes', label: 'Minutes', value: row => row.minutes, format: minutesText },
  { key: 'state', label: 'State', value: stateWord }
];
const SORT_KEYS = recordColumns(new Map(), []).map(column => column.key);

const rosterOf = ctx => ctx.snapshot?.filter_options?.teammates ?? [];
const knownProjects = ctx => ctx.snapshot?.filter_options?.projects ?? [];
const rowProjects = rows => rows.map(row => row.project).filter(Boolean);
const namesFor = (ctx, rows) => projectNames([...knownProjects(ctx), ...rowProjects(rows)]);

const dayStart = text => Date.parse(`${text}T00:00:00Z`);
const firstDay = ([from]) => utcDate(from);
const lastDay = ([, to]) => utcDate(to - 1);
const isDayText = text => /^\d{4}-\d{2}-\d{2}$/.test(text ?? '');
const latestOr = (window, day) => isDayText(day) ? day : lastDay(window);
const clampDay = (window, day) => [firstDay(window), latestOr(window, day), lastDay(window)].sort()[1];
const dayBounds = (window, day) => [Math.max(window[0], dayStart(day)), Math.min(window[1], dayStart(day) + DAY)];
const direction = sort => sort.direction > 0 ? 'asc' : 'desc';

const recordParams = (base, query) => ({ ...base, q: query.q, sort: SORT_KEYS[query.sort.index], dir: direction(query.sort), limit: PAGE_SIZE, offset: query.offset });

function timelineParams(base, query, window) {
  const [from, to] = dayBounds(window, query.day);
  return { ...base, from: iso(from), to: iso(to), q: query.q, sort: 'started_at', dir: 'asc', limit: TIMELINE_LIMIT };
}

const FETCHES = {
  records: (ctx, request, signal) => ctx.api.sessions(recordParams(request.base, request.query), signal),
  timeline: (ctx, request, signal) => ctx.api.sessions(timelineParams(request.base, request.query, request.window), signal)
};

function requestOf(ctx, query) {
  const now = Date.now();
  const window = timeWindow(ctx.state, now);
  return { window, base: eventQuery(ctx.state, now), query: { ...query, day: clampDay(window, query.day) } };
}

const fetchPart = (ctx, request, signal) => name => FETCHES[name](ctx, request, signal).then(body => [name, body]);
const fetchParts = async (ctx, request, signal, names) => Object.fromEntries(await Promise.all(names.map(fetchPart(ctx, request, signal))));

function startRequest(store) {
  store.controller?.abort();
  store.controller = new AbortController();
  store.seq += 1;
  return store.seq;
}

async function load(store, ctx, signal) {
  startRequest(store);
  store.pending = null;
  const request = requestOf(ctx, { ...store.query, offset: 0 });
  store.query = request.query;
  const parts = await fetchParts(ctx, request, signal, ['records', 'timeline']);
  store.data = { window: request.window, query: request.query, ...parts };
  return store.data;
}

const searchText = row => SEARCH_FIELDS.map(field => String(row[field] ?? '')).join('\u0000').toLowerCase();
const matchesSearch = q => row => !q || searchText(row).includes(q.toLowerCase());
const keepsRow = (filters, q) => row => matchesFilters(row, filters) && matchesSearch(q)(row);
const liveRows = (ctx, q) => (ctx.snapshot?.snapshot?.live ?? []).filter(keepsRow(ctx.state.filters, q));

const section = (name, body, { part, control = '', note = '' }) =>
  `<section class="card"><div class="section-head"><div><h2>${esc(name)}</h2><p data-part="${part}-note">${esc(note)}</p></div>${control}</div><div data-part="${part}">${body}</div></section>`;

const counted = (count, noun) => `${integer(count)} ${noun}${count === 1 ? '' : 's'}`;
const timelineNote = data => {
  const shown = data.timeline.rows.length;
  const more = data.timeline.total > shown ? ` · first ${integer(shown)}` : '';
  return `${counted(data.timeline.total, 'session')} · bubble size represents spend${more}`;
};
const timelineBody = (data, ctx) => timeline(data.timeline.rows, data.query.day, { roster: rosterOf(ctx) });
const dayInput = data =>
  `<label>Day (UTC)<input type="date" data-action="day" min="${firstDay(data.window)}" max="${lastDay(data.window)}" value="${esc(data.query.day)}"></label>`;

const liveNote = rows => counted(rows.length, 'live pane');
const liveOptions = ctx => ({ id: LIVE, projects: knownProjects(ctx), roster: rosterOf(ctx), sort: ctx.state.sorts?.[LIVE], ...shownRows(ctx.state, LIVE, LIVE_LIMIT) });
const liveBody = (rows, ctx) => liveTable(rows, liveOptions(ctx));

const searchInput = data =>
  `<label>Search sessions<input type="search" data-action="search" value="${esc(data.query.q)}" placeholder="Role, model or task" aria-describedby="session-records-count"></label>`;

const rangeText = ({ total, offset, rows }) => `Rows ${integer(offset + 1)}–${integer(offset + rows.length)} of ${integer(total)}`;
const countText = records => records.total ? rangeText(records) : 'No sessions match this selection.';
const pageButton = (name, label, offset, enabled) =>
  `<button data-action="page" data-page="${name}" data-offset="${offset}"${enabled ? '' : ' disabled'}>${label}</button>`;

function pageButtons(records, offset) {
  const prev = pageButton('prev', 'Previous', Math.max(0, offset - PAGE_SIZE), offset > 0);
  const next = pageButton('next', 'Next', offset + PAGE_SIZE, offset + PAGE_SIZE < records.total);
  return `<div class="lineup">${prev}${next}</div>`;
}

const pager = (records, offset) =>
  `<div class="pager"><span id="session-records-count">${countText({ ...records, offset })}</span>${records.total > PAGE_SIZE ? pageButtons(records, offset) : ''}</div>`;

const sessionAttrs = row => rowSession(row.record_id);
const teammateBar = roster => row => colorClass(row.teammate, roster);
const recordOptions = (query, roster) => ({ sort: query.sort, serverSorted: true, rowAttrs: sessionAttrs, barColor: teammateBar(roster) });

function recordsTable(records, query, ctx) {
  const columns = recordColumns(namesFor(ctx, records.rows), rosterOf(ctx));
  return table(RECORDS, columns, records.rows, recordOptions(query, rosterOf(ctx))).replaceAll(SORT_HOOK, SORT_ACTION);
}

const recordsPart = (data, ctx) => data.records.rows.length ? recordsTable(data.records, data.query, ctx) : '';
const recordsBody = (data, ctx) => recordsPart(data, ctx) + pager(data.records, data.query.offset);
const recordsNote = data => counted(data.records.total, 'matching session');

const HEAD = { title: 'Sessions', intro: 'Follow each pane through the day and inspect its turns.' };

function heading(data) {
  const range = `${shortDate(data.window[0])} – ${shortDate(data.window[1])} · UTC`;
  const intro = `<p>${esc(HEAD.intro)}</p>`;
  return `<div class="page-heading"><div><h1>Sessions</h1>${intro}</div><span class="meta">${esc(range)}</span></div>`;
}

function render(data, ctx) {
  const rows = liveRows(ctx, data.query.q);
  return `${heading(data)}<div class="stack">${[
    section('Session timeline', timelineBody(data, ctx), { part: 'timeline', control: dayInput(data), note: timelineNote(data) }),
    section('Session records', recordsBody(data, ctx), { part: 'records', control: searchInput(data), note: recordsNote(data) }),
    section('Live sessions', liveBody(rows, ctx), { part: 'live', note: liveNote(rows) })
  ].join('')}</div>`;
}

const setHtml = (node, html) => node ? Object.assign(node, { innerHTML: html }) : null;
const writePart = root => ([name, html]) => setHtml(root.querySelector(`[data-part="${name}"]`), html);

const liveParts = (ctx, q) => [['live', liveBody(liveRows(ctx, q), ctx)], ['live-note', esc(liveNote(liveRows(ctx, q)))]];
const PAINTS = {
  records: (data, ctx) => [['records', recordsBody(data, ctx)], ['records-note', esc(recordsNote(data))]],
  timeline: (data, ctx) => [['timeline', timelineBody(data, ctx)], ['timeline-note', esc(timelineNote(data))]],
  live: (data, ctx) => liveParts(ctx, data.query.q)
};

const paint = (data, ctx, root, names) => names.flatMap(name => PAINTS[name](data, ctx)).forEach(writePart(root));
const focusAfter = (root, selector) => selector && root.querySelector(selector)?.focus({ preventScroll: true });

function applied(store, plan, data) {
  store.pending = null;
  Object.assign(store.data, { query: plan.request.query }, data);
  paint(store.data, plan.ctx, plan.root, plan.paints);
  focusAfter(plan.root, plan.focus);
}

const failed = (plan, error) => plan.ctx.toast(`Sessions failed: ${error.message}`);
const applyOutcome = (store, plan, outcome) => outcome.error ? failed(plan, outcome.error) : applied(store, plan, outcome.data);
const show = (store, seq, plan, outcome) => seq === store.seq && applyOutcome(store, plan, outcome);
const settle = promise => promise.then(data => ({ data }), error => ({ error }));

function run(store, plan) {
  const seq = startRequest(store);
  const fetched = fetchParts(plan.ctx, plan.request, store.controller.signal, plan.fetch);
  return settle(fetched).then(show.bind(null, store, seq, plan));
}

const union = (before = [], after) => [...new Set([...before, ...after])];
const withPending = (pending, edit) => ({ fetch: union(pending?.fetch, edit.fetch), paints: union(pending?.paints, edit.paints) });

function change(store, ctx, element, edit) {
  store.query = { ...store.query, ...edit.query };
  store.pending = withPending(store.pending, edit);
  const plan = { ...edit, ...store.pending, ctx, root: element.closest('#view'), request: requestOf(ctx, store.query) };
  store.query = plan.request.query;
  return run(store, plan);
}

function search(store, element, ctx) {
  clearTimeout(store.timer);
  const edit = { query: { q: element.value.trim(), offset: 0 }, fetch: ['records', 'timeline'], paints: ['records', 'timeline', 'live'] };
  store.timer = setTimeout(change.bind(null, store, ctx, element, edit), SEARCH_DELAY_MS);
}

const nextSort = (sort, index) => ({ index, direction: sort.index === index ? -sort.direction : 1 });

function sortRecords(store, element, ctx) {
  const index = Number(element.dataset.index);
  const focus = `[data-sort="${RECORDS}"][data-index="${index}"]`;
  change(store, ctx, element, { query: { sort: nextSort(store.query.sort, index), offset: 0 }, fetch: ['records'], paints: ['records'], focus });
}

const page = (store, element, ctx) =>
  change(store, ctx, element, { query: { offset: Number(element.dataset.offset) }, fetch: ['records'], paints: ['records'], focus: `[data-page="${element.dataset.page}"]` });

const day = (store, element, ctx) =>
  isDayText(element.value) && change(store, ctx, element, { query: { day: element.value }, fetch: ['timeline'], paints: ['timeline'] });

const shownIds = box => new Set([...box.querySelectorAll('[data-live]')].map(node => node.dataset.live));
const shownOf = (box, rows) => rows.filter(row => shownIds(box).has(row.record_id));
const foldSize = (ctx, rows) => Math.min(rows.length, shownRows(ctx.state, LIVE, LIVE_LIMIT).limit ?? rows.length);
const sameNote = (root, rows) => root.querySelector('[data-part="live-note"]')?.textContent === liveNote(rows);
const sameFold = (box, rows, ctx) => shownOf(box, rows).length === foldSize(ctx, rows) && sameRows(box, shownOf(box, rows));
const keepsLive = (root, box, rows, ctx) => Boolean(box) && sameNote(root, rows) && sameFold(box, rows, ctx);

function live(store, ctx, root) {
  const rows = liveRows(ctx, store.query.q);
  const box = root.querySelector('[data-part="live"]');
  if (keepsLive(root, box, rows, ctx)) return applyPlan(box, livePlan(rows));
  liveParts(ctx, store.query.q).forEach(writePart(root));
}

const bindEntry = store => ([name, handle]) => [name, handle.bind(null, store)];
const bindAll = (actions, store) => Object.fromEntries(Object.entries(actions).map(bindEntry(store)));

export function createSessionsView() {
  const store = { query: freshQuery(), data: null, seq: 0, timer: null, controller: null, pending: null };
  const actions = { search, sortRecords, page, day };
  return { ...HEAD, load: load.bind(null, store), render, live: live.bind(null, store), actions: bindAll(actions, store) };
}

export default createSessionsView();
