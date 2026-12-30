import assert from 'node:assert/strict';
import { test } from 'node:test';
import teammates, { medianText } from '../ui/views/teammates.js';
import teammate from '../ui/drawers/teammate.js';

const HOSTILE = '<img src=x>';
const FROM = '2026-11-25T00:00:00.000Z';
const TO = '2026-12-01T18:00:00.000Z';
const BUCKETS = ['2026-11-29T00:00:00Z', '2026-11-30T00:00:00Z', '2026-12-01T00:00:00Z'];
const TOKENS = { input: 100, cache_write_5m: 0, cache_write_1h: 50, cache_read: 9000, output: 400, reasoning: 80 };
const BASE_STATE = { view: 'teammates', range: '7d', custom: null, filters: [], sorts: {} };

const series = (keys, complete_since = FROM) => ({
  from: FROM, to: TO, bucket: '1d', complete_since, total: 9, buckets: BUCKETS,
  series: keys.map(([key, values]) => ({ key, values, total: values.reduce((a, b) => a + b, 0) }))
});

const outcomeRow = (key, spawned, substituted, refused, launch_failed) => {
  const count = spawned + substituted + refused + launch_failed;
  return { key, count, share: count / 9, spawned, substituted, refused, launch_failed, median_launch_ms: 8000 };
};

const spendRow = (key, cost, unpriced = 0) => ({
  key, tokens: TOKENS, cost_usd: cost, share: 0.5, records: 4, done: 3, cache_hit: 0.93,
  cost_per_done: cost / 3, median_minutes: 24.5, unpriced_events: unpriced
});

const LINKS = [
  { requested: 'opus', target: 'opus', outcome: 'spawned', count: 3 },
  { requested: 'opus', target: 'refused', outcome: 'refused', count: 1 },
  { requested: 'opus', target: 'launch_failed', outcome: 'launch_failed', count: 1 },
  { requested: 'idle-mate', target: 'codex-sol', outcome: 'substituted', count: 4 }
];

const RHYTHM = {
  from: FROM, to: TO, complete_since: FROM, total: 9,
  weekdays: ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'],
  hours: Array.from({ length: 24 }, (_, i) => String(i).padStart(2, '0')),
  counts: Array.from({ length: 7 }, (_, day) => Array.from({ length: 24 }, (_, hour) => day === 1 && hour === 9 ? 9 : 0))
};

const VIEW_DATA = {
  from: FROM,
  series: series([['opus', [1, 2, 2]], ['codex-sol', [0, 4, 0]]]),
  trends: series([['opus', [1, 2, 2]], ['idle-mate', [0, 4, 0]]]),
  invocations: { from: FROM, to: TO, by: ['requested'], complete_since: FROM, total: 9, rows: [outcomeRow('opus', 3, 0, 1, 1), outcomeRow('idle-mate', 0, 4, 0, 0)] },
  spend: { from: FROM, to: TO, by: ['teammate'], rows: [spendRow('opus', 12, 2), spendRow('codex-sol', 6), spendRow(HOSTILE, 1)], totals: {} },
  flows: { from: FROM, to: TO, complete_since: FROM, total: 9, links: LINKS },
  rhythm: RHYTHM
};

const EMPTY_VIEW = {
  from: FROM,
  series: { ...series([]), total: 0, buckets: [] },
  trends: { ...series([]), total: 0, buckets: [] },
  invocations: { complete_since: FROM, total: 0, rows: [] },
  spend: { rows: [], totals: {} },
  flows: { complete_since: FROM, total: 0, links: [] },
  rhythm: { ...RHYTHM, total: 0, counts: RHYTHM.counts.map(day => day.map(() => 0)) }
};

const snapshot = { filter_options: { teammates: ['codex-sol', 'idle-mate', 'opus'] } };

function recordCall(calls, name, params, signal) {
  calls.push({ name, params, signal });
  return Promise.resolve({ route: name, params });
}

