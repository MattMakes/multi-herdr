import assert from 'node:assert/strict';
import { test } from 'node:test';
import overview, { STACK_KEYS } from '../ui/views/overview.js';

const HOSTILE = '<img src=x>';
const NOW = '2026-12-01T18:00:00Z';
const BUCKETS = ['2026-11-29T00:00:00Z', '2026-11-30T00:00:00Z', '2026-12-01T00:00:00Z'];
const TOKENS = { input: 100, cache_write_5m: 0, cache_write_1h: 50, cache_read: 9000, output: 400, reasoning: 80 };
const BASE_STATE = { view: 'overview', range: '7d', custom: null, filters: [], stack: 'teammate', sorts: {} };
const PROJECT = '/Users/x/multi-herdr';

const totals = (cost, unpriced = 0) => ({
  tokens: TOKENS, cost_usd: cost, records: 4, done: 2, cache_hit: 0.91, cost_per_done: cost / 2,
  orchestrator_share: 0.27, idle_spend_share: 0.04, unpriced_events: unpriced
});

const breakdown = (cost, unpriced = []) => ({
  rows: [], unpriced, totals: totals(cost, unpriced.reduce((sum, row) => sum + row.events, 0))
});

const series = (entries, buckets = BUCKETS) => ({
  metric: 'cost', bucket: '1d', buckets,
  series: entries.map(([key, values, unpriced_events = 0]) => ({ key, values, total: values.reduce((a, b) => a + b, 0), unpriced_events }))
});

const NORMAL_DATA = {
  stream: series([['opus', [1, 2, 3]], ['sonnet', [2, 1, 0]]]),
  range: breakdown(42.5),
  today: breakdown(7.25),
  launches: { total: 12, rows: [] },
  calendar: series([['', [4, 5, 6]]])
};

const UNPRICED = [{ model: 'seed-unpriced-model', events: 3, tokens: { input: 10, cache_write_5m: 0, cache_write_1h: 0, cache_read: 200, output: 40 } }];

const UNPRICED_DATA = {
  ...NORMAL_DATA,
  stream: series([['local-pi', [0, 1, 1], 3]]),
  range: breakdown(42.5, UNPRICED),
  today: breakdown(7.25, UNPRICED)
};

const EMPTY_DATA = {
  stream: series([], []),
  range: { rows: [], unpriced: [], totals: { tokens: {}, cost_usd: 0, records: 0, done: 0, cache_hit: null, cost_per_done: null, orchestrator_share: null, idle_spend_share: null, unpriced_events: 0 } },
  today: { rows: [], unpriced: [], totals: { tokens: {}, cost_usd: 0, unpriced_events: 0 } },
  launches: { total: 0, rows: [] },
  calendar: series([], [])
};

const window = (name, minutes, used, extra = {}) => ({ name, minutes, scope_model: null, used, resets_at: '2026-12-02T18:00:00Z', ...extra });

const POOLS = {
  claude: { state: 'tight', windows: [window('5h', 300, 0.2, { resets_at: '2026-12-01T20:00:00Z' }), window('7d', 10080, 0.5), window('7d', 10080, 0.03, { scope_model: 'fable' })] },
  codex: { state: 'ok', windows: [window('7d', 10080, 0.6, { manual: true })], manual_state: 'exhausted', manual_state_note: 'operator says out' },
  'opencode-zen': { state: 'ok', no_signal: true, windows: [] },
  local: { state: 'broken', error: 'pi --version exited 1', windows: [] },
  mystery: { state: 'weird', windows: [] }
};

const liveRow = (record_id, extra = {}) => ({
  project: PROJECT, record_id, role: `${record_id}-role`, teammate: 'opus', via: null, kind: 'worker', agent: 'claude',
  model: 'claude-opus-5-5', phase: 'implementation', plan: 'plan-a', run: 'run-a', status: 'working', task_head: 'x',
  tokens: TOKENS, cost_usd: 1.5, rate_tokens_per_min: 120, rate_usd_per_hour: 0.4, last_event_at: '2026-12-01T17:59:00Z',
  idle: false, pool: 'claude', pool_state: 'tight', ...extra
});

const LIVE = [
  liveRow('r1'),
  liveRow('r2', { teammate: 'sonnet', idle: true, via: 'codex-sol', pool: 'codex', pool_state: 'exhausted' })
];

