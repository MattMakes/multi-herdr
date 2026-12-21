import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createJournalView } from '../ui/views/journal.js';

const NOW = Date.parse('2026-12-12T12:00:00Z');
const SIGNAL = new AbortController().signal;
const ALPHA = '/work/alpha';
const BETA = '/work/beta';
const HOSTILE = '<script>alert(1)</script>';

const fleetEntry = (extra = {}) => ({
  task_id: 'T-1', title: 'Build the journal', status: 'done', in_flight: false,
  started_at: '2026-12-12T08:00:00Z', ended_at: '2026-12-12T09:30:00Z', session_ids: ['s-done'],
  role: 'frontend-developer-1', persona: 'frontend-developer', harness: 'claude', summary: 'Landed the view', live: null, ...extra
});

const runningEntry = (extra = {}) => fleetEntry({
  task_id: 'T-2', title: 'Wire the hooks', status: 'running', in_flight: true, started_at: '2026-12-12T10:30:00Z', ended_at: null,
  session_ids: ['s-old', 's-run'], role: 'rust-developer-1', persona: 'rust-developer', harness: 'codex', summary: null,
  live: { last_hook_at: '2026-12-12T11:57:00Z', last_tool_name: 'Bash', progress_line: 'tests green on the tailer' }, ...extra
});

const operatorEntry = (extra = {}) => ({
  session_id: 's-op-1', harness: 'claude', project: ALPHA, model: 'claude-opus-5-5', in_flight: false,
  started_at: '2026-12-12T07:00:00Z', ended_at: '2026-12-12T07:45:00Z', summary: 'Fixed the login redirect',
  summary_source: 'model', live: null, ...extra
});

const liveOperator = (extra = {}) => operatorEntry({
  session_id: 's-op-live', harness: 'antigravity', in_flight: true, started_at: '2026-12-12T11:00:00Z', ended_at: null,
  summary: 'check the build', summary_source: 'pending', live: { last_hook_at: null, last_tool_name: null, prompt_line: 'check the build' }, ...extra
});

const run = (extra = {}) => ({
  run_id: 'run-1', slug: 'work-journal', title: 'Work journal', project: ALPHA, status: 'active', branch: 'fleet/work-journal',
  pr_url: null, orchestrator_session_ids: ['s-orch'], tasks: [fleetEntry(), runningEntry()], ...extra
});

const journalDay = (extra = {}) => ({
  date: '2026-12-12', offset: '+00:00', project: null, from: '2026-12-12T00:00:00Z', to: '2026-12-13T00:00:00Z',
  runs: [run()], standalone: [], operator: [operatorEntry(), liveOperator()], ...extra
});

const emptyDay = date => journalDay({
  date, from: `${date}T00:00:00Z`, to: new Date(Date.parse(`${date}T00:00:00Z`) + 86400000).toISOString().replace('.000', ''),
  runs: [], standalone: [], operator: []
});

const SESSION_ROWS = [
  { record_id: 'rec-done', session_id: 's-done' },
  { record_id: 'rec-run', session_id: 's-run' },
  { record_id: 'rec-op', session_id: 's-op-1' },
  { record_id: 'rec-none', session_id: null }
];

const answerWith = day => () => day;
const dayOf = params => params.date ?? '2026-12-12';
const emptyAnswer = params => emptyDay(dayOf(params));
const pastAnswer = params => emptyDay(params.date ?? '2026-12-10');
const STANDALONE_DAY = journalDay({ runs: [], standalone: [fleetEntry({ task_id: null, title: 'opus', session_ids: ['s-done'] })] });
const EARLY_DAY = journalDay({ runs: [run({ tasks: [fleetEntry({ started_at: '2026-12-11T23:10:00Z' })] })] });
const OFFSET_DAY = journalDay({ offset: '+02:00' });
const FALLBACK_DAY = journalDay({ operator: [operatorEntry({ summary: 'fix the login', summary_source: 'prompt_fallback' })] });
const HOSTILE_LIVE = { last_hook_at: null, last_tool_name: HOSTILE, progress_line: HOSTILE };
const HOSTILE_DAY = journalDay({
  runs: [run({ title: HOSTILE, tasks: [runningEntry({ title: HOSTILE, live: HOSTILE_LIVE })] })],
  operator: [operatorEntry({ summary: HOSTILE, project: HOSTILE })]
});
const LINKED_DAY = journalDay({ runs: [run({ pr_url: 'https://github.com/o/r/pull/9' }), run({ run_id: 'run-2', pr_url: 'javascript:alert(1)' })] });

