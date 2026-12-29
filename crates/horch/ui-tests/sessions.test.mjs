import assert from 'node:assert/strict';
import { test } from 'node:test';
import sessions, { createSessionsView } from '../ui/views/sessions.js';
import session from '../ui/drawers/session.js';

const HOSTILE = '<img src=x>';
const FROM = Date.parse('2026-11-25T00:00:00Z');
const TO = Date.parse('2026-12-01T18:00:00Z');
const TOKENS = { input: 100, cache_write_5m: 0, cache_write_1h: 50, cache_read: 9000, output: 400, reasoning: 80 };
const SIGNAL = new AbortController().signal;
const PROJECT = '/Users/x/multi-herdr';

const sessionRow = (id, extra = {}) => ({
  record_id: id, session_id: `s-${id}`, role: `${id}-role`, teammate: 'sonnet', via: null, substitution_reason: null,
  kind: 'worker', agent: 'claude', model: 'claude-sonnet-5', effort: 'medium', phase: 'implementation',
  plan: 'golden-prompts', run: 'telemetry-ui', task_id: 'T-4', task_head: 'Run horch ledger claim.', project: PROJECT,
  pool: 'claude', pool_state: 'tight', status: 'working', live: true, idle: false, done: false,
  started_at: '2026-12-01T10:00:00Z', updated_at: '2026-12-01T10:40:00Z', finished_at: null, minutes: 40,
  tokens: TOKENS, fresh: 150, cost_usd: 1.42, unpriced_events: 0, rate_tokens_per_min: 2300, rate_usd_per_hour: 1.85,
  last_event_at: '2026-12-01T10:40:00Z', invocation_id: 'inv-1', ...extra
});

const page = (rows, total = rows.length, offset = 0) => ({
  from: '2026-11-25T00:00:00Z', to: '2026-12-01T18:00:00Z', total, live_count: 1, limit: 200, offset, rows
});

const pageRows = (count, start) => Array.from({ length: count }, (_, i) => sessionRow(`r${start + i}`));

const liveRow = (id, extra = {}) => ({
  project: PROJECT, record_id: id, role: `${id}-role`, teammate: 'sonnet', via: null, kind: 'worker', agent: 'claude',
  model: 'claude-sonnet-5', effort: null, phase: 'implementation', plan: null, status: 'working', task_head: '',
  tokens: TOKENS, cost_usd: 1, unpriced_events: 0, rate_tokens_per_min: 10, rate_usd_per_hour: 1, last_event_at: null,
  idle: false, pool: 'claude', pool_state: 'ok', run: 'telemetry-ui', ...extra
});

const SNAPSHOT = {
  snapshot: { live: [liveRow('live-a'), liveRow('live-b', { teammate: 'opus', model: 'claude-opus-5' })] },
  filter_options: { projects: [PROJECT], teammates: ['opus', 'sonnet'] }
};

function sessionsRoute(calls, answer, params, signal) {
  const pending = Promise.withResolvers();
  calls.push({ params, signal, resolve: pending.resolve });
  return answer ? Promise.resolve(answer(params)) : pending.promise;
}

const sessionRoute = (id, signal) => Promise.resolve({ id, signal });
const fakeApi = (calls, answer) => ({ sessions: sessionsRoute.bind(null, calls, answer), session: sessionRoute });

function fakeContext({ filters = [], answer = null, snapshot = SNAPSHOT } = {}) {
  const calls = [];
  const toasts = [];
  const state = { view: 'sessions', range: '7d', custom: [FROM, TO], filters, sorts: {} };
  return { calls, toasts, api: fakeApi(calls, answer), snapshot, state, toast: message => toasts.push(message) };
}

const noNodes = () => [];

function fakeNode(selector) {
  return { selector, innerHTML: '', focused: false, focus() { this.focused = true; }, querySelectorAll: noNodes };
}

const nodeIn = (nodes, selector) => nodes.get(selector) ?? nodes.set(selector, fakeNode(selector)).get(selector);

function fakeRoot() {
  const nodes = new Map();
  return { nodes, querySelector: nodeIn.bind(null, nodes), querySelectorAll: noNodes };
}

function timersOf(t) {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  return t.mock.timers;
}

function searchFor(page, value) {
  page.view.actions.search(fakeElement(page.root, value), page.ctx);
  page.timers.tick(300);
}