const snapshotBody = (extra = {}, server = {}) => ({
  snapshot: {
    generated_at: NOW, pools: POOLS, live: LIVE, projects: 2,
    insights: { orchestrator_share: 0.3, cache_hit: 0.9, idle_spend_share: 0.05, top_plan: 'plan-a' },
    unread: [{ record_id: 'r1', role: 'r1-role', agent: 'claude', reason: 'waiting on review', project: PROJECT, teammate: 'opus', pool: 'claude', last_event_at: '2026-12-01T17:59:00Z' }],
    ...extra
  },
  server: { last_error: null, ...server },
  filter_options: { projects: [PROJECT], pools: Object.keys(POOLS), teammates: ['opus', 'sonnet', 'local-pi'] }
});

function recordCall(calls, name, params, signal) {
  calls.push({ name, params, signal });
  return Promise.resolve({ route: name, params });
}

const recorder = (calls, name) => recordCall.bind(null, calls, name);
const fakeApi = calls => ({ series: recorder(calls, 'series'), breakdown: recorder(calls, 'breakdown'), invocations: recorder(calls, 'invocations') });
const pusher = list => (...values) => list.push(values);

function fakeContext(overrides = {}, body = snapshotBody()) {
  const calls = [];
  const settings = [];
  return { calls, settings, api: fakeApi(calls), snapshot: body, state: { ...BASE_STATE, ...overrides }, setSettings: pusher(settings) };
}

const renderWith = (data, overrides, body) => overview.render(data, fakeContext(overrides, body));
const count = (html, text) => html.split(text).length - 1;
const between = (html, start, end) => html.slice(html.indexOf(start), html.indexOf(end, html.indexOf(start)));
const callKey = call => `${call.name}:${call.params.by ?? call.params.bucket ?? call.params.mode}`;
const keyedCalls = calls => Object.fromEntries(calls.map(call => [callKey(call), call]));

async function callsOf(ctx) {
  await overview.load(ctx, 'signal');
  return keyedCalls(ctx.calls);
}

const startsAt = from => call => call.params.from === from;
const callName = call => call.name;

test('stack keys are the 11 keys of the spec', () => {
  assert.deepEqual(STACK_KEYS, ['teammate', 'phase', 'agent', 'project', 'plan', 'run', 'kind', 'model', 'pool', 'via', 'effort']);
});

test('load asks for the cost stream by the stack key with the page filters', async () => {
  const calls = await callsOf(fakeContext({ stack: 'model', filters: [['project', PROJECT]] }));
  const stream = calls['series:model'];
  assert.equal(stream.params.metric, 'cost');
  assert.deepEqual(stream.params.filter, [`project:${encodeURIComponent(PROJECT)}`]);
  assert.equal(stream.signal, 'signal');
});

test('load falls back to the teammate stack for an unknown stack key', async () => {
  const calls = await callsOf(fakeContext({ stack: 'nonsense' }));
  assert.ok(calls['series:teammate']);
});

test('load asks for today spend and today launches from UTC midnight', async t => {
  t.mock.timers.enable({ apis: ['Date'], now: Date.parse('2026-12-01T23:59:59.999Z') });
  const ctx = fakeContext({ range: '30d' });
  await overview.load(ctx);
  const today = keyedCalls(ctx.calls.filter(startsAt('2026-12-01T00:00:00.000Z')));
  assert.deepEqual(Object.values(today).map(callName).sort(), ['breakdown', 'invocations']);
  assert.ok(today['invocations:outcome']);
});

test('load asks for the 35-day calendar without the time filters', async () => {
  const calls = await callsOf(fakeContext({ filters: [['date', '2026-11-30'], ['hour', '9'], ['model', 'm']] }));
  const calendar = calls['series:1d'];
  assert.deepEqual(calendar.params.filter, ['model:m']);
  assert.equal(Date.parse(calendar.params.to) - Date.parse(calendar.params.from) > 33 * 86400000, true);
});

test('render shows the hero spend and the stream graph by the stack key', () => {
  const html = renderWith(NORMAL_DATA);
  assert.match(html, /<span class="hero-figure"[^>]*>\$42\.50<\/span>/);
  assert.match(html, /class="stream-layer"/);
  assert.match(html, /data-filter="teammate" data-value="opus"/);
});