function journalRoute(calls, answer, params, signal) {
  calls.journal.push({ params, signal });
  return Promise.resolve(answer(params));
}

function sessionsRoute(calls, params, signal) {
  calls.sessions.push({ params, signal });
  return Promise.resolve({ rows: SESSION_ROWS });
}

const fakeApi = (calls, answer) => ({ journal: journalRoute.bind(null, calls, answer), sessions: sessionsRoute.bind(null, calls) });
const pushTo = (list, item) => list.push(item);
const SNAPSHOT = { filter_options: { projects: [ALPHA, BETA], teammates: [] } };

function fakeContext({ filters = [], answer = answerWith(journalDay()) } = {}) {
  const calls = { journal: [], sessions: [] };
  const toasts = [];
  const state = { view: 'journal', filters, sorts: {} };
  return { calls, toasts, api: fakeApi(calls, answer), state, snapshot: SNAPSHOT, toast: pushTo.bind(null, toasts) };
}

const pinNow = t => t.mock.method(Date, 'now', () => NOW);

async function drawn(t, options) {
  pinNow(t);
  const view = createJournalView();
  const ctx = fakeContext(options);
  const data = await view.load(ctx, SIGNAL);
  return { view, ctx, data, markup: view.render(data, ctx) };
}

const sectionOf = (markup, part) => markup.split(`data-part="${part}"`)[1]?.split('data-part=')[0] ?? '';
const matchOne = text => pattern => assert.match(text, pattern);
const assertMatches = (text, patterns) => patterns.forEach(matchOne(text));
const tableRows = section => section.split('<tr').slice(2);

