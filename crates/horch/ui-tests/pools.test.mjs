import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import pools from '../ui/views/pools.js';

const HOSTILE = '<img src=x>';
const NOW = Date.parse('2026-12-01T18:00:00Z');
const BASE_STATE = { view: 'pools', range: '7d', custom: null, filters: [], sorts: {} };
const SIGNAL = new AbortController().signal;

const window5h = { name: '5h', minutes: 300, scope_model: null, used: 0.4, resets_at: '2026-12-01T20:00:00Z' };
const window7d = {
  name: '7d', minutes: 10080, scope_model: null, used: 0.85, resets_at: '2026-12-04T14:00:00Z',
  probe_used: 0.79, manual: true, override_hold: 'until_probe', override_set_at: '2026-12-01T17:00:00Z', override_note: 'settings page shows 85%'
};
const windowFable = { name: '7d', minutes: 10080, scope_model: 'fable', used: 0.03, resets_at: '2026-12-04T14:00:00Z' };
const windowPast = { name: '5h', minutes: 300, scope_model: null, used: 0.6, resets_at: '2026-12-01T16:00:00Z' };

const POOLS = {
  claude: { state: 'tight', windows: [window5h, window7d, windowFable] },
  codex: {
    state: 'exhausted', windows: [windowPast], manual_state: 'exhausted', manual_state_hold: 'pinned',
    manual_state_note: 'Marked exhausted', manual_state_set_at: '2026-12-01T17:30:00Z'
  },
  'opencode-zen': { state: 'ok', windows: [], no_signal: true, reason: '* public work only' }
};

const WINDOW_OVERRIDE = {
  pool: 'codex', window: '5h', minutes: 300, scope_model: null, used: 0.5, resets_at: '2026-12-01T21:00:00Z',
  set_at: '2026-12-01T17:00:00Z', hold: 'until_probe', note: 'from the dashboard'
};
const STATE_OVERRIDE = { pool: 'codex', force_state: 'tight', resets_at: null, set_at: '2026-12-01T17:30:00Z', hold: 'pinned', note: null };
const OVERRIDES = { schema: 1, overrides: [WINDOW_OVERRIDE], state_overrides: [STATE_OVERRIDE] };
const MARKED = { ...STATE_OVERRIDE, force_state: 'exhausted', set_at: '2026-12-01T18:00:00Z', note: 'Marked exhausted' };

const snapshotWith = (pools, overrides = OVERRIDES) => ({
  snapshot: { pools }, overrides, filter_options: { pools: Object.keys(pools), teammates: ['opus', 'sonnet'] }
});

const entry = (ts, window, used, extra = {}) => ({
  ts, pool: 'claude', window, minutes: window === '5h' ? 300 : 10080, scope_model: null, used,
  resets_at: null, state: 'ok', source: 'get_usage', action: null, note: null, ...extra
});

const HISTORY = {
  entries: [
    entry('2026-12-01T16:00:00Z', '5h', 0.3),
    entry('2026-11-28T00:00:00Z', '7d', 0.2),
    entry('2026-11-30T00:00:00Z', '7d', 0.79),
    entry('2026-12-01T17:00:00Z', '7d', 0.85, { source: 'manual', action: 'set', note: 'settings page shows 85%' }),
    entry('2026-12-01T17:30:00Z', null, null, { pool: 'codex', minutes: null, state: 'exhausted', source: 'manual', action: 'force_state', note: HOSTILE }),
    entry('2026-11-01T00:00:00Z', '7d', 0.1, { source: 'manual', action: 'clear' })
  ]
};

const refusal = (ts, pool) => ({ ts, pool, requested: 'opus', outcome: 'refused', reason: `quota guard: ${pool} exhausted` });
const REFUSALS = { rows: [refusal('2026-12-01T17:45:00Z', 'claude'), refusal('2026-11-30T10:00:00Z', 'codex')] };

const cell = (row, col, cost) => ({ row, col, cost_usd: cost });
const SPEND = {
  by: ['pool', 'teammate'],
  cells: [
    cell('claude', 'opus', 12), cell('claude', 'sonnet', 30), cell('claude', 'a', 1), cell('claude', 'b', 2),
    cell('claude', 'c', 3), cell('claude', HOSTILE, 0.5), cell('codex', 'codex-sol', 7)
  ]
};