test('render offers 11 stack options and selects the current one', () => {
  const html = renderWith(NORMAL_DATA, { stack: 'phase' });
  const select = between(html, '<select id="overview-stack"', '</select>');
  assert.equal(count(select, '<option'), 11);
  assert.match(select, /data-action="stack"/);
  assert.match(select, /<option value="phase" selected>/);
});

test('the stack action writes the stack setting', () => {
  const ctx = fakeContext();
  overview.actions.stack({ value: 'model' }, ctx);
  assert.deepEqual(ctx.settings, [[[['stack', 'model']]]]);
});

test('render shows 6 insight tiles, each with its definition', () => {
  const html = renderWith(NORMAL_DATA);
  const stats = between(html, '<div class="card stats">', '</section>');
  assert.equal(count(stats, 'class="stat"'), 6);
  assert.match(stats, /Spend today<\/small><strong[^>]*>\$7\.25</);
  assert.match(stats, /data-tip="Cost with kind orchestrator divided by total cost\."[^>]*><small>Orchestrator share<\/small><strong>27\.0%/);
  assert.match(stats, /Cache read divided by cache read plus fresh tokens/);
  assert.match(stats, /<small>Idle spend share<\/small><strong>4\.0%/);
  assert.match(stats, /<small>Cost per DONE<\/small><strong>\$21\.25/);
  assert.match(stats, /<small>Invocations today<\/small><strong>12</);
});

test('render shows the top plan as a filter chip', () => {
  const html = renderWith(NORMAL_DATA);
  assert.match(html, /<button class="top-plan" data-filter="plan" data-value="plan-a"/);
});

test('render leaves out the top plan chip when the snapshot has none', () => {
  const html = renderWith(NORMAL_DATA, {}, snapshotBody({ insights: {} }));
  assert.doesNotMatch(html, /class="top-plan"/);
});