const recorder = (calls, name) => recordCall.bind(null, calls, name);
const WORKFLOWS = { workflows: [
  { id: 'ship', name: `Ship ${HOSTILE}`, source: 'yours', skills: ['tdd'], teammates: ['opus'] },
  { id: 'other', name: 'Other', source: 'yours', skills: ['check'], teammates: ['idle-mate'] },
  { id: 'wf-bug-fix', name: 'Fix a bug', source: 'built-in', skills: ['tdd'], teammates: ['opus'] }
] };
const fakeApi = calls => ({ workflows: async () => WORKFLOWS, series: recorder(calls, 'series'), breakdown: recorder(calls, 'breakdown'), invocations: recorder(calls, 'invocations') });
const pusher = list => (...values) => list.push(values);

function fakeContext(overrides = {}) {
  const calls = [];
  const opened = [];
  const filters = [];
  const state = { ...BASE_STATE, ...overrides };
  return { calls, opened, filters, api: fakeApi(calls), snapshot, state, openSession: pusher(opened), setFilter: pusher(filters) };
}

const routeKey = ({ name, params }) => `${name}:${params.mode ?? ''}:${params.by ?? ''}`;
const routeMap = calls => new Map(calls.map(call => [routeKey(call), call.params]));
const SIGNAL = new AbortController().signal;
const signalOf = call => call.signal;

async function viewCalls(filters = []) {
  const ctx = fakeContext({ filters });
  const data = await teammates.load(ctx, SIGNAL);
  return { ctx, data, routes: routeMap(ctx.calls) };
}

async function drawerCalls(filters = []) {
  const ctx = fakeContext({ filters });
  await teammate.load('opus', ctx, SIGNAL);
  return routeMap(ctx.calls);
}