async function searchPage(t, options) {
  const timers = timersOf(t);
  const { view, ctx } = await loaded(options);
  return { view, ctx, timers, root: fakeRoot() };
}

const fakeElement = (root, value = '', dataset = {}) => ({ value, dataset, closest: () => root });
const part = (root, name) => root.nodes.get(`[data-part="${name}"]`)?.innerHTML ?? '';
const flush = () => new Promise(resolve => setImmediate(resolve));
const isTimeline = call => call.params.limit === 1000;
const recordCalls = calls => calls.filter(call => !isTimeline(call));
const timelineCalls = calls => calls.filter(isTimeline);

function assertClean(markup) {
  assert.equal(typeof markup, 'string');
  assert.doesNotMatch(markup, /NaN|Infinity|undefined|\[object/);
  assert.doesNotMatch(markup, /<img|<script|\sstyle=|\son[a-z]+=|<!--/i);
}

const answerWith = (records, lanes = page([])) => params => isTimeline({ params }) ? lanes : records;

async function loaded(options = {}) {
  const view = createSessionsView();
  const ctx = fakeContext({ answer: answerWith(options.records ?? page([]), options.lanes), ...options });
  const data = await view.load(ctx, SIGNAL);
  return { view, ctx, data };
}

test('the default export is a Sessions view with load, render, live and actions', () => {
  assert.equal(typeof sessions.load, 'function');
  assert.equal(typeof sessions.render, 'function');
  assert.equal(typeof sessions.live, 'function');
  assert.deepEqual(Object.keys(sessions.actions).sort(), ['day', 'page', 'search', 'sortRecords']);
});

test('the view loads 1 record page and 1 timeline day with the event filters and the signal', async () => {
  const { ctx, data } = await loaded({ filters: [['teammate', 'sonnet'], ['outcome', 'refused']] });
  const [records] = recordCalls(ctx.calls);
  const [lanes] = timelineCalls(ctx.calls);
  assert.deepEqual([records.params.sort, records.params.dir, records.params.limit, records.params.offset], ['started_at', 'desc', 200, 0]);
  assert.deepEqual(records.params.filter, ['teammate:sonnet']);
  assert.deepEqual([lanes.params.from, lanes.params.to], ['2026-12-01T00:00:00.000Z', '2026-12-01T18:00:00.000Z']);
  assert.deepEqual([records.signal, lanes.signal], [SIGNAL, SIGNAL]);
  assert.equal(data.query.day, '2026-12-01');
});

test('0 rows render empty states, a 0 counter and clean markup', async () => {
  const { view, ctx, data } = await loaded({ snapshot: { snapshot: { live: [] }, filter_options: {} } });
  const markup = view.render(data, ctx);
  assertClean(markup);
  for (const name of ['Session timeline', 'Live sessions', 'Session records', 'Search sessions', 'Day (UTC)']) assert.ok(markup.includes(name), name);
  assert.match(markup, /No sessions match this selection/);
  assert.match(markup, /No live panes in this selection/);
  assert.match(markup, /0 sessions · bubble size represents spend/);
  assert.doesNotMatch(markup, /data-action="page"/);
});

test('a count of 1 takes a singular noun in each section note', async () => {
  const snapshot = { ...SNAPSHOT, snapshot: { live: [liveRow('live-a')] } };
  const { view, ctx, data } = await loaded({ records: page([sessionRow('r1')]), lanes: page([sessionRow('r1')]), snapshot });
  const markup = view.render(data, ctx);
  for (const note of ['>1 session · bubble', '>1 matching session<', '>1 live pane<']) assert.ok(markup.includes(note), note);
});

test('the day input is bounded to the window', async () => {
  const { view, ctx, data } = await loaded();
  assert.match(view.render(data, ctx), /type="date" data-action="day" min="2026-11-25" max="2026-12-01" value="2026-12-01"/);
});

async function firstPageMarkup() {
  const { view, ctx, data } = await loaded({ records: page(pageRows(200, 0), 412) });
  return view.render(data, ctx);
}

test('412 rows show a counter and 200 session rows', async () => {
  const markup = await firstPageMarkup();
  assertClean(markup);
  assert.match(markup, /Rows 1–200 of 412/);
  assert.equal((markup.match(/data-row="session" data-session="r\d+"/g) ?? []).length, 200);
});

test('the first of 412 rows has page controls with Previous disabled', async () => {
  const markup = await firstPageMarkup();
  assert.match(markup, /data-action="page" data-page="prev" data-offset="0" disabled/);
  assert.match(markup, /data-action="page" data-page="next" data-offset="200">/);
});

test('the record headers sort on the server and show the start arrow', async () => {
  assert.match(await firstPageMarkup(), /data-action="sortRecords" data-sort="session records" data-index="1">Start \(UTC\) ↓/);
});

test('the last page disables Next and counts to the total', async () => {
  const { view, ctx, data } = await loaded({ records: page(pageRows(12, 400), 412, 400) });
  data.query.offset = 400;
  const markup = view.render(data, ctx);
  assert.match(markup, /Rows 401–412 of 412/);
  assert.match(markup, /data-page="next" data-offset="600" disabled/);
});

async function nextPage() {
  const { view, ctx } = await loaded({ records: page(pageRows(200, 0), 412) });
  const root = fakeRoot();
  ctx.api = fakeApi(ctx.calls, answerWith(page(pageRows(200, 200), 412, 200)));
  view.actions.page(fakeElement(root, '', { offset: '200', page: 'next' }), ctx);
  await flush();
  return { ctx, root };
}

test('the page action fetches the next offset', async () => {
  const { ctx } = await nextPage();
  assert.equal(recordCalls(ctx.calls).at(-1).params.offset, 200);
});

test('the page action patches only the records part and keeps the focus on its button', async () => {
  const { root } = await nextPage();
  assert.match(part(root, 'records'), /Rows 201–400 of 412/);
  assert.equal(part(root, 'timeline'), '');
  assert.ok(root.nodes.get('[data-page="next"]').focused);
});

const laneRows = count => page(pageRows(count, 0));
const answerAll = calls => calls.forEach(call => call.resolve(isTimeline(call) ? laneRows(3) : page(pageRows(2, 0))));
const sortByCost = searching => searching.view.actions.sortRecords(fakeElement(searching.root, '', { index: '9' }), searching.ctx);
const changeDay = searching => searching.view.actions.day(fakeElement(searching.root, '2026-11-28'), searching.ctx);

async function held(t) {
  const searching = await searchPage(t);
  searching.ctx.api = fakeApi(searching.ctx.calls, null);
  searching.ctx.calls.length = 0;
  return searching;
}

async function settleAll(searching) {
  answerAll(searching.ctx.calls);
  await flush();
}

test('a sort during a search still shows the searched sessions on the timeline', async t => {
  const searching = await held(t);
  searchFor(searching, 'opus');
  sortByCost(searching);
  await settleAll(searching);
  assert.equal(timelineCalls(searching.ctx.calls).at(-1).params.q, 'opus');
  assert.match(part(searching.root, 'timeline-note'), /^3 sessions/);
});

test('a sort during a day change still loads the new day', async t => {
  const searching = await held(t);
  changeDay(searching);
  sortByCost(searching);
  await settleAll(searching);
  assert.equal(timelineCalls(searching.ctx.calls).at(-1).signal.aborted, false);
  assert.match(part(searching.root, 'timeline-note'), /^3 sessions/);
});

test('a sort after the search arrived fetches only the records', async t => {
  const searching = await held(t);
  searchFor(searching, 'opus');
  await settleAll(searching);
  searching.ctx.calls.length = 0;
  sortByCost(searching);
  assert.deepEqual(searching.ctx.calls.map(isTimeline), [false]);
});

test('a sort after a reload fetches only the records', async t => {
  const searching = await held(t);
  searchFor(searching, 'opus');
  const reloading = searching.view.load(searching.ctx, SIGNAL);
  await settleAll(searching);
  await reloading;
  searching.ctx.calls.length = 0;
  sortByCost(searching);
  assert.deepEqual(searching.ctx.calls.map(isTimeline), [false]);
});

test('a header click sorts on the server and restarts at offset 0', async () => {
  const { view, ctx } = await loaded({ records: page(pageRows(200, 0), 412) });
  const root = fakeRoot();
  view.actions.sortRecords(fakeElement(root, '', { index: '9' }), ctx);
  view.actions.sortRecords(fakeElement(root, '', { index: '9' }), ctx);
  const [first, second] = recordCalls(ctx.calls).slice(-2);
  assert.deepEqual([first.params.sort, first.params.dir, first.params.offset], ['cost', 'asc', 0]);
  assert.deepEqual([second.params.sort, second.params.dir], ['cost', 'desc']);
});

async function typeTwice(t) {
  const searching = await searchPage(t);
  const before = searching.ctx.calls.length;
  searching.view.actions.search(fakeElement(searching.root, 'son'), searching.ctx);
  const waiting = searching.ctx.calls.length - before;
  searchFor(searching, 'sonnet ');
  return { waiting, fresh: searching.ctx.calls.slice(before) };
}

const queryOf = call => call.params.q;

test('the search sends nothing before a pause', async t => {
  assert.equal((await typeTwice(t)).waiting, 0);
});

test('the search fetches records and timeline 1 time with the trimmed q', async t => {
  const { fresh } = await typeTwice(t);
  assert.deepEqual(fresh.map(queryOf), ['sonnet', 'sonnet']);
});

const answerFor = records => call => call.resolve(isTimeline(call) ? page([]) : records);
const resolveAll = (calls, records) => calls.forEach(answerFor(records));

async function startRace(t) {
  const racing = await searchPage(t);
  racing.ctx.api = fakeApi(racing.ctx.calls, null);
  searchFor(racing, 'old');
  searchFor(racing, 'new');
  return { root: racing.root, calls: racing.ctx.calls.slice(-4) };
}

async function raceSearches(t) {
  const { root, calls } = await startRace(t);
  resolveAll(calls.slice(2), page([sessionRow('fresh-hit')], 1));
  await flush();
  resolveAll(calls.slice(0, 2), page([sessionRow('stale-hit')], 1));
  await flush();
  return { root, oldSignal: calls[0].signal };
}

test('a stale search response is dropped and its request is aborted', async t => {
  const { root, oldSignal } = await raceSearches(t);
  assert.match(part(root, 'records'), /fresh-hit/);
  assert.doesNotMatch(part(root, 'records'), /stale-hit/);
  assert.ok(oldSignal.aborted);
});

const isSearchNode = key => key.includes('search');

test('a search result never replaces the search box', async t => {
  const { root } = await raceSearches(t);
  assert.deepEqual([...root.nodes.keys()].filter(isSearchNode), []);
});

test('the search also filters the live sessions', async t => {
  const searching = await searchPage(t);
  searchFor(searching, 'OPUS');
  await flush();
  assert.match(part(searching.root, 'live'), /live-b/);
  assert.doesNotMatch(part(searching.root, 'live'), /live-a/);
});

test('a failed fetch shows a toast and keeps the shown rows', async () => {
  const { view, ctx } = await loaded({ records: page([sessionRow('kept')], 1) });
  const root = fakeRoot();
  ctx.api = { sessions: () => Promise.reject(new Error('HTTP 500')) };
  view.actions.page(fakeElement(root, '', { offset: '200', page: 'next' }), ctx);
  await flush();
  assert.deepEqual(ctx.toasts, ['Sessions failed: HTTP 500']);
  assert.equal(part(root, 'records'), '');
});

async function pickDay() {
  const lanes = page([sessionRow('late', { started_at: '2026-11-29T23:00:00Z', minutes: 120 })]);
  const { view, ctx } = await loaded({ lanes });
  const root = fakeRoot();
  view.actions.day(fakeElement(root, '2026-11-30'), ctx);
  await flush();
  return { root, call: timelineCalls(ctx.calls).at(-1) };
}

test('the day action asks for that UTC day', async () => {
  const { call } = await pickDay();
  assert.deepEqual([call.params.from, call.params.to], ['2026-11-30T00:00:00.000Z', '2026-12-01T00:00:00.000Z']);
});

test('the day action patches the timeline and its note', async () => {
  const { root } = await pickDay();
  assert.match(part(root, 'timeline'), /data-session="late"/);
  assert.match(part(root, 'timeline-note'), /^1 session ·/);
});

test('a session that crosses midnight has a lane on the next day', async () => {
  const lanes = page([sessionRow('night', { started_at: '2026-11-30T23:00:00Z', minutes: 120 })]);
  const { view, ctx, data } = await loaded({ lanes });
  assert.match(view.render(data, ctx), /role="button" data-session="night"/);
});

const MIXED_ROWS = [
  sessionRow('a', { via: 'codex-sol', unpriced_events: 2, minutes: null, role: HOSTILE }),
  sessionRow('b', { live: true, idle: true }),
  sessionRow('c', { live: false, status: 'done', done: true }),
  sessionRow('d', { live: false, status: 'failed' }),
  sessionRow('e', { live: false, status: 'working' })
];

async function mixedMarkup() {
  const { view, ctx, data } = await loaded({ records: page(MIXED_ROWS) });
  return view.render(data, ctx);
}

test('records show the via badge and the unpriced mark with clean markup', async () => {
  const markup = await mixedMarkup();
  assertClean(markup);
  assert.match(markup, /&gt;codex-sol/);
  assert.match(markup, /\$1\.42\*/);
});

const STATE_WORDS = ['Live', 'Idle', 'DONE', 'Failed', 'Closed'];
const lacksCell = markup => word => !markup.includes(`<td>${word}</td>`);

test('records show every state word', async () => {
  assert.deepEqual(STATE_WORDS.filter(lacksCell(await mixedMarkup())), []);
});

test('the live table follows the global filters and updates in place', async () => {
  const { view, ctx, data } = await loaded({ filters: [['teammate', 'opus']] });
  const markup = view.render(data, ctx);
  assert.match(markup, /data-session="live-b"/);
  assert.doesNotMatch(markup, /data-session="live-a"/);
  const root = fakeRoot();
  view.live(ctx, root);
  assert.match(part(root, 'live'), /live-b/);
});

const byValue = (a, b) => a - b;
const ascending = list => list.toSorted(byValue);
const manyLive = count => ({ ...SNAPSHOT, snapshot: { live: Array.from({ length: count }, (_, i) => liveRow(`live-${i}`)) } });
const liveCount = markup => new Set([...markup.matchAll(/data-session="(live-\d+)"/g)].map(match => match[1])).size;
const cardOrder = markup => ['Session timeline', 'Session records', 'Live sessions'].map(name => markup.indexOf(`<h2>${name}</h2>`));

test('the cards run timeline, records, then live sessions', async () => {
  const order = cardOrder(await mixedMarkup());
  assert.deepEqual(order, ascending(order));
  assert.ok(order[0] >= 0);
});

test('the live table shows 10 of 14 rows until Show all is pressed', async () => {
  const { view, ctx, data } = await loaded({ snapshot: manyLive(14) });
  const folded = view.render(data, ctx);
  assert.equal(liveCount(folded), 10);
  assert.match(folded, /data-expand="live sessions">Show all 14/);
  ctx.state.expanded = ['live sessions'];
  assert.equal(liveCount(view.render(data, ctx)), 14);
});

test('the records note has no text about the server and the table has no Teammate column', async () => {
  const markup = await mixedMarkup();
  assert.match(markup, /5 matching sessions</);
  assert.doesNotMatch(markup, /paged on the server/);
  assert.doesNotMatch(markup, /data-sort="session records"[^>]*>Teammate/);
});

test('a record row draws 1 in-cell bar, on Cost, and clips Run / Plan wide', async () => {
  const markup = await mixedMarkup();
  const row = markup.slice(markup.indexOf('data-session="c"'), markup.indexOf('</tr>', markup.indexOf('data-session="c"')));
  assert.equal((row.match(/class="cell-track"/g) ?? []).length, 1);
  assert.match(row, /class="clip clip-wide" data-tip="Run telemetry-ui · plan golden-prompts"/);
});

test('the drawer loads its record through the session route', async () => {
  const ctx = fakeContext();
  assert.deepEqual(await session.load('rec-1', ctx, SIGNAL), { id: 'rec-1', signal: SIGNAL });
});

const INVOCATION = {
  ts: '2026-12-01T10:00:00Z', invocation_id: 'inv-1', project: PROJECT, requested: 'opus', ran_as: 'sonnet',
  outcome: 'substituted', reason: 'claude 7d 79%', pool: 'claude', pool_state: 'tight', mode: 'fresh', run: 'telemetry-ui',
  task: 'T-4', record_id: 'rec-1', by: 'orchestrator', launch_ms: 8400
};

const turn = (index, extra = {}) => ({
  index, ts: `2026-12-01T10:0${index}:00Z`, event_id: `msg_${index}`, model: 'claude-sonnet-5', subagent: false, delta: false,
  tokens: { input: 60, cache_write_5m: 0, cache_write_1h: 2502, cache_read: 91363, output: 1210, reasoning: 300 },
  cost_usd: 0.04, cumulative_cost_usd: 0.04 * index, context_tokens: 90000 + index * 1000, ...extra
});

const DETAIL = {
  session: sessionRow('rec-1', { via: 'sonnet', substitution_reason: 'claude 7d 79%', unpriced_events: 1, role: 'sonnet-3' }),
  invocation: INVOCATION,
  task: { run: 'telemetry-ui', task_id: 'T-4', title: 'Build the read API', status: 'working' },
  turns: [turn(1), turn(2, { subagent: true, context_tokens: 5000 }), turn(3, { cost_usd: null })],
  context: { current_tokens: 93000, threshold: 300000, window: 1000000, provisional: false, pending: false, compactions: [] }
};

const FACT_NAMES = ['Teammate', 'Via', 'Agent', 'Model', 'Effort', 'Phase', 'Project', 'Run', 'Plan', 'Task', 'Pool', 'Pool state at spawn'];
const TILE_NAMES = ['Status', 'Total cost', 'Duration', 'Started UTC'];
const RECORD_NAMES = ['Time (UTC)', 'Requested', 'Outcome', 'Reason', 'Pool', 'Pool state', 'Mode', 'Invoked by', 'Project', 'Run', 'Task', 'Launch ms'];
const DRAWER_SECTIONS = ['Tokens per turn', 'Cumulative cost', 'Context size', 'Invocation record'];

const drawerMarkup = () => session.render(DETAIL, fakeContext());
const factNames = markup => [...markup.matchAll(/<dt>([^<]*)<\/dt>/g)].map(match => match[1]);
const between = (markup, start, end) => markup.slice(markup.indexOf(start), markup.indexOf(end, markup.indexOf(start)));
const tileNames = markup => [...between(markup, 'session-stats', '<dl').matchAll(/<small>([^<]*)<\/small>/g)].map(match => match[1]);
const headingOrder = markup => DRAWER_SECTIONS.map(name => markup.indexOf(`<h2>${name}</h2>`));
const lacksHeading = markup => name => !markup.includes(`<h2>${name}</h2>`);
const missingSections = markup => DRAWER_SECTIONS.filter(lacksHeading(markup));

test('the drawer shows every identity fact in order', () => {
  const markup = drawerMarkup();
  assertClean(markup);
  assert.deepEqual(factNames(between(markup, 'drawer-facts', '</dl>')), FACT_NAMES);
});

test('the drawer links the run and the task of the session', () => {
  const facts = between(drawerMarkup(), 'drawer-facts', '</dl>');
  assert.match(facts, /<button[^>]* data-action="open-run" data-run="telemetry-ui"[^>]*>telemetry-ui<\/button>/);
  assert.match(facts, /<button[^>]* data-action="open-run" data-run="telemetry-ui" data-task="T-4"[^>]*>T-4 · Build the read API<\/button>/);
});

const withoutRun = () => ({ ...DETAIL, session: { ...DETAIL.session, run: null }, task: null });

test('the drawer has no link for a session without a run', () => {
  assert.doesNotMatch(session.render(withoutRun(), fakeContext()), /data-action="open-run"/);
});

test('the run link opens the run and the task link opens its deep dive', () => {
  const opened = [];
  const ctx = { navigateToRun: params => opened.push(params) };
  session.actions['open-run']({ dataset: { run: 'telemetry-ui' } }, ctx);
  session.actions['open-run']({ dataset: { run: 'telemetry-ui', task: 'T-4' } }, ctx);
  assert.deepEqual(opened, [{ run: 'telemetry-ui', dive: [] }, { run: 'telemetry-ui', dive: ['task:T-4'] }]);
});

test('the drawer leads with the status, cost, duration and start tiles', () => {
  const markup = drawerMarkup();
  assert.deepEqual(tileNames(markup), TILE_NAMES);
  assert.ok(markup.indexOf('session-stats') < markup.indexOf('drawer-facts'));
});

test('the drawer puts the charts before the invocation record', () => {
  const order = headingOrder(drawerMarkup());
  assert.deepEqual(order, ascending(order));
});

test('the drawer shows the invocation record as a key-value list', () => {
  const markup = drawerMarkup();
  assert.deepEqual(factNames(between(markup, 'invocation-record', '</dl>')), RECORD_NAMES);
  assert.doesNotMatch(markup, /invocation record table/);
});

test('the drawer shows the invocation, the 3 charts and the context note', () => {
  const markup = drawerMarkup();
  assert.deepEqual(missingSections(markup), []);
  assert.match(markup, /93,000 \/ 300,000 tokens/);
});

test('the drawer names the task, the substitution and the teammate, and has no own Back button', () => {
  const markup = session.render(DETAIL, fakeContext());
  assert.match(markup, /T-4 · Build the read API/);
  assert.match(markup, /sonnet · claude 7d 79%/);
  assert.match(markup, /data-teammate-drawer="sonnet"/);
  assert.match(markup, /data-close="drawer"/);
  assert.doesNotMatch(markup, /Back to/);
});

test('reasoning shows in the output tooltip and is not a bar of its own', () => {
  const markup = session.render(DETAIL, fakeContext());
  assert.match(markup, /Turn 1 · Output · 1,210 · reasoning 300/);
  assert.doesNotMatch(markup, /· Reasoning ·/);
});

test('a subagent turn has no point on the context curve and is tagged in the tooltip', () => {
  const markup = session.render(DETAIL, fakeContext());
  const context = markup.split('<h2>Context size</h2>')[1];
  assert.doesNotMatch(context, /Turn 2 · Context/);
  assert.match(context, /Turn 3 · Context/);
  assert.match(markup, /Turn 2 \(subagent\)/);
});

test('an unpriced turn and session carry the mark', () => {
  const markup = session.render(DETAIL, fakeContext());
  assert.match(markup, /Turn 3 · Total USD · \$0\.12\*/);
  assert.match(markup, /\$1\.42\*/);
  assert.match(markup, /1 unpriced events are not in this cost/);
});

test('a null invocation shows its note and a dash for the spawn pool state', () => {
  const markup = session.render({ ...DETAIL, invocation: null, task: null }, fakeContext());
  assertClean(markup);
  assert.match(markup, /No invocation row recorded \(predates invocation logging\)/);
  assert.match(markup, /<dt>Pool state at spawn<\/dt><dd>—<\/dd>/);
  assert.match(markup, /<dt>Task<\/dt><dd><button[^>]*>T-4<\/button><\/dd>/);
});

const NO_POINTS = [turn(1, { context_tokens: null }), turn(2, { subagent: true })];

test('a null context with no context points says the context is unreadable', () => {
  const markup = session.render({ ...DETAIL, turns: NO_POINTS, context: null }, fakeContext());
  assertClean(markup);
  assert.match(markup, /Context unreadable/);
});

test('an unread current context with plotted points shows the last point and the threshold', () => {
  const markup = session.render({ ...DETAIL, context: { ...DETAIL.context, current_tokens: null } }, fakeContext());
  assert.match(markup, /93,000 \/ 300,000 tokens/);
  assert.doesNotMatch(markup, /Context unreadable/);
});

test('a null context with plotted points shows the last point', () => {
  const markup = session.render({ ...DETAIL, context: null }, fakeContext());
  assert.match(markup, /93,000 tokens/);
  assert.doesNotMatch(markup, /Context unreadable/);
});

test('a session with no turns and no via renders empty charts', () => {
  const markup = session.render({ ...DETAIL, session: sessionRow('rec-2'), turns: [], context: null }, fakeContext());
  assertClean(markup);
  assert.doesNotMatch(markup, /<dt>Via<\/dt>/);
  assert.ok((markup.match(/No records in this selection/g) ?? []).length >= 3);
});

test('an empty selection shows 1 empty message in the session records card', async () => {
  const { view, ctx, data } = await loaded({ snapshot: { snapshot: { live: [] }, filter_options: {} } });
  const card = view.render(data, ctx).split('Session records')[1] ?? '';
  assert.equal((card.match(/No matching sessions|No sessions match this selection/g) ?? []).length, 1);
});