const DATA = { now: NOW, from: '2026-11-24T18:00:00.000Z', history: HISTORY, refusals: REFUSALS, spend: SPEND };

function recordCall(calls, name, params, signal) {
  calls.push({ name, params, signal });
  return Promise.resolve({ route: name });
}

const recorder = (calls, name) => recordCall.bind(null, calls, name);

const answer = failure => failure ? Promise.reject(new Error(failure)) : Promise.resolve({ ok: true });

function recordPost(posts, failures, body) {
  posts.push(body);
  if (body.action === 'mark_exhausted' && failures.length === 0) {
    return Promise.resolve({ ok: true, overrides: { state_overrides: [{ ...MARKED, pool: body.pool }] } });
  }
  return answer(failures.shift());
}

function fakeApi(calls, posts, failures) {
  return {
    quotaHistory: recorder(calls, 'quotaHistory'),
    invocations: recorder(calls, 'invocations'),
    breakdown: recorder(calls, 'breakdown'),
    override: recordPost.bind(null, posts, failures)
  };
}

const pusher = list => (...values) => list.push(values);
const CONTEXT_DEFAULTS = { filters: [], pools: POOLS, overrides: OVERRIDES, failures: [] };
const freshLog = () => ({ calls: [], posts: [], dialogs: [], toasts: [], refreshes: [] });

function contextFrom(options, log) {
  return {
    api: fakeApi(log.calls, log.posts, [...options.failures]),
    state: { ...BASE_STATE, filters: options.filters },
    snapshot: snapshotWith(options.pools, options.overrides),
    openDialog: pusher(log.dialogs),
    toast: pusher(log.toasts),
    refresh: pusher(log.refreshes)
  };
}

function fakeContext(options = {}) {
  const log = freshLog();
  return { ctx: contextFrom({ ...CONTEXT_DEFAULTS, ...options }, log), log };
}

const nameOf = call => call.name;
const signalOf = call => call.signal;
const isRoute = name => call => call.name === name;
const paramsOf = (log, name) => log.calls.find(isRoute(name)).params;