test('render shows a gauge row for each pool with a filter button and a state badge', () => {
  const html = renderWith(NORMAL_DATA);
  assert.equal(count(html, 'class="gauge-row"'), 5);
  assert.match(html, /data-filter="pool" data-value="claude"/);
  assert.match(html, /state-tight">tight</);
  assert.match(html, /data-view="pools"/);
});

test('a pool gauge shows the worst unscoped window and names the scoped window', () => {
  const claude = between(renderWith(NORMAL_DATA), 'data-value="claude"', 'class="gauge-row"');
  assert.match(renderWith(NORMAL_DATA), /claude · 50% used/);
  assert.match(claude, /7d · /);
  assert.match(claude, /fable 7d 3%/);
});

test('a pool forecast reports the run-out time from the pace', () => {
  const html = renderWith(NORMAL_DATA);
  const claude = between(html, 'data-value="claude"', 'class="gauge-row"');
  assert.match(claude, />7d · 0\.58× · Within limit to reset<\/div>/);
});

const noteTip = match => match[1];
const noteText = match => match[2];
const noteLines = markup => [...markup.matchAll(/<div class="note pool-note" data-tip="([^"]*)">([^<]*)<\/div>/g)];

test('a pool note puts the reset and the scoped window on a 2nd line with the full text in the tooltip', () => {
  const lines = noteLines(between(renderWith(NORMAL_DATA), 'data-value="claude"', 'class="gauge-row"'));
  assert.deepEqual(lines.map(noteText), ['7d · 0.58× · Within limit to reset', 'resets Dec 2 18:00Z · fable 7d 3%']);
  assert.deepEqual(lines.map(noteTip), lines.map(noteText));
});

test('the KPI strip comes directly after the heading and before the hero row', () => {
  const stack = renderWith(NORMAL_DATA).split('<div class="stack">')[1];
  assert.ok(stack.startsWith('<div class="card stats">'));
  assert.ok(stack.indexOf('class="hero-layout"') > stack.indexOf('class="stat"'));
});

test('an overridden pool shows the manual state and a manual pill', () => {
  const codex = between(renderWith(NORMAL_DATA), 'data-value="codex"', 'class="gauge-row"');
  assert.match(codex, /state-exhausted">exhausted</);
  assert.match(codex, /class="badge"[^>]*>manual</);
  assert.match(codex, /operator says out/);
});

test('a keyless pool shows its error note and an empty gauge', () => {
  const html = renderWith(NORMAL_DATA);
  const local = between(html, 'data-value="local"', '</div></div>');
  assert.match(local, /pi --version exited 1/);
  assert.match(html, /local · No quota signal/);
});

test('a no-signal pool shows the public work note', () => {
  const zen = between(renderWith(NORMAL_DATA), 'data-value="opencode-zen"', '</div></div>');
  assert.match(zen, /no signal · public work only/);
});

test('an unknown pool shows the unknown badge and no reading', () => {
  const mystery = between(renderWith(NORMAL_DATA), 'data-value="mystery"', '</div></div>');
  assert.match(mystery, /state-unknown">weird</);
  assert.match(mystery, /no reading/);
});

test('the pool filter keeps only the chosen pool', () => {
  const html = renderWith(NORMAL_DATA, { filters: [['pool', 'codex']] });
  assert.equal(count(html, 'class="gauge-row"'), 1);
});

test('the live panes table shows each pane with its counts and subtitle', () => {
  const html = renderWith(NORMAL_DATA);
  assert.match(html, /2 of 2 panes in selection · 0 fleets · updates live/);
  assert.match(html, /data-session="r1"/);
  assert.match(html, /data-live="r1" data-field="cost">\$1\.50</);
});

test('the live panes subtitle counts both orchestrators of the same project', () => {
  const live = [liveRow('a', { kind: 'orchestrator' }), liveRow('b', { kind: 'orchestrator' }), liveRow('c')];
  const html = renderWith(NORMAL_DATA, {}, snapshotBody({ live, projects: 1 }));
  assert.match(html, /3 of 3 panes in selection · 2 fleets · updates live/);
});

test('an idle substituted pane is dimmed with a via badge and an Idle state', () => {
  const html = renderWith(NORMAL_DATA);
  assert.match(html, /data-session="r2"[^>]*class="dim"/);
  assert.match(html, /&gt;codex-sol/);
  assert.match(html, /<td>Idle<\/td>/);
  assert.match(html, /data-live="r2" data-field="cost">\$1\.50</);
});

test('a live pane with unpriced events stars its cost and today spend', () => {
  const body = snapshotBody({ live: [liveRow('r4', { unpriced_events: 2 })] });
  const html = renderWith(NORMAL_DATA, {}, body);
  assert.match(html, /data-live="r4" data-field="cost">\$1\.50\*</);
  assert.match(html, /Spend today<\/small><strong[^>]*>\$7\.25\*</);
});

test('a pool with only scoped windows shows an empty gauge and its worst scoped window', () => {
  const scopedOnly = { google: { state: 'ok', reason: 'scoped only', windows: [window('7d', 10080, 0.1, { scope_model: 'gemini' }), window('5h', 300, 0.4, { scope_model: 'argon' })] } };
  const html = renderWith(NORMAL_DATA, {}, snapshotBody({ pools: scopedOnly }));
  assert.match(html, /google · No quota signal/);
  assert.match(html, />argon 5h 40%</);
});

test('a pool that fills before its reset reports the run-out time', () => {
  const fast = { claude: { state: 'tight', windows: [window('5h', 300, 0.8, { resets_at: '2026-12-01T20:00:00Z' })] } };
  const html = renderWith(NORMAL_DATA, {}, snapshotBody({ pools: fast }));
  assert.match(html, /5h · 1\.33× · 100% in 0h 45m/);
});

test('the live panes table keeps only rows that match the filters', () => {
  const html = renderWith(NORMAL_DATA, { filters: [['teammate', 'sonnet']] });
  assert.match(html, /1 of 2 panes in selection/);
  assert.doesNotMatch(html, /data-live="r1"/);
});

test('the live panes table follows the stored sort', () => {
  const html = renderWith(NORMAL_DATA, { sorts: { live: { index: 0, direction: -1 } } });
  assert.ok(html.indexOf('data-session="r2"') < html.indexOf('data-session="r1"'));
});

test('the calendar has 35 day cells that filter by date', () => {
  const html = renderWith(NORMAL_DATA);
  assert.equal(count(html, 'data-filter="date"'), 35);
  assert.match(html, /data-value="2026-12-01"/);
});

test('the notices list unread sessions and open the session drawer', () => {
  const html = renderWith(NORMAL_DATA);
  const notices = between(html, 'id="overview-notices"', '</section>');
  assert.match(notices, /Unread session/);
  assert.match(notices, /r1-role \(claude\)/);
  assert.match(notices, /waiting on review/);
  assert.match(notices, /data-session="r1"/);
  assert.match(notices, /17:59/);
});

test('the notices show a collector error', () => {
  const html = renderWith(NORMAL_DATA, {}, snapshotBody({}, { last_error: 'disk full' }));
  assert.match(between(html, 'id="overview-notices"', '</section>'), /Collector error.*disk full/);
});

test('unpriced events mark the hero, the stream legend and today spend with a star', () => {
  const html = renderWith(UNPRICED_DATA);
  assert.match(html, /class="hero-figure" data-tip="Includes 3 unpriced event\(s\), 250 tokens not in \$: seed-unpriced-model"[^>]*>\$42\.50\*</);
  assert.match(html, /local-pi · \$2\.00\*/);
  assert.match(html, /Spend today<\/small><strong[^>]*>\$7\.25\*</);
  assert.match(html, /Cost per DONE<\/small><strong>\$21\.25\*</);
});

test('unpriced models appear in the notices and filter by model', () => {
  const notices = between(renderWith(UNPRICED_DATA), 'id="overview-notices"', '</section>');
  assert.match(notices, /Unpriced model/);
  assert.match(notices, /seed-unpriced-model \*/);
  assert.match(notices, /3 event\(s\), 250 tokens not in \$/);
  assert.match(notices, /data-filter="model" data-value="seed-unpriced-model"/);
});

test('no data renders empty states and dashes', () => {
  const body = snapshotBody({ pools: {}, live: [], unread: [], insights: {} });
  const html = renderWith(EMPTY_DATA, {}, body);
  assert.match(html, /\$0\.00/);
  assert.match(html, /No pool readings in this selection\./);
  assert.match(html, /No live panes in this selection\./);
  assert.match(html, /No collector notices\./);
  assert.match(html, /<small>Cache hit<\/small><strong>—/);
  assert.doesNotMatch(html, /class="stream-layer"/);
});

test('render works before the first snapshot arrives', () => {
  const html = renderWith(EMPTY_DATA, {}, null);
  assert.match(html, /Fleet overview/);
});

test('render escapes hostile values', () => {
  const body = snapshotBody({ live: [liveRow(HOSTILE, { role: HOSTILE })], pools: { [HOSTILE]: { state: HOSTILE, error: HOSTILE } }, insights: { top_plan: HOSTILE } });
  const data = { ...NORMAL_DATA, stream: series([[HOSTILE, [1, 1, 1]]]) };
  assert.doesNotMatch(renderWith(data, {}, body), /<img/);
});

function fakeNode(attrs, text = '') {
  return { dataset: { ...attrs }, textContent: text, outerHTML: '' };
}

const LIVE_NODE = /<(\w+)([^>]*data-live="([^"]*)" data-field="([^"]*)"[^>]*)>([^<]*)/g;
const SECTION_NODE = /<section class="card" id="([^"]+)" data-sig="([^"]+)"/g;
const attrValue = (attrs, name) => attrs.match(new RegExp(`data-${name}="([^"]*)"`))?.[1]?.replaceAll('&quot;', '"');
const sectionEntry = ([, id, sig]) => [id, fakeNode({ sig })];
const always = value => () => value;
const isSpendToday = node => node.dataset.field === 'spend-today';
const otherNode = (selector, today) => selector.includes('spend-today') ? today : null;
const lookup = (sections, today) => selector => selector.startsWith('#') ? sections.get(selector.slice(1)) : otherNode(selector, today);

function parseLive([, , attrs, live, field, text]) {
  const data = { live, field, base: attrValue(attrs, 'base'), unpriced: attrValue(attrs, 'unpriced'), costs: attrValue(attrs, 'costs') };
  return fakeNode(data, text);
}

function fakeRoot(html) {
  const nodes = [...html.matchAll(LIVE_NODE)].map(parseLive);
  const sections = new Map([...html.matchAll(SECTION_NODE)].map(sectionEntry));
  return { nodes, sections, querySelectorAll: always(nodes), querySelector: lookup(sections, nodes.find(isSpendToday)) };
}

const textOf = (root, live, field) => root.nodes.find(node => node.dataset.live === live && node.dataset.field === field).textContent;
const bumped = body => ({ ...body, snapshot: { ...body.snapshot, live: body.snapshot.live.map(row => ({ ...row, cost_usd: row.cost_usd + 1 })) } });

test('a stream update changes live numbers in place and keeps the sections', () => {
  const body = snapshotBody();
  const root = fakeRoot(renderWith(NORMAL_DATA, {}, body));
  overview.live(fakeContext({}, bumped(body)), root);
  assert.equal(textOf(root, 'r1', 'cost'), '$2.50');
  assert.equal(textOf(root, 'overview', 'spend-today'), '$9.25');
  assert.equal([...root.sections.values()].filter(node => node.outerHTML).length, 0);
});

test('a stream update that only reorders the panes keeps the live panes section', () => {
  const body = snapshotBody();
  const root = fakeRoot(renderWith(NORMAL_DATA, {}, body));
  overview.live(fakeContext({}, { ...body, snapshot: { ...body.snapshot, live: [...LIVE].reverse() } }), root);
  assert.equal(root.sections.get('overview-live').outerHTML, '');
});

test('a stream update that adds a pane rewrites only the live panes section', () => {
  const body = snapshotBody();
  const root = fakeRoot(renderWith(NORMAL_DATA, {}, body));
  const grown = { ...body, snapshot: { ...body.snapshot, live: [...LIVE, liveRow('r3')] } };
  overview.live(fakeContext({}, grown), root);
  assert.match(root.sections.get('overview-live').outerHTML, /data-session="r3"/);
  assert.equal(root.sections.get('overview-pools').outerHTML, '');
  assert.equal(root.sections.get('overview-notices').outerHTML, '');
});

test('a stream update with a new pool state rewrites the pools section', () => {
  const body = snapshotBody();
  const root = fakeRoot(renderWith(NORMAL_DATA, {}, body));
  const changed = { ...body, snapshot: { ...body.snapshot, pools: { ...POOLS, claude: { ...POOLS.claude, state: 'exhausted' } } } };
  overview.live(fakeContext({}, changed), root);
  assert.match(root.sections.get('overview-pools').outerHTML, /state-exhausted/);
});

const unreadNote = (i, reason, extra = {}) => ({
  record_id: `u${i}`, role: `role-${i}`, agent: 'claude', reason, project: null, teammate: null, pool: null, last_event_at: null, ...extra
});
const manyUnread = count => Array.from({ length: count }, (_, i) => unreadNote(i, i % 2 ? 'transcript missing' : 'no session file'));
const noticesOf = html => between(html, 'id="overview-notices"', '</section>');
const noticeRowCount = notices => count(notices, '<tr ');

test('many unread sessions give 1 notice row for each reason', () => {
  const notices = noticesOf(renderWith(NORMAL_DATA, {}, snapshotBody({ unread: manyUnread(205) })));
  assert.equal(noticeRowCount(notices), 2);
  assert.match(notices, /103 sessions/);
  assert.match(notices, /102 sessions/);
  assert.match(notices, /Unread sessions/);
});

test('a grouped unread notice opens the System view', () => {
  const notices = noticesOf(renderWith(NORMAL_DATA, {}, snapshotBody({ unread: manyUnread(4) })));
  assert.match(notices, /<tr data-row="view" data-view="system" tabindex="0" aria-label="Open the System view for 2 unread sessions"/);
  assert.doesNotMatch(notices, /data-session=/);
});

test('a grouped unread notice shows the newest last event of its sessions', () => {
  const unread = [unreadNote(1, 'gone', { last_event_at: '2026-12-01T09:10:00Z' }), unreadNote(2, 'gone', { last_event_at: '2026-12-01T11:20:00Z' })];
  const notices = noticesOf(renderWith(NORMAL_DATA, {}, snapshotBody({ live: [], unread })));
  assert.match(notices, /11:20/);
  assert.doesNotMatch(notices, /09:10/);
});

test('an unread notice shows its own last event without a live pane', () => {
  const unread = [unreadNote(1, 'gone', { last_event_at: '2026-12-01T16:42:00Z' })];
  assert.match(noticesOf(renderWith(NORMAL_DATA, {}, snapshotBody({ live: [], unread }))), /16:42/);
});

test('an unread notice from an earlier day shows its date', () => {
  const unread = [unreadNote(1, 'gone', { last_event_at: '2026-11-06T18:47:00Z' })];
  assert.match(noticesOf(renderWith(NORMAL_DATA, {}, snapshotBody({ live: [], unread }))), />2026-11-06 18:47</);
});

test('an unread notice from today shows only its time', () => {
  const unread = [unreadNote(1, 'gone', { last_event_at: '2026-12-01T16:42:00Z' })];
  assert.match(noticesOf(renderWith(NORMAL_DATA, {}, snapshotBody({ live: [], unread }))), />16:42</);
});

test('an unread notice with no last event shows a dash', () => {
  const notices = noticesOf(renderWith(NORMAL_DATA, {}, snapshotBody({ live: [], unread: [unreadNote(1, 'gone')] })));
  assert.match(notices, /<td[^>]*>—<\/td>/);
});

const UNREAD_SPREAD = [
  unreadNote(1, 'one', { project: PROJECT, teammate: 'opus', pool: 'claude' }),
  unreadNote(2, 'two', { project: '/Users/x/other', teammate: 'sonnet', pool: 'codex' }),
  unreadNote(3, 'three')
];
const filteredNotices = filters => noticesOf(renderWith(NORMAL_DATA, { filters }, snapshotBody({ unread: UNREAD_SPREAD })));
const reasonShown = notices => note => notices.includes(`>${note.reason}<`);
const reasonOf = note => note.reason;
const shownReasons = notices => UNREAD_SPREAD.filter(reasonShown(notices)).map(reasonOf);
const noticeCase = (filters, kept) => () => assert.deepEqual(shownReasons(filteredNotices(filters)), kept);

test('unread notices follow the project filter', noticeCase([['project', PROJECT]], ['one']));
test('unread notices follow the teammate filter', noticeCase([['teammate', 'sonnet']], ['two']));
test('unread notices follow the pool filter', noticeCase([['pool', 'claude'], ['pool', 'codex']], ['one', 'two']));
test('unread notices ignore the other filters', noticeCase([['model', 'claude-opus-5-5']], ['one', 'two', 'three']));

const UNPRICED_AT = [{ ...UNPRICED[0], last_event_at: '2026-12-01T14:05:00Z' }, { ...UNPRICED[0], model: 'no-time-model', last_event_at: null }];

test('an unpriced notice shows the last event of its model', () => {
  const data = { ...UNPRICED_DATA, range: breakdown(42.5, UNPRICED_AT) };
  const notices = noticesOf(renderWith(data, {}, snapshotBody({ unread: [] })));
  assert.match(notices, /seed-unpriced-model \*.*?14:05/s);
  assert.match(notices, /no-time-model \*<\/td><td[^>]*>[^<]*<\/td><td[^>]*>—<\/td>/);
});

const EPOCH = '1970-01-01T00:00:00Z';
const SCOPED_ONLY = {
  state: 'ok', reason: `5h:gpt-oss 0%, resets ${EPOCH} · 7d gemini 10%`,
  windows: [window('5h', 300, 0, { scope_model: 'gpt-oss', resets_at: EPOCH }), window('7d', 10080, 0.1, { scope_model: 'gemini' })]
};
const googleRow = () => between(renderWith(NORMAL_DATA, {}, snapshotBody({ pools: { google: SCOPED_ONLY } })), 'data-value="google"', '</div></div>');

test('a pool with only scoped windows names its worst scoped window', () => assert.match(googleRow(), /gemini 7d 10%/));

test('a pool with only scoped windows never prints an epoch reset', () => assert.doesNotMatch(googleRow(), /1970/));

const statTags = html => [...html.matchAll(/<div class="stat"[^>]*>/g)].map(match => match[0]);
const unfocusable = tags => tags.filter(tag => !tag.includes('tabindex="0"'));

test('each KPI tile takes keyboard focus so its definition shows on focus', () => {
  const tiles = statTags(renderWith(NORMAL_DATA));
  assert.equal(tiles.length, 6);
  assert.deepEqual(unfocusable(tiles), []);
});

test('the overview heading shows the selected range next to the top plan', () => {
  const heading = renderWith(NORMAL_DATA, { custom: [Date.parse('2026-11-02T00:00:00Z'), Date.parse('2026-12-01T18:00:00Z')] }).split('<div class="stack">')[0];
  assert.match(heading, /Top plan/);
  assert.match(heading, /Nov 2 – Dec 1 · UTC/);
});
