import assert from 'node:assert/strict';
import { mock, test } from 'node:test';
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

function deferred() {
  const parts = {};
  parts.promise = new Promise(resolve => { parts.resolve = resolve; });
  return parts;
}

function fakeApi(calls, answer) {
  const sessionsRoute = (params, signal) => {
    const pending = deferred();
    calls.push({ params, signal, resolve: pending.resolve });
    return answer ? Promise.resolve(answer(params)) : pending.promise;
  };
  return { sessions: sessionsRoute, session: (id, signal) => Promise.resolve({ id, signal }) };
}

function fakeContext({ filters = [], answer = null, snapshot = SNAPSHOT } = {}) {
  const calls = [];
  const toasts = [];
  const state = { view: 'sessions', range: '7d', custom: [FROM, TO], filters, sorts: {} };
  return { calls, toasts, api: fakeApi(calls, answer), snapshot, state, toast: message => toasts.push(message) };
}

function fakeNode(selector) {
  return { selector, innerHTML: '', focused: false, focus() { this.focused = true; }, querySelectorAll: () => [] };
}

function fakeRoot() {
  const nodes = new Map();
  const nodeFor = selector => nodes.get(selector) ?? nodes.set(selector, fakeNode(selector)).get(selector);
  return { nodes, querySelector: nodeFor, querySelectorAll: () => [] };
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

test('the day input is bounded to the window', async () => {
  const { view, ctx, data } = await loaded();
  assert.match(view.render(data, ctx), /type="date" data-action="day" min="2026-11-25" max="2026-12-01" value="2026-12-01"/);
});

test('412 rows show a counter, server sort arrows and page controls', async () => {
  const { view, ctx, data } = await loaded({ records: page(pageRows(200, 0), 412) });
  const markup = view.render(data, ctx);
  assertClean(markup);
  assert.match(markup, /Rows 1–200 of 412/);
  assert.match(markup, /data-action="page" data-page="prev" data-offset="0" disabled/);
  assert.match(markup, /data-action="page" data-page="next" data-offset="200">/);
  assert.match(markup, /data-action="sortRecords" data-sort="session records" data-index="2">Start \(UTC\) ↓/);
  assert.equal((markup.match(/data-row="session" data-session="r\d+"/g) ?? []).length, 200);
});

test('the last page disables Next and counts to the total', async () => {
  const { view, ctx, data } = await loaded({ records: page(pageRows(12, 400), 412, 400) });
  data.query.offset = 400;
  const markup = view.render(data, ctx);
  assert.match(markup, /Rows 401–412 of 412/);
  assert.match(markup, /data-page="next" data-offset="600" disabled/);
});

test('the page action fetches the next offset and patches only the records part', async () => {
  const { view, ctx } = await loaded({ records: page(pageRows(200, 0), 412) });
  const root = fakeRoot();
  ctx.api = fakeApi(ctx.calls, answerWith(page(pageRows(200, 200), 412, 200)));
  view.actions.page(fakeElement(root, '', { offset: '200', page: 'next' }), ctx);
  await flush();
  assert.equal(recordCalls(ctx.calls).at(-1).params.offset, 200);
  assert.match(part(root, 'records'), /Rows 201–400 of 412/);
  assert.equal(part(root, 'timeline'), '');
  assert.ok(root.nodes.get('[data-page="next"]').focused);
});

test('a header click sorts on the server and restarts at offset 0', async () => {
  const { view, ctx } = await loaded({ records: page(pageRows(200, 0), 412) });
  const root = fakeRoot();
  view.actions.sortRecords(fakeElement(root, '', { index: '10' }), ctx);
  view.actions.sortRecords(fakeElement(root, '', { index: '10' }), ctx);
  const [first, second] = recordCalls(ctx.calls).slice(-2);
  assert.deepEqual([first.params.sort, first.params.dir, first.params.offset], ['cost', 'asc', 0]);
  assert.deepEqual([second.params.sort, second.params.dir], ['cost', 'desc']);
});

test('the search waits for a pause, then fetches records and timeline with q', async () => {
  mock.timers.enable({ apis: ['setTimeout'] });
  try {
    const { view, ctx } = await loaded();
    const before = ctx.calls.length;
    const root = fakeRoot();
    view.actions.search(fakeElement(root, 'son'), ctx);
    view.actions.search(fakeElement(root, 'sonnet '), ctx);
    assert.equal(ctx.calls.length, before);
    mock.timers.tick(300);
    const fresh = ctx.calls.slice(before);
    assert.equal(fresh.length, 2);
    assert.deepEqual(fresh.map(call => call.params.q), ['sonnet', 'sonnet']);
  } finally {
    mock.timers.reset();
  }
});

test('a stale search response is dropped and the search box is never replaced', async () => {
  mock.timers.enable({ apis: ['setTimeout'] });
  try {
    const view = createSessionsView();
    const ctx = fakeContext({ answer: answerWith(page([])) });
    await view.load(ctx, SIGNAL);
    ctx.api = fakeApi(ctx.calls, null);
    const root = fakeRoot();
    view.actions.search(fakeElement(root, 'old'), ctx);
    mock.timers.tick(300);
    view.actions.search(fakeElement(root, 'new'), ctx);
    mock.timers.tick(300);
    const [oldRecords, oldLanes, newRecords, newLanes] = ctx.calls.slice(-4);
    newRecords.resolve(page([sessionRow('fresh-hit')], 1));
    newLanes.resolve(page([]));
    await flush();
    oldRecords.resolve(page([sessionRow('stale-hit')], 1));
    oldLanes.resolve(page([]));
    await flush();
    assert.match(part(root, 'records'), /fresh-hit/);
    assert.doesNotMatch(part(root, 'records'), /stale-hit/);
    assert.ok(oldRecords.signal.aborted);
    assert.ok(![...root.nodes.keys()].some(key => key.includes('search')));
  } finally {
    mock.timers.reset();
  }
});

test('the search also filters the live sessions', async () => {
  mock.timers.enable({ apis: ['setTimeout'] });
  try {
    const { view, ctx } = await loaded();
    const root = fakeRoot();
    view.actions.search(fakeElement(root, 'OPUS'), ctx);
    mock.timers.tick(300);
    await flush();
    assert.match(part(root, 'live'), /live-b/);
    assert.doesNotMatch(part(root, 'live'), /live-a/);
  } finally {
    mock.timers.reset();
  }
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

test('the day action loads that day and patches the timeline', async () => {
  const lanes = page([sessionRow('late', { started_at: '2026-11-29T23:00:00Z', minutes: 120 })]);
  const { view, ctx } = await loaded({ lanes });
  const root = fakeRoot();
  view.actions.day(fakeElement(root, '2026-11-30'), ctx);
  await flush();
  const call = timelineCalls(ctx.calls).at(-1);
  assert.deepEqual([call.params.from, call.params.to], ['2026-11-30T00:00:00.000Z', '2026-12-01T00:00:00.000Z']);
  assert.match(part(root, 'timeline'), /data-session="late"/);
  assert.match(part(root, 'timeline-note'), /1 sessions/);
});

test('a session that crosses midnight has a lane on the next day', async () => {
  const lanes = page([sessionRow('night', { started_at: '2026-11-30T23:00:00Z', minutes: 120 })]);
  const { view, ctx, data } = await loaded({ lanes });
  assert.match(view.render(data, ctx), /role="button" data-session="night"/);
});

test('records show the via badge, the unpriced mark, a dash for null minutes and every state word', async () => {
  const rows = [
    sessionRow('a', { via: 'codex-sol', unpriced_events: 2, minutes: null, role: HOSTILE }),
    sessionRow('b', { live: true, idle: true }),
    sessionRow('c', { live: false, status: 'done', done: true }),
    sessionRow('d', { live: false, status: 'failed' }),
    sessionRow('e', { live: false, status: 'working' })
  ];
  const { view, ctx, data } = await loaded({ records: page(rows) });
  const markup = view.render(data, ctx);
  assertClean(markup);
  assert.match(markup, /&gt;codex-sol/);
  assert.match(markup, /\$1\.42\*/);
  for (const word of ['Live', 'Idle', 'DONE', 'Failed', 'Closed']) assert.match(markup, new RegExp(`<td>${word}</td>`));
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

test('the drawer shows the identity grid, the invocation and the 3 charts', () => {
  const markup = session.render(DETAIL, fakeContext());
  assertClean(markup);
  const facts = ['Teammate', 'Via', 'Agent', 'Model', 'Effort', 'Phase', 'Project', 'Run', 'Plan', 'Task', 'Pool', 'Pool state at spawn', 'Status', 'Total cost', 'Started UTC', 'Duration'];
  assert.deepEqual([...markup.matchAll(/<dt>([^<]*)<\/dt>/g)].map(match => match[1]), facts);
  assert.match(markup, /T-4 · Build the read API/);
  assert.match(markup, /sonnet · claude 7d 79%/);
  assert.match(markup, /data-teammate-drawer="sonnet"/);
  assert.match(markup, /Close/);
  assert.doesNotMatch(markup, /Back to/);
  for (const name of ['Invocation record', 'Tokens per turn', 'Cumulative cost', 'Context size']) assert.ok(markup.includes(name), name);
  assert.match(markup, /93,000 \/ 300,000 tokens/);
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
  assert.match(markup, /<dt>Task<\/dt><dd>T-4<\/dd>/);
});

test('a null context says the context is unreadable', () => {
  const markup = session.render({ ...DETAIL, context: null }, fakeContext());
  assertClean(markup);
  assert.match(markup, /Context unreadable/);
});

test('a session with no turns and no via renders empty charts', () => {
  const markup = session.render({ ...DETAIL, session: sessionRow('rec-2'), turns: [], context: null }, fakeContext());
  assertClean(markup);
  assert.doesNotMatch(markup, /<dt>Via<\/dt>/);
  assert.ok((markup.match(/No records in this selection/g) ?? []).length >= 3);
});