function assertClean(markup) {
  assert.equal(typeof markup, 'string');
  assert.doesNotMatch(markup, /NaN|Infinity|undefined|null|\[object/);
  assert.doesNotMatch(markup, /<script|\sstyle=|\son[a-z]+=/i);
}

class FakeNode {
  constructor(id = '') {
    this.id = id;
    this.innerHTML = '';
    this.value = '';
    this.disabled = false;
    this.dataset = {};
    this.focused = false;
  }

  focus() { this.focused = true; }

  querySelectorAll() { return []; }
}

const ROOT_KEYS = ['[data-part="journal"]', '#journal-day', '#journal-next', '#journal-prev'];
const nodeEntry = key => [key, new FakeNode(key)];
const lookup = (nodes, selector) => nodes.get(selector) ?? null;

function fakeRoot() {
  const nodes = new Map(ROOT_KEYS.map(nodeEntry));
  return { nodes, ownerDocument: { activeElement: null }, querySelector: lookup.bind(null, nodes) };
}

const bodyOf = root => root.nodes.get('[data-part="journal"]');
const control = (root, extra = {}) => ({ ...new FakeNode(), closest: () => root, ...extra });
const stepControl = (root, step) => control(root, { dataset: { step } });
const lastDate = ctx => ctx.calls.journal.at(-1).params.date;

const FLEET_FLIGHT = [/Wire the hooks/, /T-2/, /rust-developer-1/, />codex</, /1h 30m/, /3m ago/, /class="badge tool-badge"[^>]*>Bash</, /tests green on the tailer/];
const OPERATOR_FLIGHT = [/s-op-live/, />antigravity</, /check the build/, /1h 0m/];

test('the In Flight section shows an open fleet task with its live fields', async t => {
  const { markup } = await drawn(t);
  assertClean(markup);
  assertMatches(sectionOf(markup, 'flight'), FLEET_FLIGHT);
});

test('the In Flight section shows an open operator session with its live fields', async t => {
  const { markup } = await drawn(t);
  assertMatches(sectionOf(markup, 'flight'), OPERATOR_FLIGHT);
});

test('the In Flight section leaves out a closed task', async t => {
  const { markup } = await drawn(t);
  assert.doesNotMatch(sectionOf(markup, 'flight'), /Build the journal/);
});

test('a missing hook field shows a dash', async t => {
  const { markup } = await drawn(t);
  assertMatches(sectionOf(markup, 'flight').split('s-op-live')[1], [/Last hook<\/dt><dd>-</, /Last tool<\/dt><dd>-</]);
});

test('the summary strip counts in flight entries, completed tasks and operator sessions', async t => {
  const { markup } = await drawn(t);
  const counts = [/In flight<\/small><strong>2</, /Completed tasks<\/small><strong>1</, /Operator sessions<\/small><strong>2</];
  assertMatches(sectionOf(markup, 'summary'), counts);
});

const RUN_HEAD = [/Work journal/, /fleet\/work-journal/, />2 tasks</, /<details class="card run-card" open data-run="run-1">/];

test('the Fleet Runs section draws each run with its head and 2 task rows', async t => {
  const { markup } = await drawn(t);
  const runs = sectionOf(markup, 'runs');
  assertMatches(runs, RUN_HEAD);
  assert.equal(tableRows(runs).length, 2);
});

test('a closed task row shows its times and summary', async t => {
  const { markup } = await drawn(t);
  assertMatches(tableRows(sectionOf(markup, 'runs'))[0], [/T-1/, /08:00/, /09:30/, /Landed the view/]);
});

test('an open task row shows in flight', async t => {
  const { markup } = await drawn(t);
  assertMatches(tableRows(sectionOf(markup, 'runs'))[1], [/T-2/, /in flight/]);
});

test('standalone spawned sessions draw as their own group in Fleet Runs', async t => {
  const { markup } = await drawn(t, { answer: answerWith(STANDALONE_DAY) });
  assertMatches(sectionOf(markup, 'runs'), [/Standalone sessions<\/h3><span class="meta">1 session</, />opus</]);
});

test('an entry that started on the day before shows its date', async t => {
  const { markup } = await drawn(t, { answer: answerWith(EARLY_DAY) });
  assert.match(sectionOf(markup, 'runs'), /2026-12-11 23:10/);
});

test('times show in the offset of the journal day', async t => {
  const { markup } = await drawn(t, { answer: answerWith(OFFSET_DAY) });
  assertMatches(sectionOf(markup, 'runs'), [/10:00/, /11:30/]);
});

const ENDED_OPERATOR = [/class="badge"[^>]*>claude</, /alpha/, /07:00/, /07:45/, /s-op-1/, /Fixed the login redirect/];

test('an ended operator session shows harness, project, times, session id and summary', async t => {
  const { markup } = await drawn(t);
  const [ended] = tableRows(sectionOf(markup, 'operator'));
  assertMatches(ended, ENDED_OPERATOR);
  assert.doesNotMatch(ended, /summary-mark/);
});

test('an open operator session shows in flight and a pending summary mark', async t => {
  const { markup } = await drawn(t);
  const rows = tableRows(sectionOf(markup, 'operator'));
  assert.equal(rows.length, 2);
  assertMatches(rows[1], [/in flight/, /class="summary-mark"[^>]*>summary pending</]);
});

test('a fallback summary carries a first prompt mark', async t => {
  const { markup } = await drawn(t, { answer: answerWith(FALLBACK_DAY) });
  assert.match(sectionOf(markup, 'operator'), /class="summary-mark"[^>]*>first prompt</);
});

const EMPTY_NOTES = [
  ['summary', /In flight<\/small><strong>0</], ['flight', /Nothing is in flight/],
  ['runs', /No fleet runs on this day/], ['operator', /No operator sessions on this day/]
];
const matchSection = markup => ([part, pattern]) => assert.match(sectionOf(markup, part), pattern);

test('an empty day shows a note in each section and zero counts', async t => {
  const { markup } = await drawn(t, { answer: answerWith(emptyDay('2026-12-12')) });
  assertClean(markup);
  EMPTY_NOTES.forEach(matchSection(markup));
});

test('the load sends only the project filter', async t => {
  const { ctx } = await drawn(t, { filters: [['project', ALPHA], ['pool', 'claude']] });
  assert.equal(ctx.calls.journal.length, 1);
  assert.deepEqual(ctx.calls.journal[0].params, { filter: [`project:${encodeURIComponent(ALPHA)}`] });
  assert.equal(ctx.calls.journal[0].signal, SIGNAL);
});

test('the load asks the sessions of the day window', async t => {
  const { ctx } = await drawn(t);
  assert.deepEqual(ctx.calls.sessions[0].params, { from: '2026-12-12T00:00:00Z', to: '2026-12-13T00:00:00Z', limit: 1000 });
});

test('the load without a project filter sends no filter', async t => {
  const { ctx } = await drawn(t, { filters: [['pool', 'claude']] });
  assert.deepEqual(ctx.calls.journal[0].params, {});
});

const DAY_BAR = [
  /id="journal-prev"[^>]*aria-label="Previous day"/, /<input type="date" id="journal-day"[^>]*value="2026-12-12"/,
  /id="journal-today"[^>]*>Today</, /id="journal-next"[^>]*disabled/
];

test('the day bar has previous, a date input, Today and next, and next is off on today', async t => {
  const { markup } = await drawn(t);
  assertMatches(sectionOf(markup, 'day-bar'), DAY_BAR);
});

test('next is on for a past day', async t => {
  const { markup } = await drawn(t, { answer: pastAnswer });
  assert.doesNotMatch(sectionOf(markup, 'day-bar'), /id="journal-next"[^>]*disabled/);
});

async function stepped(t, act) {
  const { view, ctx } = await drawn(t, { answer: emptyAnswer });
  const root = fakeRoot();
  await act(view, ctx, root);
  return { ctx, root };
}

const stepBack = (view, ctx, root) => view.actions.dayStep(stepControl(root, '-1'), ctx);

async function pickPartialThenFull(view, ctx, root) {
  await view.actions.pickDay(control(root, { value: '' }), ctx);
  await view.actions.pickDay(control(root, { value: '2026-11-03' }), ctx);
}

async function backThenForward(view, ctx, root) {
  await stepBack(view, ctx, root);
  await view.actions.dayStep(stepControl(root, '1'), ctx);
}

test('previous asks the day before and repaints the body, the date input and next', async t => {
  const { ctx, root } = await stepped(t, stepBack);
  assert.equal(lastDate(ctx), '2026-12-11');
  assert.match(bodyOf(root).innerHTML, /No fleet runs on this day/);
  assert.equal(root.nodes.get('#journal-day').value, '2026-12-11');
  assert.equal(root.nodes.get('#journal-next').disabled, false);
});

test('the date input asks the picked day, and a partial value asks nothing', async t => {
  const { ctx } = await stepped(t, pickPartialThenFull);
  assert.equal(ctx.calls.journal.length, 2);
  assert.equal(lastDate(ctx), '2026-11-03');
});

test('a later load keeps the chosen day', async t => {
  const { view, ctx } = await drawn(t, { answer: emptyAnswer });
  await stepBack(view, ctx, fakeRoot());
  await view.load(ctx, SIGNAL);
  assert.equal(lastDate(ctx), '2026-12-11');
});

test('Today drops the date and turns next off', async t => {
  const { view, ctx } = await drawn(t, { answer: emptyAnswer });
  const root = fakeRoot();
  await stepBack(view, ctx, root);
  await view.actions.today(control(root), ctx);
  assert.deepEqual(ctx.calls.journal.at(-1).params, {});
  assert.equal(root.nodes.get('#journal-next').disabled, true);
});

test('next after previous returns to the day', async t => {
  const { ctx } = await stepped(t, backThenForward);
  assert.equal(lastDate(ctx), '2026-12-12');
});

const rejectDate = () => Promise.reject(new Error('invalid date'));

test('a failed day change shows a toast and keeps the body', async t => {
  const { view, ctx } = await drawn(t);
  ctx.api.journal = rejectDate;
  const root = fakeRoot();
  bodyOf(root).innerHTML = 'kept';
  await stepBack(view, ctx, root);
  assert.deepEqual(ctx.toasts, ['Journal failed: invalid date']);
  assert.equal(bodyOf(root).innerHTML, 'kept');
});

const DRAWER_LINKS = [
  ['runs', /<tr data-row="session" data-session="rec-done"/], ['runs', /<tr data-row="session" data-session="rec-run"/],
  ['operator', /<tr data-row="session" data-session="rec-op"/], ['flight', /<button class="text-button" data-session="rec-run"/]
];

test('a task row and an operator session open the Session drawer by record id', async t => {
  const { markup } = await drawn(t);
  DRAWER_LINKS.forEach(matchSection(markup));
});

test('an entry with no session record does not open the drawer', async t => {
  const { markup } = await drawn(t);
  const lastRow = sectionOf(markup, 'operator').split('<tr').at(-1);
  assert.doesNotMatch(lastRow, /data-session/);
  assert.match(lastRow, /No session record/);
});

test('a script in a summary, a title and a progress line comes out escaped', async t => {
  const { markup } = await drawn(t, { answer: answerWith(HOSTILE_DAY) });
  assertClean(markup);
  assert.match(markup, /&lt;script&gt;alert\(1\)&lt;\/script&gt;/);
});

test('a PR link renders only for an http URL', async t => {
  const { markup } = await drawn(t, { answer: answerWith(LINKED_DAY) });
  assert.match(markup, /<a href="https:\/\/github.com\/o\/r\/pull\/9" rel="noreferrer" target="_blank">PR<\/a>/);
  assert.doesNotMatch(markup, /javascript:/);
});

const changing = box => () => journalDay({ operator: [operatorEntry({ summary: box.summary })] });

test('a snapshot refetches the day and repaints the body', async t => {
  const box = { summary: 'first' };
  const { view, ctx } = await drawn(t, { answer: changing(box) });
  const root = fakeRoot();
  box.summary = 'second';
  await view.live(ctx, root);
  assert.equal(ctx.calls.journal.length, 2);
  assert.match(bodyOf(root).innerHTML, /second/);
});

const COLLAPSED = [{ dataset: { run: 'run-1' } }];
const collapsedRuns = () => COLLAPSED;

test('a snapshot keeps a collapsed run collapsed', async t => {
  const { view, ctx } = await drawn(t);
  const root = fakeRoot();
  bodyOf(root).querySelectorAll = collapsedRuns;
  await view.live(ctx, root);
  assert.match(bodyOf(root).innerHTML, /<details class="card run-card" data-run="run-1">/);
});

test('a snapshot while a fetch runs starts no second fetch', async t => {
  const { view, ctx } = await drawn(t);
  const root = fakeRoot();
  const first = view.live(ctx, root);
  await view.live(ctx, root);
  await first;
  assert.equal(ctx.calls.journal.length, 2);
});

test('a fetch that ends after the view is left paints nothing and does not fail', async t => {
  const { view, ctx } = await drawn(t);
  const root = fakeRoot();
  const fetching = view.live(ctx, root);
  root.nodes.clear();
  await assert.doesNotReject(fetching);
});