function assertClean(markup) {
  assert.equal(typeof markup, 'string');
  assert.doesNotMatch(markup, /NaN|Infinity|undefined|\[object/);
  assert.doesNotMatch(markup, /<img|<script|\sstyle=|\son[a-z]+=/i);
}

const renderPools = options => pools.render(DATA, fakeContext(options).ctx);
const cardOf = (markup, pool) => markup.split('<section class="card pool-card"').find(part => part.includes(`data-pool="${pool}"`)) ?? '';
const windowOf = (card, title) => card.split('<article class="pool-window">').find(part => part.includes(`<h3>${title}</h3>`)) ?? '';
const statsOf = part => [...part.matchAll(/<small>([^<]*)<\/small><strong>([^<]*)<\/strong>/g)].map(match => [match[1], match[2]]);

function fakeField(name, value, extra = {}) {
  return { name, value, dataset: {}, validity: { valid: true }, ...extra };
}

const windowValues = windows => windows.flatMap((window, i) => [[`window-${i}`, window.name], [`scope-${i}`, window.scope_model ?? '']]);

const fieldOf = ([name, value]) => fakeField(name, value);
const formFields = (values, windows) => [...windowValues(windows), ...Object.entries(values)].map(fieldOf);
const isNamed = name => field => field.name === name;
const fieldFinder = fields => name => fields.find(isNamed(name)) ?? null;
const closeDialog = dialog => Object.assign(dialog, { closed: true });
const fakeDialog = () => Object.assign({ closed: false }, { close() { closeDialog(this); } });
const formParts = () => ({ error: { textContent: '', hidden: true }, dialog: fakeDialog(), submit: { disabled: false } });
const partFinder = parts => selector => ({ '[data-error]': parts.error, '[type="submit"]': parts.submit })[selector] ?? null;
const dialogFinder = parts => selector => selector === 'dialog' ? parts.dialog : null;

function fakeForm(pool, values, windows = []) {
  const parts = formParts();
  return {
    ...parts,
    dataset: { pool, windows: String(windows.length) },
    elements: { namedItem: fieldFinder(formFields(values, windows)) },
    querySelector: partFinder(parts),
    closest: dialogFinder(parts)
  };
}

const button = (pool, action) => ({ dataset: { pool, action } });
const settle = () => new Promise(resolve => setImmediate(resolve));

test('the view loads 3 routes and passes the abort signal to each', async () => {
  const { ctx, log } = fakeContext();
  await pools.load(ctx, SIGNAL);
  assert.deepEqual(log.calls.map(nameOf).sort(), ['breakdown', 'invocations', 'quotaHistory']);
  assert.deepEqual([...new Set(log.calls.map(signalOf))], [SIGNAL]);
});

test('the refusal route asks for refused rows and keeps the page filters', async () => {
  const { ctx, log } = fakeContext({ filters: [['pool', 'claude']] });
  await pools.load(ctx, SIGNAL);
  const params = paramsOf(log, 'invocations');
  assert.equal(params.mode, 'rows');
  assert.deepEqual(params.filter, ['pool:claude', 'outcome:refused']);
});

test('the spend route breaks down cost by pool and teammate', async () => {
  const { ctx, log } = fakeContext();
  await pools.load(ctx, SIGNAL);
  assert.equal(paramsOf(log, 'breakdown').by, 'pool,teammate');
});

test('the history route starts at the start of the longest window when that is earlier than the range', async () => {
  const { ctx, log } = fakeContext();
  const data = await pools.load(ctx, SIGNAL);
  const params = paramsOf(log, 'quotaHistory');
  assert.ok(Date.parse(params.from) <= data.now - 10080 * 60000);
  assert.ok(Date.parse(params.from) <= Date.parse(data.from));
});

test('the view shows 1 card per pool', () => {
  const markup = renderPools();
  assertClean(markup);
  assert.equal(markup.split('<section class="card pool-card"').length - 1, 3);
});

const summaryOf = markup => markup.split('<section class="card pool-card"')[0].split('Closest limits')[1] ?? '';
const summaryCells = (summary, pool) =>
  [...(summary.split(`aria-label="Go to pool ${pool}"`)[1] ?? '').split('</tr>')[0].matchAll(/<td[^>]*>(.*?)<\/td>/g)].map(match => match[1]);

test('the summary table has 1 row per pool before the cards', () => {
  const summary = summaryOf(renderPools());
  assert.equal(summary.split('data-action="jump"').length - 1, 3);
  assert.doesNotMatch(renderPools(), /aria-label="Pool states"/);
});

test('a summary row shows the state, the worst window, its pace and its time to reset', () => {
  const cells = summaryCells(summaryOf(renderPools()), 'claude');
  assert.match(cells[0], /state state-tight/);
  assert.deepEqual(cells.slice(1), ['85.0%', '1.43×', '2d 20h']);
});

test('a summary row of a pool without windows shows dashes', () => {
  assert.deepEqual(summaryCells(summaryOf(renderPools()), 'opencode-zen').slice(1), ['—', '—', '—']);
});

const summaryHeads = summary => [...summary.matchAll(/data-sort="pool-summary"[^>]*>([^<]*)</g)].map(match => match[1]);
const NARROW_CSS = readFileSync(new URL('../ui/styles.css', import.meta.url), 'utf8').split('@media (max-width: 540px)')[1] ?? '';

test('the summary table uses short labels and hides Until reset at 540px or less', () => {
  const heads = summaryHeads(summaryOf(renderPools()));
  assert.deepEqual(heads, ['Pool', 'State', 'Worst %', 'Pace', 'Until reset']);
  assert.match(NARROW_CSS, /\[aria-label="pool-summary table"\] :is\(th, td\):nth-child\(5\) \{ display: none \}/);
});

test('each summary row jumps to its own card', () => {
  const markup = renderPools();
  const target = summaryOf(markup).split('aria-label="Go to pool codex"')[0].match(/data-target="([^"]*)"[^>]*$/)[1];
  assert.match(cardOf(markup, 'codex'), new RegExp(`id="${target}" tabindex="-1"`));
});