function assertClean(markup) {
  assert.equal(typeof markup, 'string');
  assert.doesNotMatch(markup, /NaN|Infinity|undefined|\[object/);
  assert.doesNotMatch(markup, /<img|<script|\sstyle=|\son[a-z]+=/i);
}

const leaderboardRows = markup => [...markup.matchAll(/<tr data-row="filter" data-filter="teammate" data-value="([^"]*)"/g)].map(match => match[1]);
const rowOf = (markup, name) => markup.split('<tbody>')[1].split('<tr ').find(row => row.includes(`data-value="${name}"`)) ?? '';

const VIEW_FILTERS = [['outcome', 'refused'], ['model', 'opus-5']];
const MIXED_FILTERS = [...VIEW_FILTERS, ['plan', 'release']];

test('the view loads 6 routes', async () => {
  const { routes } = await viewCalls();
  assert.deepEqual([...routes.keys()].sort(), [
    'breakdown::teammate', 'invocations:breakdown:requested', 'invocations:flows:', 'invocations:rhythm:',
    'invocations:series:requested', 'invocations:series:teammate'
  ]);
});

test('the view passes the abort signal to every route', async () => {
  const { ctx } = await viewCalls();
  assert.deepEqual([...new Set(ctx.calls.map(signalOf))], [SIGNAL]);
});

test('the event route gets only the event filters', async () => {
  const { routes } = await viewCalls(VIEW_FILTERS);
  assert.deepEqual(routes.get('breakdown::teammate').filter, ['model:opus-5']);
});

test('the invocation flow route gets the invocation filters and the same from', async () => {
  const { data, routes } = await viewCalls(VIEW_FILTERS);
  assert.deepEqual(routes.get('invocations:flows:').filter, ['outcome:refused', 'model:opus-5']);
  assert.equal(data.from, routes.get('invocations:flows:').from);
});

const LEADERBOARD_ROUTES = ['breakdown::teammate', 'invocations:breakdown:requested', 'invocations:series:requested'];
const comparisonParams = ({ filter, from, to }) => ({ filter, from, to });
const mixedContext = () => fakeContext({ filters: MIXED_FILTERS, custom: [Date.parse(FROM), Date.parse(TO)] });

test('mixed filters give every leaderboard column the same selection', async () => {
  const ctx = mixedContext();
  await teammates.load(ctx, SIGNAL);
  const routes = routeMap(ctx.calls);
  const expected = { filter: ['model:opus-5'], from: FROM, to: TO };
  assert.deepEqual(LEADERBOARD_ROUTES.map(route => comparisonParams(routes.get(route))), LEADERBOARD_ROUTES.map(() => expected));
});

test('the leaderboard identifies filters outside its shared selection', async () => {
  const ctx = mixedContext();
  const data = await teammates.load(ctx, SIGNAL);
  const markup = teammates.render({ ...data, ...VIEW_DATA }, ctx);
  assert.ok(markup.includes('Leaderboard columns exclude outcome, plan filters.'));
});

test('the leaderboard joins both routes and keeps a teammate that is in only 1 of them', () => {
  const markup = teammates.render(VIEW_DATA, fakeContext());
  assertClean(markup);
  assert.deepEqual(leaderboardRows(markup).sort(), ['&lt;img src=x&gt;', 'codex-sol', 'idle-mate', 'opus'].sort());
});

test('a teammate with invocations and no cost shows dashes for its spend', () => {
  const row = rowOf(teammates.render(VIEW_DATA, fakeContext()), 'idle-mate');
  assert.match(row, />4</);
  assert.match(row, /—/);
  assert.doesNotMatch(row, /\$/);
});

test('a teammate with cost and no invocations shows 0 invocations', () => {
  const row = rowOf(teammates.render(VIEW_DATA, fakeContext()), 'codex-sol');
  assert.match(row, /\$6\.00/);
  assert.match(row, /<td class="number">0</);
});

test('refused and launch failed counts and the unpriced mark reach the leaderboard', () => {
  const row = rowOf(teammates.render(VIEW_DATA, fakeContext()), 'opus');
  assert.match(row, /\$12\.00\*/);
  assert.match(row, /9,550/);
  const cells = [...row.matchAll(/<td class="number">([^<]*)</g)].map(match => match[1]);
  assert.deepEqual([cells[0], ...cells.slice(7, 10)], ['5', '0', '1', '1']);
});

test('the leaderboard share is the cost share of the breakdown route', () => {
  const markup = teammates.render(VIEW_DATA, fakeContext());
  assert.match(markup, />Cost share</);
  assert.doesNotMatch(markup, />Share</);
  assert.match(rowOf(markup, 'opus'), /<td class="number">50\.0%</);
  assert.doesNotMatch(rowOf(markup, 'opus'), /55\.6%/);
});

test('the flow chart sends a null ran_as to its outcome node', () => {
  const markup = teammates.render(VIEW_DATA, fakeContext());
  assert.match(markup, /data-filter="outcome" data-value="refused"/);
  assert.match(markup, /data-filter="outcome" data-value="launch_failed"/);
  assert.match(markup, /data-filter="ran_as" data-value="codex-sol"/);
});

test('the view shows the invocations chart, leaderboard, flow and rhythm, and no trends card', () => {
  const markup = teammates.render(VIEW_DATA, fakeContext());
  for (const name of ['Invocations per day', 'Leaderboard', 'Requested → ran as', 'Invocation rhythm']) {
    assert.ok(markup.includes(name), name);
  }
  assert.doesNotMatch(markup, /Teammate trends|trend-card/);
  assert.match(markup, /9 launch attempts in selected range/);
  assert.match(markup, /viewBox="0 0 1000 220"/);
  assert.match(markup, /data-filter="hour" data-value="9" data-weekday="1"/);
  assert.match(markup, /data-teammate-drawer="idle-mate"/);
});

test('the coverage note shows only when complete_since is later than from', () => {
  const plain = teammates.render(VIEW_DATA, fakeContext());
  assert.doesNotMatch(plain, /complete since/);
  const later = { ...VIEW_DATA, invocations: { ...VIEW_DATA.invocations, complete_since: '2026-11-28T06:00:00Z' } };
  assert.match(teammates.render(later, fakeContext()), /Refusals and launch failures complete since 2026-11-28 UTC/);
});

test('an empty selection renders empty states and no broken markup', () => {
  const markup = teammates.render(EMPTY_VIEW, fakeContext());
  assertClean(markup);
  assert.match(markup, /0 launch attempts in selected range/);
  assert.ok((markup.match(/No records in this selection/g) ?? []).length >= 4);
});

test('the leaderboard follows the sort of the shell', () => {
  const ctx = fakeContext();
  ctx.state.sorts = { leaderboard: { index: 1, direction: 1 } };
  assert.deepEqual(leaderboardRows(teammates.render(VIEW_DATA, ctx)), ['codex-sol', '&lt;img src=x&gt;', 'idle-mate', 'opus']);
});

const INVOCATION = {
  ts: '2026-12-01T17:40:02Z', invocation_id: 'inv-1', project: '/Users/x/multi-herdr', requested: 'opus', ran_as: 'opus',
  outcome: 'spawned', reason: null, model: 'claude-opus-5', pool: 'claude', pool_state: 'tight', mode: 'fresh', run: 'telemetry-ui', task: 'T-4',
  record_id: 'rec-1', by: 'orchestrator', launch_ms: 8400
};
const REFUSED = { ...INVOCATION, invocation_id: 'inv-2', ts: '2026-12-01T16:00:00Z', ran_as: null, outcome: 'refused', reason: 'claude 7d 99%', record_id: null, launch_ms: null };
const FAILED = { ...REFUSED, invocation_id: 'inv-3', outcome: 'launch_failed', reason: 'pane exited' };
const BACKFILLED = { ...INVOCATION, invocation_id: 'backfill-rec-9', ts: '2026-11-26T08:00:00Z', record_id: 'rec-9', by: 'orchestrator', launch_ms: null, backfilled: true };

const DRAWER_DATA = {
  name: 'opus',
  invocations: VIEW_DATA.invocations,
  trend: series([['spawned', [1, 1, 1]], ['refused', [0, 1, 0]], ['launch_failed', [0, 0, 1]]]),
  spend: { rows: [spendRow('opus', 12, 2)], totals: {} },
  models: { rows: [{ ...spendRow('claude-opus-5', 12, 2), records: 4 }], totals: {} },
  flows: { links: LINKS.filter(link => link.requested === 'opus') },
  recent: { total: 4, rows: [INVOCATION, REFUSED, FAILED, BACKFILLED] }
};

const DRAWER_FILTERS = [['teammate', 'sonnet'], ['outcome', 'refused']];

test('the drawer loads 6 routes', async () => {
  const routes = await drawerCalls();
  assert.deepEqual([...routes.keys()].sort(), [
    'breakdown::model', 'breakdown::teammate', 'invocations:breakdown:requested', 'invocations:flows:',
    'invocations:rows:', 'invocations:series:outcome'
  ]);
});

const RECENT_ORDER = ['Time (UTC)', 'Ran as', 'Outcome', 'Reason', 'Pool state', 'Model'];
const recentHeaders = markup => [...markup.matchAll(/data-sort="recent invocations" data-index="\d+"[^>]*>([^<↑↓]*?)(?: [↑↓])?</g)].map(match => match[1]);
const recentRowOf = (markup, record) => markup.slice(markup.indexOf('recent invocations table')).split('<tr ').find(row => row.includes(`data-record="${record}" data-teammate`)) ?? '';

test('the last 20 invocations table has 6 columns', () => {
  assert.deepEqual(recentHeaders(teammate.render(DRAWER_DATA, fakeContext())), RECENT_ORDER);
});

test('a recent row shows its model', () => {
  assert.match(recentRowOf(teammate.render(DRAWER_DATA, fakeContext()), 'rec-1'), />claude-opus-5</);
});

test('the drawer asks for the 20 newest invocations of the requested teammate', async () => {
  const rows = (await drawerCalls(DRAWER_FILTERS)).get('invocations:rows:');
  assert.deepEqual([rows.limit, rows.sort, rows.dir], [20, 'ts', 'desc']);
  assert.deepEqual(rows.filter, ['teammate:sonnet', 'outcome:refused', 'requested:opus']);
});

test('the drawer replaces the teammate filter of the event routes', async () => {
  const routes = await drawerCalls(DRAWER_FILTERS);
  assert.deepEqual(routes.get('breakdown::model').filter, ['teammate:opus']);
});

test('the drawer share comes from all invocations of the page filters', async () => {
  const routes = await drawerCalls(DRAWER_FILTERS);
  assert.deepEqual(routes.get('invocations:breakdown:requested').filter, ['teammate:sonnet', 'outcome:refused']);
});

const DRAWER_SECTIONS = ['Invocations', 'Invocation share', 'Cost per DONE', 'Cache hit', 'Median minutes',
  'Invocation trend', 'Outcomes', 'Models', 'Requested as this teammate, ran as', 'Last 20 invocations', 'Filter the page to this teammate'];
const byValue = (a, b) => a - b;
const ascending = list => list.toSorted(byValue);
const DRAWER_ORDER = ['drawer-head', 'drawer-stats', '<h2>Invocation trend</h2>', '<h2>Requested as this teammate, ran as</h2>', '<h2>Outcomes</h2>', '<h2>Last 20 invocations</h2>'];
const missingFrom = markup => DRAWER_SECTIONS.filter(name => !markup.includes(name));

test('the drawer shows 6 tiles and every section', () => {
  const markup = teammate.render(DRAWER_DATA, fakeContext());
  assertClean(markup);
  assert.equal((markup.match(/class="stat"/g) ?? []).length, 6);
  assert.deepEqual(missingFrom(markup), []);
});

test('the drawer puts the filter action in the header and follows the answer-first order', () => {
  const markup = teammate.render(DRAWER_DATA, fakeContext());
  const head = markup.slice(0, markup.indexOf('drawer-stats'));
  assert.match(head, /class="primary" data-action="filterTeammate"[^>]*>Filter the page to this teammate<\/button>[\s\S]*<button data-close="drawer">/);
  assert.match(head, /data-action="openGraph" data-teammate="opus"/);
  const order = DRAWER_ORDER.map(text => markup.indexOf(text));
  assert.deepEqual(order, ascending(order));
});

test('the last 20 invocations table has no Requested column and clips the reason', () => {
  const markup = teammate.render(DRAWER_DATA, fakeContext());
  const recent = markup.slice(markup.indexOf('recent invocations table'));
  assert.doesNotMatch(recent, />Requested</);
  assert.match(recent, /<span class="clip" data-tip="pane exited/);
});

test('the drawer tiles show the unpriced cost and the share', () => {
  const markup = teammate.render(DRAWER_DATA, fakeContext());
  assert.match(markup, /\$12\.00\*/);
  assert.match(markup, /55\.6%/);
});

test('a drawer model row filters by model and the drawer has no own Back button', () => {
  const markup = teammate.render(DRAWER_DATA, fakeContext());
  assert.match(markup, /data-filter="model" data-value="claude-opus-5"/);
  assert.doesNotMatch(markup, /Back to/);
});

test('a refused or failed row has no session button and filters by outcome', () => {
  const markup = teammate.render(DRAWER_DATA, fakeContext());
  assert.equal((markup.match(/data-action="session"/g) ?? []).length, 4);
  assert.match(markup, /data-row="filter" data-filter="outcome" data-value="refused"/);
  assert.match(markup, /data-row="filter" data-filter="outcome" data-value="launch_failed"/);
  assert.match(markup, /pane exited/);
});

test('a backfilled row opens its session', () => {
  const markup = teammate.render(DRAWER_DATA, fakeContext());
  assert.match(markup, /data-record="rec-9"/);
});

test('the session action opens the session drawer with the teammate as back', () => {
  const ctx = fakeContext();
  teammate.actions.session({ dataset: { record: 'rec-1', teammate: 'opus' } }, ctx);
  assert.deepEqual(ctx.opened, [['rec-1', 'opus']]);
});

test('the filter button sets the teammate filter', () => {
  const ctx = fakeContext();
  teammate.actions.filterTeammate({ dataset: { teammate: 'opus' } }, ctx);
  assert.deepEqual(ctx.filters, [['teammate', 'opus']]);
});

test('a teammate with no invocations renders zero tiles and empty states', () => {
  const empty = {
    name: 'ghost', invocations: { total: 0, rows: [] }, trend: series([]), spend: { rows: [] }, models: { rows: [] },
    flows: { links: [] }, recent: { total: 0, rows: [] }
  };
  const markup = teammate.render(empty, fakeContext());
  assertClean(markup);
  assert.equal((markup.match(/class="stat"/g) ?? []).length, 6);
  assert.match(markup, /ghost/);
  assert.ok((markup.match(/No records in this selection/g) ?? []).length >= 4);
});

test('only Invocations and Cost draw an in-cell bar in the leaderboard', () => {
  const row = rowOf(teammates.render(VIEW_DATA, fakeContext()), 'opus');
  assert.equal((row.match(/class="cell-track"/g) ?? []).length, 2);
});

const LEADER_ORDER = ['Teammate', 'Invocations', 'Cost', 'Cost share', 'Tokens', 'Cost / DONE', 'Cache hit', 'Median min', 'Substituted', 'Refused', 'Launch failed', 'Trend'];
const leaderHeaders = markup => [...markup.matchAll(/data-sort="leaderboard" data-index="\d+"[^>]*>([^<↑↓]*?)(?: [↑↓])?</g)].map(match => match[1]);

test('the leaderboard puts cost next to invocations and names have no link mark', () => {
  const markup = teammates.render(VIEW_DATA, fakeContext());
  assert.deepEqual(leaderHeaders(markup), LEADER_ORDER);
  assert.doesNotMatch(markup, /↗/);
});

test('Cost / DONE and Median min align right when no row has a value', () => {
  const blank = { ...VIEW_DATA, spend: { ...VIEW_DATA.spend, rows: VIEW_DATA.spend.rows.map(row => ({ ...row, cost_per_done: null, median_minutes: null })) } };
  const markup = teammates.render(blank, fakeContext());
  assert.match(markup, /<th scope="col" class="number"><button data-sort="leaderboard" data-index="5">Cost \/ DONE/);
  assert.match(markup, /<th scope="col" class="number"><button data-sort="leaderboard" data-index="7">Median min/);
  assertClean(markup);
});

test('a median of 60 minutes or more shows as a duration', () => {
  assert.equal(medianText(24.5), '24.5');
  assert.equal(medianText(1864.9), '1d 7h');
  assert.equal(medianText(95), '1h 35m');
  assert.equal(medianText(null), '—');
});

const idOf = item => item.id;
const refuseBusy = () => Promise.reject(new Error('busy'));

test('the drawer lists only the named workflows of the operator that use the teammate', async () => {
  const { uses } = await teammate.load('opus', fakeContext(), new AbortController().signal);
  assert.deepEqual(uses.map(idOf), ['ship']);
});

test('the drawer still loads when the workflows cannot be read', async () => {
  const ctx = fakeContext();
  ctx.api.workflows = refuseBusy;
  assert.equal((await teammate.load('opus', ctx, new AbortController().signal)).uses, null);
});
