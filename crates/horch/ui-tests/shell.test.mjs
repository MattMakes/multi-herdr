import assert from 'node:assert/strict';
import { test } from 'node:test';
import * as state from '../ui/state.js';
import { createApi, connectStream } from '../ui/api.js';
import * as live from '../ui/live.js';
import { Dialogs, helpMarkup } from '../ui/dialogs.js';
import { seed } from './seed.mjs';
import { mkdtempSync, readdirSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const MINUTE = 60000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;
const NOW = Date.parse('2026-12-01T18:00:00Z');
const MIDNIGHT = Date.parse('2026-12-01T00:00:00Z');

const ignore = () => {};
const falseValue = () => false;
const fakeElement = () => ({ dataset: {}, addEventListener: ignore, setAttribute: ignore, removeAttribute: ignore, contains: falseValue });
const shellElement = (elements, id) => elements.get(id) ?? elements.set(id, fakeElement()).get(id);
const shellSelector = (getElementById, selector) => selector.startsWith('#') ? getElementById(selector.slice(1)) : null;

function shellDocument() {
  const getElementById = shellElement.bind(null, new Map());
  return { documentElement: fakeElement(), getElementById, querySelector: shellSelector.bind(null, getElementById), addEventListener: ignore };
}

const SHELL_SNAPSHOT = {
  snapshot: {
    generated_at: '2026-12-01T17:55:00Z', projects: 1,
    live: [{ kind: 'orchestrator', project: 'a' }, { kind: 'orchestrator', project: 'a' }, { kind: 'worker', project: 'a' }]
  }
};
const SHELL_REPLIES = { '/api/snapshot': () => new Response(JSON.stringify(SHELL_SNAPSHOT)) };
const noService = () => new Response('', { status: 503 });
const shellFetch = async path => (SHELL_REPLIES[path] ?? noService)();

function shellWindow(timers, onConnect) {
  return {
    location: { search: '', hash: '', origin: 'http://localhost' },
    localStorage: { getItem: ignore },
    fetch: shellFetch,
    addEventListener: ignore,
    MutationObserver: class { observe() {} },
    EventSource: class { constructor() { onConnect(); } addEventListener() {} },
    setInterval: timers.set.bind(timers)
  };
}

function restoreShellGlobals() {
  delete globalThis.document;
  delete globalThis.window;
}

async function startShell(t) {
  const doc = shellDocument();
  const timers = new FakeTimers();
  const { promise, resolve } = Promise.withResolvers();
  const now = t.mock.method(Date, 'now', () => NOW);
  globalThis.document = doc;
  globalThis.window = shellWindow(timers, resolve);
  t.after(restoreShellGlobals);
  await import('../ui/app.js');
  await promise;
  return { summary: doc.getElementById('summary'), timers, now };
}

test('the masthead clock advances during a quiet stream and displays the live fleet count', async t => {
  const { summary, timers, now } = await startShell(t);
  assert.match(summary.textContent, /18:00Z$/);
  now.mock.mockImplementation(() => NOW + MINUTE);
  timers.fire();
  assert.equal(summary.textContent, '2 fleets · 3 live panes · 18:01Z');
});

const DIALOG = { showModal: ignore, querySelector: () => null, querySelectorAll: () => [] };

const moveTo = (location, url) => Object.assign(location, { search: url.slice(location.pathname.length) }).search;
const pushEntry = ({ location, entries }, data, title, url) => entries.push(moveTo(location, url));
const replaceEntry = ({ location, entries }, data, title, url) => entries.splice(-1, 1, moveTo(location, url));
const shellHistory = page => ({ pushState: pushEntry.bind(null, page), replaceState: replaceEntry.bind(null, page) });

function itself() {
  return this;
}

function clickOn({ handlers }, dataset) {
  handlers.get('click')({ target: { dataset, matches: falseValue, closest: itself } });
}

function goBack({ handlers, location, entries }) {
  entries.pop();
  location.search = entries.at(-1);
  handlers.get('popstate')({});
}

const shellPage = search =>
  ({ handlers: new Map(), entries: [search], location: { pathname: '/', search, hash: '', origin: 'http://localhost' } });

function installShell(t, page, onConnect, fetch = shellFetch) {
  const addEventListener = page.handlers.set.bind(page.handlers);
  const doc = Object.assign(shellDocument(), { addEventListener });
  Object.assign(doc.getElementById('drawer'), DIALOG);
  globalThis.document = doc;
  globalThis.window = { ...shellWindow(new FakeTimers(), onConnect), fetch, location: page.location, history: shellHistory(page), addEventListener };
  t.after(restoreShellGlobals);
  return doc;
}

let shellCount = 0;

async function startShellAt(t, search, { hash = '', fetch } = {}) {
  const page = shellPage(search);
  page.location.hash = hash;
  const { promise, resolve } = Promise.withResolvers();
  const doc = installShell(t, page, resolve, fetch);
  shellCount += 1;
  await import(`../ui/app.js?shell=${shellCount}`);
  await promise;
  return { ...page, doc, click: clickOn.bind(null, page), back: goBack.bind(null, page) };
}

const RUNS_DIVE = '?view=runs&run=run-board&board=map&dive=task%3AT-9';

test('the filter button of the Teammate drawer on Runs opens the Overview with that filter', async t => {
  const { doc, location, click } = await startShellAt(t, RUNS_DIVE);
  click({ teammateDrawer: 'opus' });
  click({ action: 'filterTeammate', teammate: 'opus' });
  assert.equal(location.search, '?filter=teammate%3Aopus');
  assert.equal(doc.getElementById('filters').hidden, false);
});

test('Back after a filter from Runs returns to Runs with its tab and its dive', async t => {
  const { doc, entries, location, click, back } = await startShellAt(t, RUNS_DIVE);
  click({ filter: 'model', value: 'claude-opus-5' });
  assert.deepEqual(entries, [RUNS_DIVE, '?filter=model%3Aclaude-opus-5']);
  back();
  assert.equal(location.search, RUNS_DIVE);
  assert.equal(doc.getElementById('filters').hidden, true);
});

async function shellWithDrawer(t, search, dataset) {
  const shell = await startShellAt(t, search);
  const closed = t.mock.fn();
  shell.click(dataset);
  Object.assign(shell.doc.getElementById('drawer'), { open: true, close: closed });
  return { ...shell, closed };
}

const TASK_LINK = { action: 'open-run', run: 'run-board', task: 'T-9' };

test('a task link in the session drawer closes the drawer and opens the task', async t => {
  const { location, click, closed } = await shellWithDrawer(t, '?view=sessions', { session: 'rec-1' });
  click(TASK_LINK);
  assert.equal(location.search, '?view=runs&run=run-board&dive=task%3AT-9');
  assert.equal(closed.mock.callCount(), 1);
});

test('Back after a task link returns to the sessions', async t => {
  const { entries, location, click, back } = await shellWithDrawer(t, '?view=sessions', { session: 'rec-1' });
  click(TASK_LINK);
  assert.equal(entries.length, 2);
  back();
  assert.equal(location.search, '?view=sessions');
});

test('the teammate drawer opens the page of the teammate in Skill Graph', async t => {
  const { location, click, closed } = await shellWithDrawer(t, RUNS_DIVE, { teammateDrawer: 'opus' });
  click({ action: 'openGraph', teammate: 'opus' });
  assert.equal(location.search, '?view=skill-graph&teammate=opus');
  assert.equal(closed.mock.callCount(), 1);
});

test('the cost of a run opens Explore with only the run filter, the time of the run and no teammate rows', async t => {
  const { location, click } = await startShellAt(t, `${RUNS_DIVE}&filter=pool%3Aclaude`);
  click({ action: 'run-cost', run: 'run-board', from: '2026-11-28T10:00:00Z', to: '2026-12-01T12:00:00Z' });
  const opened = state.decode(location.search);
  assert.equal(opened.view, 'explore');
  assert.deepEqual(opened.filters, [['run', 'run-board']]);
  assert.deepEqual(opened.custom.map(state.iso), ['2026-11-28T10:00:00.000Z', '2026-12-01T12:00:00.000Z']);
  assert.deepEqual([opened.metric, opened.rows, opened.cols, opened.bucket], ['cost', 'run', 'bucket', '1d']);
});

test('a filter set on the Overview replaces its history entry and adds none', async t => {
  const { entries, click } = await startShellAt(t, '');
  click({ filter: 'teammate', value: 'opus' });
  assert.deepEqual(entries, ['?filter=teammate%3Aopus']);
});

const keyReply = (path, status) => path === '/api/unlock' ? new Response('{"token":"t1"}', { status }) : shellFetch(path);

async function recordKeyFetch(calls, status, path, init) {
  calls.push([path, init.body]);
  return keyReply(path, status);
}

const keyFetch = (calls, status) => recordKeyFetch.bind(null, calls, status);
const firstArgument = call => call.arguments[0];

async function startWithKey(t, status) {
  const calls = [];
  const toasts = t.mock.method(Dialogs.prototype, 'toast', ignore);
  const shell = await startShellAt(t, RUNS_DIVE, { hash: '#key=k1', fetch: keyFetch(calls, status) });
  return { ...shell, calls, toasts: () => toasts.mock.calls.map(firstArgument) };
}

test('the page takes the key out of the address and trades it for the token before it loads', async t => {
  const { calls, entries, toasts } = await startWithKey(t, 200);
  assert.deepEqual(calls[0], ['/api/unlock', '{"key":"k1"}']);
  assert.equal(calls[1][0], '/api/snapshot');
  assert.deepEqual(entries, [RUNS_DIVE]);
  assert.deepEqual(toasts(), []);
});

test('a refused key still shows the page and says how to open it for writing', async t => {
  const { doc, toasts } = await startWithKey(t, 403);
  assert.match(doc.getElementById('summary').textContent, /2 fleets/);
  assert.equal(toasts().length, 1);
  assert.match(toasts()[0], /only reads now.*horch telemetry open/);
});

test('a new link that is opened in the same tab gives its key too', async t => {
  const { calls, handlers, location } = await startWithKey(t, 200);
  location.hash = '#key=k2';
  await handlers.get('hashchange')({});
  assert.deepEqual(calls.at(-1), ['/api/unlock', '{"key":"k2"}']);
});

const roundTrip = value => state.decode(state.encode(value));

test('the default state encodes to an empty query', () => {
  assert.equal(state.encode(state.decode('')), '');
});

const FULL_CUSTOM = [Date.parse('2026-11-20T06:00:00Z'), Date.parse('2026-11-22T00:00:00Z')];
const FULL_FILTERS = [['project', '/Users/x/multi-herdr'], ['pool', 'claude'], ['pool', 'codex'], ['hour', '5']];
const FULL_SETTINGS = { stack: 'phase', metric: 'tokens', rows: 'model', cols: 'bucket', bucket: '1h', plot: 'lines' };
const FULL_STATE = { ...state.decode(''), view: 'explore', custom: FULL_CUSTOM, filters: FULL_FILTERS, ...FULL_SETTINGS };

test('a full state survives the URL round trip', () => {
  assert.deepEqual(roundTrip(FULL_STATE), FULL_STATE);
});

test('a value with a comma, a colon and a space survives the round trip', () => {
  const value = { ...state.decode(''), filters: [['plan', 'a,b: c&d=e']] };
  assert.deepEqual(roundTrip(value).filters, [['plan', 'a,b: c&d=e']]);
});

test('a named range is in the URL and a custom range wins over it', () => {
  assert.equal(state.encode({ ...state.decode(''), range: '7d' }), '?range=7d');
  const decoded = state.decode('?range=7d&from=2026-11-01T00:00:00.000Z&to=2026-11-02T00:00:00.000Z');
  assert.deepEqual(decoded.custom, [Date.parse('2026-11-01T00:00:00Z'), Date.parse('2026-11-02T00:00:00Z')]);
});

test('the decoder drops an unknown view, key, range and a reversed custom range', () => {
  const decoded = state.decode('?view=nope&range=99d&filter=secret:x&filter=pool:&filter=nocolon&from=2026-11-02T00:00:00Z&to=2026-11-01T00:00:00Z');
  assert.equal(decoded.view, 'overview');
  assert.equal(decoded.range, '30d');
  assert.deepEqual(decoded.filters, []);
  assert.equal(decoded.custom, null);
});

const viewName = ([, name]) => name;

test('the navigation bar lists every view in order', () => {
  assert.deepEqual(state.VIEWS.map(viewName),['Overview', 'Journal', 'Agents', 'Runs', 'Pools', 'Teammates', 'Sessions', 'Explore', 'System', 'Skill Graph', 'Workflows']);
  assert.equal(state.decode('?view=skill-graph').view, 'skill-graph');
  assert.equal(state.decode('?view=journal').view, 'journal');
});

test('the navigation bar and g w open the Workflows view', () => {
  assert.deepEqual(state.VIEWS.at(-1).slice(0, 2), ['workflows', 'Workflows']);
  assert.equal(state.decode('?view=workflows').view, 'workflows');
  assert.equal(state.shortcut({ key: 'w' }, { pending: true }).view, 'workflows');
});

test('the skill graph mode, teammate and skill survive the URL round trip', () => {
  const value = { ...state.decode(''), view: 'skill-graph', mode: 'skill', teammate: 'rust-developer', skill: 'tdd' };
  assert.equal(state.encode(value), '?view=skill-graph&mode=skill&teammate=rust-developer&skill=tdd');
  assert.deepEqual(roundTrip(value), value);
});

test('the skill graph gap filters survive the URL round trip', () => {
  const value = { ...state.decode('?view=skill-graph&mode=gaps'), severity: 'high', gap: 'stale_graph', q: 'tdd' };
  assert.deepEqual(roundTrip(value), value);
});

test('the decoder drops an unknown skill graph mode and severity', () => {
  const decoded = state.decode('?view=skill-graph&mode=nope&severity=urgent');
  assert.equal(decoded.mode, 'teammate');
  assert.equal(decoded.severity, '');
});

test('the Runs view comes right after Agents in the navigation bar', () => {
  assert.deepEqual(state.VIEWS.slice(2, 4).map(([id]) => id), ['agents', 'runs']);
  assert.equal(state.decode('?view=runs').view, 'runs');
});

const FULL_RUNS_QUERY = '?view=runs&run=run-board&mode=triage&board=map&scope=project&as_of=2026-12-01T10%3A00%3A00Z&lanes=resource&chain=1'
  + '&unfold=crates&unfold=docs&dive=chain%3A0&dive=file%3ACHANGELOG.md&dive=task%3AT-923';
const FULL_RUNS = {
  run: 'run-board', mode: 'triage', board: 'map', scope: 'project', as_of: '2026-12-01T10:00:00Z', lanes: 'resource', chain: true,
  unfold: ['crates', 'docs'], dive: ['chain:0', 'file:CHANGELOG.md', 'task:T-923']
};

test('every Run Board parameter survives the URL round trip and the dive stack keeps its order', () => {
  const decoded = state.decode(FULL_RUNS_QUERY);
  assert.deepEqual(decoded.runs, FULL_RUNS);
  assert.equal(state.encode(decoded), FULL_RUNS_QUERY);
  assert.deepEqual(roundTrip(decoded), decoded);
});

test('the Run Board mode does not collide with the skill graph mode', () => {
  const runs = state.decode('?view=runs&mode=checkin');
  assert.equal(runs.runs.mode, 'checkin');
  assert.equal(runs.mode, 'teammate');
  assert.equal(state.encode(runs), '?view=runs&mode=checkin');
  const graph = state.decode('?view=skill-graph&mode=skill');
  assert.equal(graph.mode, 'skill');
  assert.equal(graph.runs.mode, '');
  assert.equal(state.decode('?view=runs&mode=skill').runs.mode, '');
  assert.equal(state.decode('?view=runs&mode=skill').mode, 'teammate');
});

test('a Run Board parameter outside the Runs view is dropped', () => {
  const decoded = state.decode('?view=agents&run=x&board=map&dive=task:T-1');
  assert.deepEqual(decoded.runs, state.DEFAULTS.runs);
  assert.equal(state.encode(decoded), '?view=agents');
});

test('the decoder drops an unknown board, scope, as of time and dive entry', () => {
  const decoded = state.decode('?view=runs&board=grid&scope=world&as_of=yesterday&chain=yes&dive=nope:1&dive=task:&dive=task:T-2&unfold=');
  assert.deepEqual(decoded.runs, { ...state.DEFAULTS.runs, dive: ['task:T-2'] });
});

test('switching views clears the parameters of the view that is left', () => {
  const graph = state.decode('?view=skill-graph&mode=skill&skill=tdd');
  assert.equal(state.encode(state.setView(graph, 'runs')), '?view=runs');
  const runs = state.decode(FULL_RUNS_QUERY);
  assert.equal(state.encode(state.setView(runs, 'agents')), '?view=agents');
});

test('the lanes parameter keeps worktree and resource, drops any other value and leaves the URL with the Runs view', () => {
  const byWorktree = state.decode('?view=runs&run=a&lanes=worktree');
  assert.equal(state.encode(byWorktree), '?view=runs&run=a&lanes=worktree');
  assert.equal(state.encode(state.setRuns(byWorktree, { lanes: 'resource' })), '?view=runs&run=a&lanes=resource');
  assert.equal(state.decode('?view=runs&lanes=pane').runs.lanes, '');
  assert.equal(state.encode(state.setView(state.setView(byWorktree, 'agents'), 'runs')), '?view=runs');
});

test('setRuns changes only valid Run Board parameters', () => {
  const base = state.decode('?view=runs&run=a');
  assert.deepEqual(state.setRuns(base, { mode: 'plan', board: 'grid' }).runs, { ...state.DEFAULTS.runs, run: 'a', mode: 'plan' });
});

test('pushDive and popDive move 1 level of the dive stack', () => {
  const base = state.decode('?view=runs&run=a&dive=chain:0');
  const pushed = state.pushDive(base, 'task:T-9');
  assert.deepEqual(pushed.runs.dive, ['chain:0', 'task:T-9']);
  assert.deepEqual(state.popDive(pushed).runs.dive, ['chain:0']);
  assert.equal(state.pushDive(base, 'bogus'), base);
});

test('openRun switches to the Runs view with the run, the mode and the dive', () => {
  const opened = state.openRun(state.decode('?view=agents&filter=pool:claude'), { run: 'run-board', mode: 'checkin', dive: ['task:T-3'] });
  assert.equal(state.encode(opened), '?view=runs&filter=pool%3Aclaude&run=run-board&mode=checkin&dive=task%3AT-3');
});

const memoryStorage = (entries = {}) => ({
  entries,
  getItem: key => entries[key] ?? null,
  setItem: (key, value) => { entries[key] = value; }
});

test('the Verdict or Map choice comes from the URL first, then from storage, else Verdict', () => {
  assert.equal(state.boardChoice('', memoryStorage()), 'verdict');
  assert.equal(state.boardChoice('', memoryStorage({ 'horch.telemetry.runBoard.view': 'map' })), 'map');
  assert.equal(state.boardChoice('', memoryStorage({ 'horch.telemetry.runBoard.view': 'grid' })), 'verdict');
  assert.equal(state.boardChoice('verdict', memoryStorage({ 'horch.telemetry.runBoard.view': 'map' })), 'verdict');
});

test('rememberBoard stores only a valid choice', () => {
  const storage = memoryStorage();
  state.rememberBoard(storage, 'map');
  state.rememberBoard(storage, 'grid');
  assert.deepEqual(storage.entries, { 'horch.telemetry.runBoard.view': 'map' });
});

test('the decoder drops a repeated pair', () => {
  assert.deepEqual(state.decode('?filter=pool:claude&filter=pool:claude').filters, [['pool', 'claude']]);
});

test('each named range ends now and starts at its UTC boundary', () => {
  const start = range => state.timeWindow({ ...state.decode(''), range }, NOW)[0];
  assert.equal(start('5h'), NOW - 5 * HOUR);
  assert.equal(start('today'), MIDNIGHT);
  assert.equal(start('7d'), MIDNIGHT - 6 * DAY);
  assert.equal(start('30d'), MIDNIGHT - 29 * DAY);
  assert.equal(state.timeWindow(state.decode(''), NOW)[1], NOW);
});

test('setFilter replaces every value of the key and an empty value removes it', () => {
  const base = { ...state.decode(''), filters: [['pool', 'claude'], ['pool', 'codex'], ['model', 'x']] };
  assert.deepEqual(state.setFilter(base, 'pool', 'google').filters, [['model', 'x'], ['pool', 'google']]);
  assert.deepEqual(state.setFilter(base, 'pool', '').filters, [['model', 'x']]);
  assert.deepEqual(base.filters.length, 3);
});

test('setFilter ignores an unknown key', () => {
  const base = state.decode('');
  assert.equal(state.setFilter(base, 'secret', 'x'), base);
});

test('removeFilter removes 1 pair and clearNewest removes the newest filter, then the brush range', () => {
  const base = { ...state.decode(''), custom: [1, 2 * HOUR], filters: [['pool', 'claude'], ['pool', 'codex'], ['model', 'x']] };
  assert.deepEqual(state.removeFilter(base, 'pool', 'codex').filters, [['pool', 'claude'], ['model', 'x']]);
  const first = state.clearNewest(base);
  assert.deepEqual(first.filters, [['pool', 'claude'], ['pool', 'codex']]);
  const cleared = state.clearNewest(state.clearNewest(first));
  assert.deepEqual(cleared.filters, []);
  assert.deepEqual(cleared.custom, [1, 2 * HOUR]);
  assert.equal(state.clearNewest(cleared).custom, null);
});

test('removeFilter with the time key clears the brush range', () => {
  assert.equal(state.removeFilter({ ...state.decode(''), custom: [1, 2] }, 'time').custom, null);
});

test('setRange leaves the brush selection and setView changes only the view', () => {
  const base = { ...state.decode(''), custom: [1, 2] };
  assert.deepEqual([state.setRange(base, '7d').range, state.setRange(base, '7d').custom], ['7d', null]);
  assert.equal(state.setRange(base, 'bogus'), base);
  assert.equal(state.setView(base, 'pools').view, 'pools');
  assert.equal(state.setView(base, 'nope'), base);
});

test('the API filter keeps only the keys that the route accepts and encodes each value', () => {
  const filters = [['outcome', 'refused'], ['project', '/a,b:c'], ['teammate', 'opus']];
  assert.deepEqual(state.apiFilter(filters, state.EVENT_KEYS), ['project:%2Fa%2Cb%3Ac', 'teammate:opus']);
  assert.deepEqual(state.apiFilter(filters, state.INVOCATION_KEYS), ['outcome:refused', 'project:%2Fa%2Cb%3Ac', 'teammate:opus']);
});

test('eventQuery and invocationQuery carry the window as RFC 3339', () => {
  const value = { ...state.decode(''), range: 'today', filters: [['outcome', 'spawned']] };
  assert.deepEqual(state.eventQuery(value, NOW), { from: '2026-12-01T00:00:00.000Z', to: '2026-12-01T18:00:00.000Z', filter: [] });
  assert.deepEqual(state.invocationQuery(value, NOW).filter, ['outcome:spawned']);
});

test('the brush domain covers 35 UTC days and ends now', () => {
  assert.deepEqual(state.brushDomain(NOW), { from: MIDNIGHT - 34 * DAY, to: NOW });
});

test('a brush drag is clamped to the domain and ordered', () => {
  const domain = state.brushDomain(NOW);
  assert.deepEqual(state.brushSelect(NOW + DAY, NOW - DAY, domain), [NOW - DAY, NOW]);
  assert.deepEqual(state.brushSelect(0, domain.from + HOUR, domain), [domain.from, domain.from + HOUR]);
});

test('a brush drag shorter than 15 minutes selects nothing', () => {
  const domain = state.brushDomain(NOW);
  assert.equal(state.brushSelect(NOW - 14 * MINUTE, NOW, domain), null);
  assert.deepEqual(state.brushSelect(NOW - 15 * MINUTE, NOW, domain), [NOW - 15 * MINUTE, NOW]);
});

const DOMAIN = state.brushDomain(NOW);
const SHIFT_CASES = [
  ['an arrow key shifts the window by 1 day', [NOW - 3 * DAY, NOW - 2 * DAY], 1, [NOW - 2 * DAY, NOW - DAY]],
  ['a shift right stops at the end of the domain', [NOW - 2 * DAY, NOW - HOUR], 1, [NOW - 2 * DAY + HOUR, NOW]],
  ['a shift left stops at the start of the domain', [DOMAIN.from + HOUR, DOMAIN.from + DAY], -1, [DOMAIN.from, DOMAIN.from + DAY - HOUR]]
];

for (const [name, window, direction, expected] of SHIFT_CASES) {
  test(name, () => assert.deepEqual(state.brushShift(window, direction, DOMAIN), expected));
}

const IDLE = { typing: false, dialog: null, pending: false };
const key = (name, extra = {}) => ({ key: name, shiftKey: false, ctrlKey: false, metaKey: false, altKey: false, ...extra });

test('g then a letter switches the view', () => {
  const first = state.shortcut(key('g'), IDLE);
  assert.deepEqual(first, { action: null, pending: true });
  const cases = { o: 'overview', a: 'agents', r: 'runs', p: 'pools', t: 'teammates', s: 'sessions', e: 'explore', y: 'system' };
  for (const [letter, view] of Object.entries(cases)) {
    assert.deepEqual(state.shortcut(key(letter), { ...IDLE, pending: true }), { action: 'view', view, pending: false });
  }
  assert.deepEqual(state.shortcut(key('S', { shiftKey: true }), { ...IDLE, pending: true }), { action: 'view', view: 'system', pending: false });
  assert.deepEqual(state.shortcut(key('x'), { ...IDLE, pending: true }), { action: null, pending: false });
});

test('the Shift key down between g and S keeps the pending view switch', () => {
  assert.deepEqual(state.shortcut(key('Shift', { shiftKey: true }), { ...IDLE, pending: true }), { action: null, pending: true });
});

test('a modifier key alone does not start a pending view switch', () => {
  assert.deepEqual(state.shortcut(key('Shift', { shiftKey: true }), IDLE), { action: null, pending: false });
});

test('a letter without g does not switch the view', () => {
  assert.deepEqual(state.shortcut(key('o'), IDLE), { action: null, pending: false });
});

test('slash, r and question mark have their actions', () => {
  assert.equal(state.shortcut(key('/'), IDLE).action, 'focus-filters');
  assert.equal(state.shortcut(key('r'), IDLE).action, 'refresh');
  assert.equal(state.shortcut(key('?', { shiftKey: true }), IDLE).action, 'help');
});

const TYPING = { ...IDLE, typing: true };
const IN_DRAWER = { ...IDLE, dialog: 'drawer' };

for (const name of ['/', 'r', 'g', '?']) {
  test(`${name} does not fire while the user types`, () => assert.equal(state.shortcut(key(name), TYPING).action, null));
  test(`${name} does not fire while a dialog is open`, () => assert.equal(state.shortcut(key(name), IN_DRAWER).action, null));
}

test('g does not start a pending view switch while the user types', () => {
  assert.equal(state.shortcut(key('g'), TYPING).pending, false);
});

test('question mark closes the open help modal', () => {
  assert.equal(state.shortcut(key('?'), { ...IDLE, dialog: 'help' }).action, 'help');
});

for (const modifier of ['ctrlKey', 'metaKey', 'altKey']) {
  test(`a key with ${modifier} is never a shortcut`, () => assert.equal(state.shortcut(key('r', { [modifier]: true }), IDLE).action, null));
}

test('Escape closes a dialog first, then clears the newest filter', () => {
  assert.equal(state.shortcut(key('Escape'), { ...IDLE, dialog: 'drawer' }).action, 'close');
  assert.equal(state.shortcut(key('Escape'), IDLE).action, 'clear-newest');
  assert.equal(state.shortcut(key('Escape'), { ...IDLE, typing: true }).action, null);
});

test('Escape pops 1 deep dive level before it clears a filter', () => {
  assert.equal(state.shortcut(key('Escape'), { ...IDLE, dive: true }).action, 'pop-dive');
  assert.equal(state.shortcut(key('Escape'), { ...IDLE, dive: true, dialog: 'drawer' }).action, 'close');
});

const RUN_SIGNAL = new AbortController().signal;

async function runRouteCalls() {
  const { calls, fetch } = fakeFetch(() => response(200, '{}'));
  const api = createApi({ fetch, token: 't' });
  await api.runsList({ project: '/a b' }, RUN_SIGNAL);
  await api.runBoard('run/x', { scope: 'project', as_of: '2026-12-01T10:00:00Z' }, RUN_SIGNAL);
  await api.runTask('run-x', 'T-9', RUN_SIGNAL);
  await api.runResource('run-x', { path: 'docs/a b.md', scope: 'run' }, RUN_SIGNAL);
  await api.runChain('run-x', 'longest', RUN_SIGNAL);
  await api.runFile('run-x', { path: 'ai_docs/t.md', task: 'T-9' }, RUN_SIGNAL);
  return calls;
}

const isPlainGet = call => call.init.signal === RUN_SIGNAL && call.init.method === 'GET';

test('each Run Board GET route has its path, its query and its abort signal', async () => {
  const calls = await runRouteCalls();
  assert.deepEqual(calls.map(callUrl), [
    '/api/runs?project=%2Fa+b',
    '/api/runs/run%2Fx/board?scope=project&as_of=2026-12-01T10%3A00%3A00Z',
    '/api/runs/run-x/tasks/T-9',
    '/api/runs/run-x/resource?path=docs%2Fa+b.md&scope=run',
    '/api/runs/run-x/chains/longest',
    '/api/runs/run-x/file?path=ai_docs%2Ft.md&task=T-9'
  ]);
  assert.ok(calls.every(isPlainGet));
});

class FakeFetch {
  constructor(reply) {
    this.calls = [];
    this.reply = reply;
    this.fetch = this.request.bind(this);
  }

  async request(url, init = {}) {
    this.calls.push({ url, init });
    return this.reply(url, init);
  }
}

const fakeFetch = reply => new FakeFetch(reply);
const response = (status, body) => ({ ok: status < 400, status, statusText: 'Status', text: async () => body });
const apiReplying = (status, body) => createApi({ fetch: fakeFetch(() => response(status, body)).fetch, token: 't' });

test('a GET carries the query and the abort signal', async () => {
  const { calls, fetch } = fakeFetch(() => response(200, '{"rows":[]}'));
  const api = createApi({ fetch, token: 't' });
  const signal = new AbortController().signal;
  assert.deepEqual(await api.sessions({ q: 'a b', limit: 5, filter: ['pool:claude', 'pool:codex'], skip: undefined, none: null, empty: '' }, signal), { rows: [] });
  assert.equal(calls[0].url, '/api/sessions?q=a+b&limit=5&filter=pool%3Aclaude&filter=pool%3Acodex');
  assert.equal(calls[0].init.signal, signal);
  assert.equal(calls[0].init.method, 'GET');
});

test('each GET route has its path', async () => {
  const { calls, fetch } = fakeFetch(() => response(200, '{}'));
  const api = createApi({ fetch, token: 't' });
  await api.snapshot();
  await api.series({ metric: 'cost' });
  await api.breakdown({ by: 'teammate' });
  await api.invocations({ mode: 'rows' });
  await api.session('a/b c');
  await api.quotaHistory({ pool: 'claude' });
  await api.journal({ date: '2026-12-12' });
  assert.deepEqual(calls.map(call => call.url), [
    '/api/snapshot', '/api/series?metric=cost', '/api/breakdown?by=teammate', '/api/invocations?mode=rows',
    '/api/session/a%2Fb%20c', '/api/quota/history?pool=claude', '/api/journal?date=2026-12-12'
  ]);
});

const GRAPH_RANGE = { from: '2026-11-30T00:00:00.000Z', to: '2026-12-01T00:00:00.000Z' };
const GRAPH_QUERY = 'from=2026-11-30T00%3A00%3A00.000Z&to=2026-12-01T00%3A00%3A00.000Z';
const GRAPH_SIGNAL = new AbortController().signal;
const callUrl = call => call.url;
const callSignal = call => call.init.signal;

async function graphCalls() {
  const fake = fakeFetch(() => response(200, '{}'));
  const api = createApi({ fetch: fake.fetch, token: 't' });
  await api.graphSummary(GRAPH_RANGE, GRAPH_SIGNAL);
  await api.graphTeammate('rust/dev x', GRAPH_RANGE, GRAPH_SIGNAL);
  await api.graphSkill('web-platform-guides', GRAPH_RANGE, GRAPH_SIGNAL);
  await api.graphGaps(GRAPH_RANGE, GRAPH_SIGNAL);
  return fake.calls;
}

test('each skill graph route has its path and forwards the time range', async () => {
  assert.deepEqual((await graphCalls()).map(callUrl), [
    `/api/skill-graph/summary?${GRAPH_QUERY}`, `/api/skill-graph/teammate/rust%2Fdev%20x?${GRAPH_QUERY}`,
    `/api/skill-graph/skill/web-platform-guides?${GRAPH_QUERY}`, `/api/skill-graph/gaps?${GRAPH_QUERY}`
  ]);
});

test('each skill graph route passes the abort signal', async () => {
  assert.deepEqual([...new Set((await graphCalls()).map(callSignal))], [GRAPH_SIGNAL]);
});

const postApi = fake => createApi({ fetch: fake.fetch, token: 'abc' });
const okFetch = () => fakeFetch(() => response(200, '{"ok":true}'));
const sent = call => ({ url: call.url, method: call.init.method, headers: call.init.headers, body: JSON.parse(call.init.body) });
const JSON_HEADERS = { 'Content-Type': 'application/json', 'X-Horch-Token': 'abc' };

test('a POST to the override route sends the token and JSON', async () => {
  const fake = okFetch();
  await postApi(fake).override({ action: 'clear', pool: 'claude' });
  assert.deepEqual(sent(fake.calls[0]), { url: '/api/quota/override', method: 'POST', headers: JSON_HEADERS, body: { action: 'clear', pool: 'claude' } });
});

test('a POST to the refresh route sends the token', async () => {
  const fake = okFetch();
  await postApi(fake).refresh();
  assert.deepEqual(sent(fake.calls[0]), { url: '/api/refresh', method: 'POST', headers: JSON_HEADERS, body: {} });
});

test('an error response throws the JSON error text and the status', () =>
  assert.rejects(apiReplying(400, '{"error":"used must be in 0..=1"}').override({}), { message: 'used must be in 0..=1', status: 400 }));

test('an error response without JSON throws the status line', () =>
  assert.rejects(apiReplying(502, '<html>').snapshot(), { message: 'HTTP 502 Status', status: 502 }));

class FakeSource {
  static made = [];
  constructor(url) {
    this.url = url;
    this.listeners = {};
    this.closed = false;
    FakeSource.made.push(this);
  }
  addEventListener(type, listener) {
    this.listeners[type] = listener;
  }
  emit(type, event = {}) {
    this.listeners[type]?.(event);
  }
  close() {
    this.closed = true;
  }
}

class FakeTimers {
  constructor() {
    this.pending = [];
  }

  set(run, delay) {
    return this.pending.push({ run, delay });
  }

  clear() {
    this.pending.splice(0);
  }

  fire() {
    this.pending.shift().run();
  }
}

function stream() {
  FakeSource.made = [];
  const timers = new FakeTimers();
  const statuses = [];
  const snapshots = [];
  const handle = connectStream({
    EventSource: FakeSource,
    timers,
    onStatus: value => statuses.push(value),
    onSnapshot: value => snapshots.push(value)
  });
  return { timers, statuses, snapshots, handle };
}

test('the stream opens /api/stream, reports live and passes each snapshot frame', () => {
  const { statuses, snapshots } = stream();
  const [source] = FakeSource.made;
  assert.equal(source.url, '/api/stream');
  source.emit('open');
  source.emit('snapshot', { data: '{"snapshot":{"schema":1}}' });
  assert.deepEqual(statuses, ['reconnecting', 'live']);
  assert.deepEqual(snapshots, [{ snapshot: { schema: 1 } }]);
});

function failAndRetry(timers) {
  const source = FakeSource.made.at(-1);
  source.emit('error');
  const result = { closed: source.closed, delay: timers.pending[0].delay };
  timers.fire();
  return result;
}

const retry = timers => () => failAndRetry(timers);

function failFiveTimes() {
  const run = stream();
  FakeSource.made[0].emit('open');
  return { ...run, results: Array.from({ length: 5 }, retry(run.timers)) };
}

const delayOf = result => result.delay;
const closedOf = result => result.closed;

test('an error closes the source and reconnects with a longer delay each time', () => {
  const { results } = failFiveTimes();
  assert.deepEqual(results.map(closedOf), [true, true, true, true, true]);
  assert.deepEqual(results.map(delayOf), [1000, 2000, 5000, 10000, 30000]);
});

test('each reconnect opens a new source and the status turns disconnected after 3 failures', () => {
  const { statuses } = failFiveTimes();
  assert.equal(FakeSource.made.length, 6);
  assert.deepEqual(statuses, ['reconnecting', 'live', 'reconnecting', 'reconnecting', 'reconnecting', 'disconnected', 'disconnected']);
});

test('an open after errors resets the delay and reports live', () => {
  const { timers, statuses } = stream();
  FakeSource.made[0].emit('error');
  timers.fire();
  FakeSource.made[1].emit('open');
  FakeSource.made[1].emit('error');
  assert.equal(timers.pending[0].delay, 1000);
  assert.deepEqual(statuses.slice(-2), ['live', 'reconnecting']);
});

test('close stops the source and the pending reconnect', () => {
  const { timers, handle } = stream();
  FakeSource.made[0].emit('error');
  handle.close();
  assert.equal(timers.pending.length, 0);
  assert.equal(FakeSource.made.length, 1);
  assert.equal(FakeSource.made[0].closed, true);
});

const LIVE_ROW = {
  record_id: 'r-1', role: 'opus-1', teammate: 'opus', via: null, agent: 'claude', model: 'claude-opus-5', kind: 'worker',
  phase: 'implementation', plan: 'p', run: 'telemetry-ui', project: '/Users/x/multi-herdr', pool: 'claude', pool_state: 'tight',
  tokens: { input: 1000, cache_write_5m: 200, cache_write_1h: 300, cache_read: 90000, output: 400, reasoning: 50 },
  cost_usd: 1.5, unpriced_events: 0, rate_tokens_per_min: 2300.4, rate_usd_per_hour: 2, idle: false, status: 'working', task_head: 'x'
};

test('the live plan has 1 entry for each live field of each row', () => {
  const plan = live.livePlan([LIVE_ROW, { ...LIVE_ROW, record_id: 'r-2', unpriced_events: 2 }]);
  assert.deepEqual(plan.slice(0, 5), [
    { id: 'r-1', field: 'fresh', text: '1,500' },
    { id: 'r-1', field: 'cache_read', text: '90,000' },
    { id: 'r-1', field: 'output', text: '400' },
    { id: 'r-1', field: 'cost', text: '$1.50' },
    { id: 'r-1', field: 'tpm', text: '2,300' }
  ]);
  assert.deepEqual(plan[8], { id: 'r-2', field: 'cost', text: '$1.50*' });
});

class FakeNode {
  constructor(id, field, text) {
    this.dataset = { live: id, field };
    this.textContent = text;
  }
}

const selectLive = nodes => selector => selector === '[data-live]' ? nodes : [];
const fakeRoot = nodes => ({ querySelectorAll: selectLive(nodes) });

test('applyPlan writes only the cells whose text changed', () => {
  const nodes = [new FakeNode('r-1', 'cost', '$1.00'), new FakeNode('r-1', 'output', '400'), new FakeNode('other', 'cost', 'x')];
  const changed = live.applyPlan(fakeRoot(nodes), [{ id: 'r-1', field: 'cost', text: '$1.50' }, { id: 'r-1', field: 'output', text: '400' }]);
  assert.equal(changed, 1);
  assert.deepEqual(nodes.map(node => node.textContent), ['$1.50', '400', 'x']);
});

test('sameRows tells a new or a removed pane from a metric change', () => {
  const nodes = [new FakeNode('r-1', 'cost', ''), new FakeNode('r-1', 'tpm', ''), new FakeNode('r-2', 'cost', '')];
  const root = fakeRoot(nodes);
  assert.equal(live.sameRows(root, [{ record_id: 'r-2' }, { record_id: 'r-1' }]), true);
  assert.equal(live.sameRows(root, [{ record_id: 'r-1' }]), false);
  assert.equal(live.sameRows(root, [{ record_id: 'r-1' }, { record_id: 'r-2' }, { record_id: 'r-3' }]), false);
});

test('the live table marks each live cell with the record id and field', () => {
  const markup = live.liveTable([LIVE_ROW], { projects: ['/Users/x/multi-herdr'], roster: ['opus'] });
  for (const field of live.LIVE_FIELDS) assert.match(markup, new RegExp(`data-live="r-1" data-field="${field}"`));
  assert.match(markup, /data-session="r-1"/);
  assert.match(markup, /claude:tight/);
  assert.doesNotMatch(markup, /\sstyle=|undefined|NaN/);
});

test('the live table clips the run and the project and keeps the full value in the tooltip', () => {
  const markup = live.liveTable([LIVE_ROW], { projects: ['/Users/x/multi-herdr'], roster: ['opus'] });
  assert.match(markup, /<span class="clip clip-wide" data-tip="Run telemetry-ui · plan p">telemetry-ui<\/span>/);
  assert.match(markup, /<span class="clip clip-wide" data-tip="multi-herdr">multi-herdr<\/span>/);
});

test('the help dialog groups the shortcuts and draws 1 key cap for each key', () => {
  const markup = helpMarkup();
  assert.match(markup, /<h3>Views<\/h3>[\s\S]*<h3>Actions<\/h3>/);
  assert.match(markup, /<dt><kbd>g<\/kbd> <kbd>y<\/kbd><\/dt><dd>System \(also g Shift\+S\)<\/dd>/);
  assert.doesNotMatch(markup, /<kbd>[^<]* or [^<]*<\/kbd>/);
});

const helpViewKeys = () => [...helpMarkup().matchAll(/<kbd>g<\/kbd> <kbd>(\w)<\/kbd>/g)].map(match => match[1]);
const viewOfKey = letter => state.shortcut(key(letter), { ...IDLE, pending: true }).view;
const viewIds = () => state.VIEWS.map(([id]) => id);

test('the help names a working key for every view of the navigation bar', () => {
  assert.deepEqual(helpViewKeys().map(viewOfKey), viewIds());
});

test('the help says that Escape goes back 1 level of a deep dive', () => {
  assert.match(helpMarkup(), /<kbd>Esc<\/kbd><\/dt><dd>[^<]*go back 1 level of a deep dive/);
});

test('the live table escapes server text', () => {
  const markup = live.liveTable([{ ...LIVE_ROW, role: '<script>x</script>', via: '<b>' }], {});
  assert.doesNotMatch(markup, /<script>|<b>/);
  assert.match(markup, /&lt;script&gt;/);
});

test('the live filter keeps a row that matches 1 value of each key and ignores keys the row lacks', () => {
  assert.equal(live.matchesFilters(LIVE_ROW, [['pool', 'codex'], ['pool', 'claude'], ['outcome', 'refused']]), true);
  assert.equal(live.matchesFilters(LIVE_ROW, [['pool', 'claude'], ['model', 'other']]), false);
  assert.equal(live.matchesFilters({ ...LIVE_ROW, plan: null }, [['plan', 'p']]), false);
});

test('clearNewest returns the same state when nothing is set', () => {
  const base = state.decode('');
  assert.equal(state.clearNewest(base), base);
});

const seedDir = () => mkdtempSync(join(tmpdir(), 'horch-seed-'));
const readLines = path => readFileSync(path, 'utf8').trim().split('\n').map(line => JSON.parse(line));
const telemetryFiles = (dir, prefix) => readdirSync(join(dir, 'telemetry')).filter(name => name.startsWith(prefix));

test('the seed writes 35 days of events relative to now', () => {
  const dir = seedDir();
  seed(dir, NOW);
  const days = telemetryFiles(dir, 'events-');
  assert.equal(days.length, 35);
  assert.ok(days.includes('events-2026-12-01.jsonl'));
  assert.ok(days.includes('events-2026-10-28.jsonl'));
  rmSync(dir, { recursive: true });
});

const readTelemetry = dir => name => readLines(join(dir, 'telemetry', name));
const readInvocations = dir => telemetryFiles(dir, 'invocations-2').flatMap(readTelemetry(dir));
const readRecords = dir => JSON.parse(readFileSync(join(dir, 'seed-workspace.json'), 'utf8'));
const outcomeOf = row => row.outcome;
const hasRecord = row => Boolean(row.record_id);
const isWorking = record => record.status === 'working';

test('the seed writes invocations with all 4 outcomes and records for each launch', () => {
  const dir = seedDir();
  seed(dir, NOW);
  const rows = readInvocations(dir);
  const records = readRecords(dir);
  assert.deepEqual([...new Set(rows.map(outcomeOf))].sort(), ['launch_failed', 'refused', 'spawned', 'substituted']);
  assert.equal(records.length, rows.filter(hasRecord).length);
  assert.ok(records.some(isWorking));
  rmSync(dir, { recursive: true });
});

test('the seed writes quota, quota history and overrides', () => {
  const dir = seedDir();
  seed(dir, NOW);
  const quota = JSON.parse(readFileSync(join(dir, 'telemetry', 'quota.json'), 'utf8'));
  assert.deepEqual(Object.keys(quota.pools).sort(), ['claude', 'codex', 'google', 'local', 'opencode-zen']);
  assert.ok(readLines(join(dir, 'telemetry', 'quota-history-2026-12.jsonl')).some(entry => entry.source === 'manual'));
  assert.equal(JSON.parse(readFileSync(join(dir, 'telemetry', 'quota-overrides.json'), 'utf8')).overrides.length, 1);
  rmSync(dir, { recursive: true });
});

test('the seed refuses a directory that is not empty', () => {
  const dir = seedDir();
  seed(dir, NOW);
  assert.throws(() => seed(dir, NOW), /is not empty/);
  rmSync(dir, { recursive: true });
});

const tokenOf = call => call.init.headers?.['X-Horch-Token'];
const ONLY_READS = { message: "this page only reads now. Run 'horch telemetry open' to open it for writing", status: 403 };
const unlockReply = url => url === '/api/unlock' ? response(200, '{"token":"fresh"}') : response(200, '{"ok":true}');

test('a key gives the token that the next POST sends', async () => {
  const fake = fakeFetch(unlockReply);
  const api = createApi({ fetch: fake.fetch });
  await api.unlock('k1');
  assert.deepEqual(await api.refresh(), { ok: true });
  assert.deepEqual(fake.calls.map(callUrl), ['/api/unlock', '/api/refresh']);
  assert.equal(fake.calls[0].init.body, '{"key":"k1"}');
  assert.equal(tokenOf(fake.calls[1]), 'fresh');
});

test('a POST from a page with no token sends nothing and names the command', async () => {
  const fake = okFetch();
  await assert.rejects(createApi({ fetch: fake.fetch }).override({}), ONLY_READS);
  assert.deepEqual(fake.calls, []);
});

const forbidden = () => response(403, '{"error":"forbidden"}');

test('a POST with the token of an old collector names the command', async () => {
  const fake = fakeFetch(forbidden);
  await assert.rejects(createApi({ fetch: fake.fetch, token: 'old' }).refresh(), ONLY_READS);
  assert.equal(fake.calls.length, 1);
});

test('a refused key leaves the page with no token', async () => {
  const fake = fakeFetch(() => response(403, '{"error":"the key is wrong or was used before"}'));
  const api = createApi({ fetch: fake.fetch });
  await assert.rejects(api.unlock('k1'), { status: 403 });
  await assert.rejects(api.refresh(), ONLY_READS);
  assert.equal(fake.calls.length, 1);
});

const HEADLINE = { text: '62 % done by work time (11/18 tasks) · 7 tasks left, about 9 worker-hours', done: 11, total: 18 };
const STAGES = { current: 'build', stages: [{ name: 'brief', state: 'done' }, { name: 'build', state: 'current' }], is_pre_build: false };
const listRun = (slug, status, extra = {}) => ({ run_id: slug, slug, title: null, status, branch: `fleet/${slug}`, started_at: '2026-12-01T10:00:00Z', ended_at: null, headline: null, stage_line: null, ...extra });
const RUN_LIST = {
  default_run: 'alpha', default_mode: 'checkin',
  workspaces: [
    { workspace_id: 'w1', label: 'multi-herdr', orchestrator: { role: 'orchestrator', record_id: 'r1' }, workspace_total_headline: { text: 'workspace total text', done: 3, total: 9 },
      runs: [listRun('alpha', 'active', { headline: HEADLINE, stage_line: STAGES }), listRun('beta', 'active'), listRun('old', 'done')] },
    { workspace_id: null, label: '(no workspace)', orchestrator: null, workspace_total_headline: null, runs: [listRun('solo-x', 'done')] }
  ],
  pre_run_ideas: [{ slug: 'next-idea', plan_dir: 'ai_docs/plans/next-idea', stage_line: { current: 'spec', stages: [{ name: 'brief', state: 'done' }, { name: 'spec', state: 'current' }] }, estimate: 'not estimated' }]
};
const CLOSED_LIST = { default_run: 'old', default_mode: 'plan', workspaces: [{ workspace_id: 'w1', label: 'multi-herdr', orchestrator: null, workspace_total_headline: null, runs: [listRun('old', 'done')] }], pre_run_ideas: [] };
const EMPTY_LIST = { default_run: null, default_mode: 'plan', workspaces: [], pre_run_ideas: [] };
const boardTask = (id, taskState) => ({ id, state: taskState, title: `task ${id}` });
const boardFor = slug => ({ run: { slug, status: slug === 'old' ? 'done' : 'active', branch: `fleet/${slug}` }, headline: HEADLINE, stage_line: STAGES, tasks: [boardTask('T-1', 'done'), boardTask('T-2', 'done'), boardTask('T-3', 'running'), boardTask('T-4', 'queued')] });

function recordCall(calls, name, answer, ...args) {
  calls.push([name, ...args]);
  return Promise.resolve(answer(...args));
}

const recorder = (calls, name, answer) => recordCall.bind(null, calls, name, answer);
const noRows = () => ({ rows: [] });
const noTask = () => Promise.reject(new Error('no task'));
const noGroups = () => ({ groups: [] });
const noWorkflow = () => ({ workflows: [], nodes: [], edges: [] });
const runsApi = (calls, list) => ({ runsList: recorder(calls, 'runsList', () => list), runBoard: recorder(calls, 'runBoard', boardFor), runMap: recorder(calls, 'runMap', noGroups), runWorkflow: recorder(calls, 'runWorkflow', noWorkflow), runTask: recorder(calls, 'runTask', noTask), agents: recorder(calls, 'agents', noRows) });

function pushTagged(list, tag, ...args) {
  list.push([tag, ...args]);
}

function runsContext(query, { list = RUN_LIST, stored = {} } = {}) {
  const calls = [];
  const changes = [];
  const ctx = {
    api: runsApi(calls, list), storage: memoryStorage({ ...stored }), state: state.decode(query),
    navigateToRun: pushTagged.bind(null, changes, 'open'), setRuns: pushTagged.bind(null, changes, 'set')
  };
  return { ctx, calls, changes };
}

async function renderedRuns(query, options) {
  const { createRunsView } = await import('../ui/views/runs.js');
  const view = createRunsView();
  const fixture = runsContext(query, options);
  const data = await view.load(fixture.ctx);
  return { ...fixture, view, data, markup: view.render(data, fixture.ctx) };
}

test('Runs opens the newest active run in Check-in on the Verdict tab with run scope', async () => {
  const { calls, data, markup } = await renderedRuns('?view=runs');
  assert.deepEqual(data.state, { ...state.DEFAULTS.runs, run: 'alpha', mode: 'checkin', board: 'verdict', scope: 'run' });
  assert.deepEqual(calls.find(call => call[0] === 'runBoard').slice(0, 3), ['runBoard', 'alpha', { scope: 'run', as_of: '' }]);
  assert.match(markup, /<button id="rb-mode-checkin" data-action="run-mode" data-mode="checkin" aria-pressed="true">Check-in<\/button>/);
  assert.match(markup, /<button id="rb-tab-verdict" data-action="run-tab" data-board="verdict" aria-pressed="true">Verdict<\/button>/);
  assert.match(markup, /<strong>4 tasks<\/strong> <span class="rb-count rb-count-done">2 done<\/span> · <span class="rb-count rb-count-running">1 running<\/span> · <span class="rb-count rb-count-queued">1 queued<\/span>/);
});

test('the Runs view answers a click on the lanes toggle with a new history entry', async () => {
  const { view, ctx, changes } = await renderedRuns('?view=runs&mode=triage');
  view.actions['run-lanes']({ dataset: { lanes: 'resource' } }, ctx);
  assert.deepEqual(changes, [['set', { lanes: 'resource' }, { push: true }]]);
});

test('Runs opens Plan in project scope when no run is active', async () => {
  const { data, calls } = await renderedRuns('?view=runs', { list: CLOSED_LIST });
  assert.equal(data.state.mode, 'plan');
  assert.equal(data.state.scope, 'project');
  assert.ok(!calls.some(call => call[0] === 'agents'));
});

test('Runs shows how runs appear when the task ledger has none', async () => {
  const { markup, calls } = await renderedRuns('?view=runs', { list: EMPTY_LIST });
  assert.match(markup, /No task-ledger run yet\./);
  assert.doesNotMatch(markup, /data-action="run-mode"/);
  assert.ok(!calls.some(call => call[0] === 'runBoard'));
});

test('the run picker groups runs by workspace with headlines, a workspace total and the ideas before build', async () => {
  const { markup } = await renderedRuns('?view=runs&run=solo-x');
  const order = [...markup.matchAll(/data-run="([^"]+)"/g)].map(match => match[1]);
  assert.deepEqual(order, ['alpha', 'beta', 'old', 'solo-x']);
  assert.match(markup, /<h2>multi-herdr <small class="meta" data-tip="Live orchestrator of this workspace">● orchestrator<\/small><\/h2><p class="rb-ws-total"><strong>Workspace total<\/strong> <span>workspace total text<\/span><\/p>/);
  assert.match(markup, /data-run="alpha" aria-pressed="false">[\s\S]*?<span class="rb-run-headline">62 % done by work time/);
  assert.match(markup, /<summary id="rb-ideas" data-action="run-ideas">Ideas before build \(no run yet\) · 1<\/summary>[\s\S]*next-idea[\s\S]*brief · \[spec\][\s\S]*not estimated/);
});

const closedDetails = () => ({ open: false });

test('the ideas before build group stays open after a repaint', async () => {
  const { view, ctx, data } = await renderedRuns('?view=runs');
  view.actions['run-ideas']({ closest: closedDetails }, ctx);
  assert.match(view.render(data, ctx), /<details class="rb-ideas" open>/);
});

test('the stored Map choice opens the Map tab and the URL board overrides it', async () => {
  const stored = { 'horch.telemetry.runBoard.view': 'map' };
  const fromStorage = await renderedRuns('?view=runs', { stored });
  assert.equal(fromStorage.data.state.board, 'map');
  assert.deepEqual(fromStorage.calls.find(call => call[0] === 'runMap').slice(0, 3), ['runMap', 'alpha', { scope: 'run', as_of: '' }]);
  const fromUrl = await renderedRuns('?view=runs&board=verdict', { stored });
  assert.equal(fromUrl.data.state.board, 'verdict');
  assert.ok(!fromUrl.calls.some(call => call[0] === 'runMap'));
});

test('a mode, tab and run click change the URL state and the tab click is remembered', async () => {
  const { view, ctx, changes } = await renderedRuns('?view=runs');
  view.actions['run-mode']({ dataset: { mode: 'triage' } }, ctx);
  view.actions['run-tab']({ dataset: { board: 'map' } }, ctx);
  view.actions['run-pick']({ dataset: { run: 'old' } }, ctx);
  assert.deepEqual(changes, [['set', { mode: 'triage', dive: [] }, { push: true }], ['set', { board: 'map', dive: [] }, { push: true }], ['open', { run: 'old' }]]);
  assert.equal(ctx.storage.getItem('horch.telemetry.runBoard.view'), 'map');
});

test('a deep dive in the URL shows the breadcrumb bar with a Back button', async () => {
  const { markup } = await renderedRuns('?view=runs&run=alpha&mode=checkin&dive=task:T-3');
  assert.match(markup, /<button data-action="run-back">← Back<\/button>/);
  assert.match(markup, /aria-current="page">T-3</);
});

test('run picker text from the server is escaped', async () => {
  const hostile = { ...RUN_LIST, workspaces: [{ ...RUN_LIST.workspaces[1], label: '<img src=x>', runs: [listRun('<b>', 'done', { title: '<script>' })] }] };
  const { markup } = await renderedRuns('?view=runs', { list: hostile });
  assert.doesNotMatch(markup, /<img|<script|<b>/);
});

test('the run board formats durations as seconds, minutes and hours', async () => {
  const { fmtSeconds } = await import('../ui/views/runs/format.js');
  assert.deepEqual([fmtSeconds(42), fmtSeconds(27 * MINUTE / 1000), fmtSeconds(7800), fmtSeconds(7200), fmtSeconds(Number.NaN)], ['42 s', '27 m', '2 h 10', '2 h', '—']);
  assert.deepEqual([fmtSeconds(59.9), fmtSeconds(119), fmtSeconds(3659)], ['59 s', '1 m', '1 h'], 'floors like the server formatter');
});

const bold = value => `<b>${value}</b>`;

test('a fact that is not recorded yet shows its reason in the tooltip', async () => {
  const { renderFact } = await import('../ui/views/runs/format.js');
  assert.equal(renderFact({ recorded: true, value: 3 }, bold), '<b>3</b>');
  assert.match(renderFact({ recorded: false, reason: 'no <Estimate>' }, String), /data-tip="no &lt;Estimate&gt;"[^>]*>not recorded yet</);
});

test('a Jump button appears only for a reachable pane of a live agent', async () => {
  const { jumpButton } = await import('../ui/views/runs/format.js');
  const agents = [{ record_id: 'r1', pane_id: 'w1:p1', reachable: true }, { record_id: 'r2', pane_id: 'w1:p2', reachable: false }];
  assert.match(jumpButton('r1', agents), /data-action="run-jump" data-record="r1"[^>]*>Jump w1:p1</);
  assert.match(jumpButton('r2', agents), /Pane w1:p2 is not open/);
  assert.match(jumpButton('r3', agents), /No live pane/);
});

test('a deep dive link carries its escaped entry', async () => {
  const { diveButton } = await import('../ui/views/runs/format.js');
  assert.equal(diveButton('file:<a>.md', '<a>.md'), '<button class="rb-link" data-action="run-dive" data-dive="file:&lt;a&gt;.md">&lt;a&gt;.md</button>');
});

test('the Copy button carries the exact command and names it for a screen reader', async () => {
  const { copyButton } = await import('../ui/views/runs/format.js');
  assert.equal(copyButton('horch ledger show T-9'), '<button class="rb-small" data-action="run-copy" data-copy="horch ledger show T-9" aria-label="Copy horch ledger show T-9">Copy</button>');
});

test('each blameless unblocker gets its own pill and an unknown one gets the neutral pill', async () => {
  const { unblockerPill } = await import('../ui/views/runs/format.js');
  assert.equal(unblockerPill('capacity or orchestrator'), '<span class="rb-who rb-who-capacity-or-orchestrator">capacity or orchestrator</span>');
  assert.equal(unblockerPill('<x>'), '<span class="rb-who rb-who-unknown">&lt;x&gt;</span>');
});

test('the from past runs and not estimated badges say what they mean', async () => {
  const { fromPastRuns, notEstimated } = await import('../ui/views/runs/format.js');
  assert.match(fromPastRuns(), /class="rb-pill rb-pill-past"[^>]*>from past runs</);
  assert.equal(notEstimated(), '<span class="rb-pill rb-pill-dim">not estimated</span>');
});

test('the Jump and Copy actions show the ADR 0210 toast and the copied command', async () => {
  const { formatActions } = await import('../ui/views/runs/format.js');
  const toasts = [];
  const ctx = { toast: text => toasts.push(text), api: { focus: async () => ({ pane_id: 'w1:p1' }) }, copy: async () => undefined };
  await formatActions['run-jump']({ dataset: { record: 'r1' } }, ctx);
  await formatActions['run-copy']({ dataset: { copy: 'horch ledger show T-1' } }, ctx);
  assert.deepEqual(toasts, ['Herdr focused pane w1:p1. Switch to your terminal window.', 'Copied: horch ledger show T-1']);
});

const box = (extra = {}) => Object.assign(new EventTarget(), { contains: () => false, ...extra });
const documentOf = boxes => ({ body: box(), getElementById: id => boxes[id] });
const controlIn = doc => ({ isConnected: true, focus() { doc.activeElement = this; } });
function dialogsIn() {
  const boxes = { drawer: box(), modal: box({ showModal() {} }), help: box(), toast: box() };
  const doc = documentOf(boxes);
  return { doc, boxes, opener: controlIn(doc), other: controlIn(doc), dialogs: new Dialogs(doc) };
}

function closedAfterFocus({ doc, boxes, opener, dialogs }, next) {
  doc.activeElement = opener;
  dialogs.reveal(boxes.modal);
  doc.activeElement = next;
  boxes.modal.dispatchEvent(new Event('close'));
  return doc.activeElement;
}

test('a closed dialog gives the focus back to the control that opened it', () => {
  const page = dialogsIn();
  assert.equal(closedAfterFocus(page, page.doc.body), page.opener);
});

test('a closed dialog does not take the focus from a control that has it already', () => {
  const page = dialogsIn();
  assert.equal(closedAfterFocus(page, page.other), page.other);
});

test('a late close of a dialog that is open again leaves the focus in it, and the next close gives it back', () => {
  const { doc, boxes, opener, other, dialogs } = dialogsIn();
  doc.activeElement = opener;
  dialogs.reveal(boxes.modal);
  Object.assign(boxes.modal, { open: true, contains: element => element === other });
  doc.activeElement = other;
  boxes.modal.dispatchEvent(new Event('close'));
  assert.equal(doc.activeElement, other);
  boxes.modal.open = false;
  boxes.modal.dispatchEvent(new Event('close'));
  assert.equal(doc.activeElement, opener);
});