const recordCard = calls => ({ scrollIntoView: options => calls.push(['scroll', options]), focus: options => calls.push(['focus', options]) });
const docWith = (wanted, card) => ({ getElementById: id => id === wanted ? card : null });

test('the jump action scrolls to the card and focuses it', () => {
  const calls = [];
  pools.actions.jump({ ownerDocument: docWith('pool-card-1', recordCard(calls)), dataset: { target: 'pool-card-1' } });
  assert.deepEqual(calls, [['scroll', { block: 'start' }], ['focus', { preventScroll: true }]]);
});

test('the pool filter keeps only the cards of the selected pools', () => {
  const markup = renderPools({ filters: [['pool', 'codex']] });
  assert.equal(markup.split('<section class="card pool-card"').length - 1, 1);
  assert.ok(cardOf(markup, 'codex'));
});

for (const title of ['5h window', '7d window', '7d · fable window']) {
  test(`the claude card shows the ${title}`, () => assert.ok(windowOf(cardOf(renderPools(), 'claude'), title)));
}

test('a window shows its 4 stats', () => {
  const part = windowOf(cardOf(renderPools(), 'claude'), '5h window');
  assert.deepEqual(statsOf(part), [['Used', '40.0%'], ['Pace', '0.67×'], ['Headroom / hour', '30.00%'], ['Until reset', '2h 0m']]);
});

test('a window with 1 history point draws the actual line and its dot', () => {
  const part = windowOf(cardOf(renderPools(), 'claude'), '5h window');
  assert.match(part, /data-line="actual"/);
  assert.match(part, /Actual · Dec 1 16:00 UTC · 30\.0%/);
});

test('a manual window shows its probe value, the manual badge and the override step', () => {
  const part = windowOf(cardOf(renderPools(), 'claude'), '7d window');
  assert.match(part, /Probe 79\.0%/);
  assert.match(part, /<span class="badge">manual<\/span>/);
  assert.match(part, /data-line="override"/);
  assert.match(part, /Manual override · 79\.0% → 85\.0%/);
});

test('a window with a past reset time shows 0 used and a passed reset', () => {
  const part = windowOf(cardOf(renderPools(), 'codex'), '5h window');
  assert.deepEqual(statsOf(part), [['Used', '0.0%'], ['Pace', '—'], ['Headroom / hour', '100.00%'], ['Until reset', 'Reset passed']]);
});

test('a window legend names the reset time', () => {
  assert.match(windowOf(cardOf(renderPools(), 'claude'), '7d window'), /Resets Dec 4 14:00Z/);
});

test('a keyless pool shows no quota signal and its reason', () => {
  const card = cardOf(renderPools(), 'opencode-zen');
  assert.match(card, /No quota signal · \* public work only/);
  assert.doesNotMatch(card, /pool-window/);
});

test('a forced state shows the state badge and the override banner', () => {
  const card = cardOf(renderPools(), 'codex');
  assert.match(card, /state state-exhausted/);
  assert.match(card, /class="override-banner"/);
  assert.match(card, /Forced exhausted · pinned · set 2026-12-01 17:30 UTC/);
  assert.match(card, /Marked exhausted/);
});

test('a manual window shows a banner with its hold and note', () => {
  const card = cardOf(renderPools(), 'claude');
  assert.match(card, /7d 85\.0% · until next probe · set 2026-12-01 17:00 UTC/);
  assert.match(card, /settings page shows 85%/);
});

test('Clear override is disabled only when the pool has no override', () => {
  const markup = renderPools();
  assert.match(cardOf(markup, 'opencode-zen'), /data-action="clearOverride" data-pool="opencode-zen" disabled/);
  assert.doesNotMatch(cardOf(markup, 'claude'), /data-action="clearOverride" data-pool="claude" disabled/);
});

test('the top teammates are the 5 highest spenders of the pool', () => {
  const card = cardOf(renderPools(), 'claude');
  const names = [...card.matchAll(/data-teammate-drawer="([^"]*)"/g)].map(match => match[1]);
  assert.deepEqual(names, ['sonnet', 'opus', 'c', 'b', 'a']);
  assert.match(card, /sonnet · \$30\.00/);
});

test('the history table joins manual entries and refusals in reverse time order', () => {
  const table = renderPools().split('Override and refusal history')[1];
  const actions = [...table.matchAll(/<td>(Set usage|Mark exhausted|Clear override|Refused)<\/td>/g)].map(match => match[1]);
  assert.deepEqual(actions, ['Refused', 'Mark exhausted', 'Set usage', 'Refused']);
  assert.match(table, /data-filter="pool" data-value="codex"/);
  assert.match(table, /&lt;img src=x&gt;/);
});

test('the history table drops manual entries of an unselected pool', () => {
  const table = renderPools({ filters: [['pool', 'claude']] }).split('Override and refusal history')[1];
  assert.doesNotMatch(table, /Mark exhausted/);
});

const minutesAgo = minutes => new Date(NOW - minutes * 60000).toISOString();
const manyRefusals = count => Array.from({ length: count }, (_, i) => refusal(minutesAgo(i), 'claude'));

function historyOf(refusals, expanded = []) {
  const { ctx } = fakeContext();
  ctx.state = { ...ctx.state, expanded };
  return pools.render({ ...DATA, refusals }, ctx).split('Override and refusal history')[1];
}

const refusedCount = table => table.match(/<td>Refused<\/td>/g).length;

test('a history of more than 30 rows says how many it shows and offers all of them', () => {
  const table = historyOf({ rows: manyRefusals(40), total: 40 });
  assert.match(table, /Showing 30 of 42 rows <button class="text-button" data-expand="quota-history">Show all 42<\/button>/);
});

test('an expanded history shows every row and no note', () => {
  const table = historyOf({ rows: manyRefusals(40), total: 40 }, ['quota-history']);
  assert.equal(refusedCount(table), 40);
  assert.doesNotMatch(table, /Showing|are loaded/);
});

test('a history with more refusals than the server sends says that older ones are not loaded', () => {
  const table = historyOf({ rows: manyRefusals(40), total: 1203 });
  assert.match(table, /Only the newest 40 of 1203 refusals are loaded\./);
});

test('the refusal route asks for as many rows as the server sends', async () => {
  const { ctx, log } = fakeContext();
  await pools.load(ctx, SIGNAL);
  assert.equal(paramsOf(log, 'invocations').limit, 1000);
});

test('every value is escaped', () => {
  const hostile = { [HOSTILE]: { state: HOSTILE, windows: [{ ...window5h, name: HOSTILE, scope_model: HOSTILE }], reason: HOSTILE } };
  assertClean(renderPools({ pools: hostile }));
});

test('Set usage opens a modal with an equal slider and number for each window', () => {
  const { ctx, log } = fakeContext();
  pools.actions.setUsage(button('claude', 'setUsage'), ctx);
  const html = log.dialogs[0][0];
  assertClean(html);
  for (const [index, value] of [[0, 40], [1, 85], [2, 3]]) {
    assert.match(html, new RegExp(`type="range"[^>]*data-pair="${index}"[^>]*value="${value}"`));
    assert.match(html, new RegExp(`type="number"[^>]*name="used-${index}"[^>]*data-pair="${index}"[^>]*value="${value}"`));
  }
  assert.match(html, /maxlength="240"/);
  assert.doesNotMatch(html, /name="window"/);
});

const stepAndValue = markup => [...markup.matchAll(/step="([^"]*)"[^>]* value="([^"]*)"/g)].map(([, step, value]) => [Number(step), Number(value)]);
const isOffStep = ([step, value]) => Math.abs(value / step - Math.round(value / step)) > 1e-9;

test('Set usage fills each percent with a value that its field accepts', () => {
  const windows = [{ ...window5h, used: 0.333 }, { ...window7d, used: 0.0071 }];
  const { ctx, log } = fakeContext({ pools: { claude: { state: 'ok', windows } } });
  pools.actions.setUsage(button('claude', 'setUsage'), ctx);
  const filled = stepAndValue(log.dialogs[0][0]);
  assert.deepEqual(filled.map(([, value]) => value), [33.3, 33.3, 0.7, 0.7]);
  assert.deepEqual(filled.filter(isOffStep), []);
});

test('Set usage on a keyless pool offers a window selector', () => {
  const { ctx, log } = fakeContext();
  pools.actions.setUsage(button('opencode-zen', 'setUsage'), ctx);
  const html = log.dialogs[0][0];
  assert.match(html, /<select name="window"[^>]*>.*value="5h".*value="7d".*value="custom"/s);
  assert.match(html, /name="custom"/);
});

test('Set usage keeps the current hold and note of the pool', () => {
  const { ctx, log } = fakeContext();
  pools.actions.setUsage(button('claude', 'setUsage'), ctx);
  assert.match(log.dialogs[0][0], /<option value="until_probe" selected>/);
  assert.match(log.dialogs[0][0], /settings page shows 85%<\/textarea>/);
});

test('moving a slider sets its number, and a valid number sets its slider', () => {
  const pair = [fakeField('slider-0', '40', { dataset: { pair: '0' } }), fakeField('used-0', '40', { dataset: { pair: '0' } })];
  const form = { querySelectorAll: () => pair };
  pools.actions.sync({ ...pair[0], value: '62.5', form }, {});
  assert.equal(pair[1].value, '62.5');
  pools.actions.sync({ ...pair[1], value: '12', form }, {});
  assert.equal(pair[0].value, '12');
});

test('an invalid number leaves its slider alone', () => {
  const slider = fakeField('slider-0', '40', { dataset: { pair: '0' } });
  const form = { querySelectorAll: () => [slider] };
  pools.actions.sync(fakeField('used-0', '400', { dataset: { pair: '0' }, form, validity: { valid: false } }), {});
  assert.equal(slider.value, '40');
});

const CLAUDE_VALUES = { 'used-0': '25', 'used-1': '90', 'used-2': '3', resets_at: '2026-12-04T14:00', hold: 'pinned', note: 'checked' };
const RESET = '2026-12-04T14:00:00Z';
const CLAUDE_BODY = {
  action: 'set', pool: 'claude', hold: 'pinned', note: 'checked',
  windows: [
    { window: '5h', scope_model: null, used: 0.25, resets_at: RESET },
    { window: '7d', scope_model: null, used: 0.9, resets_at: RESET },
    { window: '7d', scope_model: 'fable', used: 0.03, resets_at: RESET }
  ]
};

async function savedClaude() {
  const { ctx, log } = fakeContext();
  const form = fakeForm('claude', CLAUDE_VALUES, POOLS.claude.windows);
  await pools.actions.save(form, ctx);
  return { form, log };
}

test('Save posts a set body with every window of the pool', async () => {
  const { log } = await savedClaude();
  assert.deepEqual(log.posts, [CLAUDE_BODY]);
});

test('a successful Save closes the modal and shows a toast', async () => {
  const { form, log } = await savedClaude();
  assert.equal(form.dialog.closed, true);
  assert.match(log.toasts[0][0], /claude/);
});

test('Save sends a null reset and a null note when both are blank', async () => {
  const { ctx, log } = fakeContext();
  await pools.actions.save(fakeForm('codex', { 'used-0': '50', resets_at: '', hold: 'until_probe', note: '  ' }, POOLS.codex.windows), ctx);
  assert.deepEqual(log.posts[0], { action: 'set', pool: 'codex', hold: 'until_probe', note: null, windows: [{ window: '5h', scope_model: null, used: 0.5, resets_at: null }] });
});

test('Save on a keyless pool sends the selected window', async () => {
  const { ctx, log } = fakeContext();
  await pools.actions.save(fakeForm('opencode-zen', { window: '7d', custom: '', 'used-0': '12.5', resets_at: '', hold: 'until_probe', note: '' }), ctx);
  assert.deepEqual(log.posts[0].windows, [{ window: '7d', scope_model: null, used: 0.125, resets_at: null }]);
});

test('Save on a keyless pool sends a custom window name', async () => {
  const { ctx, log } = fakeContext();
  await pools.actions.save(fakeForm('opencode-zen', { window: 'custom', custom: ' 90m ', 'used-0': '10', resets_at: '', hold: 'until_probe', note: '' }), ctx);
  assert.equal(log.posts[0].windows[0].window, '90m');
});

test('a refused Save shows the server error inline and keeps the modal open', async () => {
  const { ctx, log } = fakeContext({ failures: ['used must be within 0.0..=1.0'] });
  const form = fakeForm('claude', { 'used-0': '25', 'used-1': '90', 'used-2': '3', resets_at: '', hold: 'pinned', note: 'keep me' }, POOLS.claude.windows);
  await pools.actions.save(form, ctx);
  assert.equal(form.error.textContent, 'used must be within 0.0..=1.0');
  assert.equal(form.error.hidden, false);
  assert.equal(form.dialog.closed, false);
  assert.equal(form.elements.namedItem('note').value, 'keep me');
  assert.equal(log.toasts.length, 0);
});

test('Mark exhausted checks the prior state before replacing it', async () => {
  const { ctx, log } = fakeContext();
  await pools.actions.markExhausted(button('codex', 'markExhausted'), ctx);
  assert.deepEqual(log.posts, [{ action: 'mark_exhausted', pool: 'codex', prior: STATE_OVERRIDE }]);
  assert.equal(typeof log.toasts[0][1].undo, 'function');
});

test('Undo restores only the prior state in one guarded write', async () => {
  const { ctx, log } = fakeContext();
  await pools.actions.markExhausted(button('codex', 'markExhausted'), ctx);
  await log.toasts[0][1].undo();
  assert.deepEqual(log.posts.slice(1), [
    { action: 'undo_state', pool: 'codex', expected: MARKED, prior: STATE_OVERRIDE }
  ]);
});

test('Undo without a prior state clears only the state', async () => {
  const { ctx, log } = fakeContext();
  await pools.actions.markExhausted(button('claude', 'markExhausted'), ctx);
  await log.toasts[0][1].undo();
  assert.deepEqual(log.posts.slice(1), [
    { action: 'undo_state', pool: 'claude', expected: { ...MARKED, pool: 'claude' }, prior: null }
  ]);
});

test('Undo shows the conflict when a newer state prevents it', async () => {
  const { ctx, log } = fakeContext();
  await pools.actions.markExhausted(button('codex', 'markExhausted'), ctx);
  ctx.api.override = () => Promise.reject(new Error('the pool state override has changed'));
  await log.toasts[0][1].undo();
  assert.match(log.toasts.at(-1)[0], /Undo failed: the pool state override has changed/);
});

test('a refused Mark exhausted shows the error in a toast', async () => {
  const { ctx, log } = fakeContext({ failures: ['unknown pool'] });
  await pools.actions.markExhausted(button('codex', 'markExhausted'), ctx);
  assert.match(log.toasts[0][0], /unknown pool/);
  assert.equal(log.toasts[0][1], undefined);
});

test('Clear override posts a clear body for the whole pool', async () => {
  const { ctx, log } = fakeContext();
  await pools.actions.clearOverride(button('claude', 'clearOverride'), ctx);
  assert.deepEqual(log.posts, [{ action: 'clear', pool: 'claude', window: null, scope_model: null }]);
  assert.equal(log.toasts.length, 1);
});

test('an SSE frame reloads the view only when the pools or overrides change', async () => {
  const { ctx, log } = fakeContext();
  await pools.load(ctx, SIGNAL);
  pools.live(ctx);
  assert.equal(log.refreshes.length, 0);
  ctx.snapshot = snapshotWith({ ...POOLS, claude: { ...POOLS.claude, state: 'exhausted' } });
  pools.live(ctx);
  pools.live(ctx);
  assert.equal(log.refreshes.length, 1);
  await settle();
});

const EPOCH_WINDOW = { name: '5h', minutes: 300, scope_model: 'gpt-oss', used: 0, resets_at: '1970-01-01T00:00:00Z' };

test('an epoch reset time shows as unknown, not as a passed reset', () => {
  const card = cardOf(renderPools({ pools: { google: { state: 'ok', windows: [{ ...EPOCH_WINDOW, used: 0.2 }] } } }), 'google');
  assert.doesNotMatch(card, /Reset passed|1970|Jan 1/);
  assert.match(card, /Resets —/);
});

const IDLE_OPUS = { ...EPOCH_WINDOW, name: '7d', minutes: 10080, scope_model: 'opus', resets_at: null };
const GOOGLE = { state: 'ok', windows: [IDLE_OPUS, { ...window5h, scope_model: 'gemini' }, EPOCH_WINDOW, { ...window7d, manual: false, scope_model: 'argon' }] };
const windowTitles = card => [...card.matchAll(/<h3>([^<]*) window<\/h3>/g)].map(match => match[1]);

test('a window with no usage and no reset time folds into 1 note line', () => {
  const card = cardOf(renderPools({ pools: { google: GOOGLE } }), 'google');
  assert.match(card, /<p class="note">No usage and no reset time: 7d · opus, 5h · gpt-oss<\/p>/);
  assert.deepEqual(windowTitles(card), ['7d · argon', '5h · gemini']);
});

test('the active windows of a card are sorted by used, high to low', () => {
  assert.deepEqual(windowTitles(cardOf(renderPools(), 'claude')), ['7d', '5h', '7d · fable']);
});

test('a pool card shows 1 burn legend with line samples, after its windows', () => {
  const card = cardOf(renderPools(), 'claude');
  assert.equal(card.split('class="lineup note burn-legend"').length - 1, 1);
  assert.ok(card.indexOf('burn-legend') > card.lastIndexOf('pool-window'));
  assert.equal(card.split('class="legend-line').length - 1, 4);
  assert.match(card, /legend-line swatch-cooling[^]*?stroke-dasharray="2 3"[^]*?Reset<\/span>/);
});

test('a card with no active window puts the top teammates above the idle note', () => {
  const card = cardOf(renderPools({ pools: { claude: { state: 'ok', windows: [IDLE_OPUS] } } }), 'claude');
  assert.ok(card.indexOf('Top teammates by spend') < card.indexOf('No usage and no reset time'));
  assert.doesNotMatch(card, /burn-legend|pool-window/);
});

test('a card with active windows puts the windows above the top teammates', () => {
  const card = cardOf(renderPools(), 'claude');
  assert.ok(card.indexOf('pool-window') < card.indexOf('Top teammates by spend'));
});

test('a no signal reason is written once', () => {
  const card = cardOf(renderPools({ pools: { local: { state: 'ok', windows: [], reason: 'no signal (no quota endpoint exists)' } } }), 'local');
  assert.match(card, /<p class="note">No quota signal \(no quota endpoint exists\)<\/p>/);
});

test('a window header shows the reset time and not a repeat of the used value', () => {
  const part = windowOf(cardOf(renderPools(), 'claude'), '5h window');
  assert.match(part, /<span class="meta">Resets Dec 1 20:00Z<\/span>/);
  assert.doesNotMatch(part, /Probe/);
});

test('the override dialog has no visible Percent label', () => {
  const { ctx, log } = fakeContext();
  pools.actions.setUsage(button('claude', 'setUsage'), ctx);
  assert.doesNotMatch(log.dialogs[0][0], />Percent</);
  assert.match(log.dialogs[0][0], /aria-label="5h window percent"/);
});

const CUSTOM_WINDOW = { name: '4320m', minutes: 4320, scope_model: null, used: 0.12, resets_at: null, manual: true };

test('a custom window in minutes is named in whole days or hours', () => {
  const card = cardOf(renderPools({ pools: { 'opencode-zen': { state: 'ok', windows: [CUSTOM_WINDOW, { ...CUSTOM_WINDOW, name: '90m', minutes: 90 }, { ...CUSTOM_WINDOW, name: '720m', minutes: 720 }] } } }), 'opencode-zen');
  assert.match(card, /<h3>3d window<\/h3>/);
  assert.match(card, /<h3>12h window<\/h3>/);
  assert.match(card, /<h3>90m window<\/h3>/);
  assert.doesNotMatch(card, /4320m/);
});

test('the pools heading shows the selected range', () => {
  assert.match(renderPools({}).split('<div class="stack">')[0], /<span class="meta">[A-Z][a-z]{2} \d+ – [A-Z][a-z]{2} \d+ · UTC<\/span>/);
});
