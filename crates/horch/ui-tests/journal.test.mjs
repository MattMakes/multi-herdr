import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createJournalView } from '../ui/views/journal.js';

const NOW = Date.parse('2026-12-12T12:00:00Z');
const SIGNAL = new AbortController().signal;
const ALPHA = '/work/alpha';
const BETA = '/work/beta';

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

function fakeApi(calls, answer) {
  return {
    journal: (params, signal) => {
      calls.journal.push({ params, signal });
      return Promise.resolve(answer(params));
    },
    sessions: (params, signal) => {
      calls.sessions.push({ params, signal });
      return Promise.resolve({ rows: SESSION_ROWS });
    }
  };
}

function fakeContext({ filters = [], answer = () => journalDay() } = {}) {
  const calls = { journal: [], sessions: [] };
  const toasts = [];
  const state = { view: 'journal', filters, sorts: {} };
  const snapshot = { filter_options: { projects: [ALPHA, BETA], teammates: [] } };
  return { calls, toasts, api: fakeApi(calls, answer), state, snapshot, toast: message => toasts.push(message) };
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

function fakeRoot() {
  const nodes = new Map(['[data-part="journal"]', '#journal-day', '#journal-next', '#journal-prev'].map(key => [key, new FakeNode(key)]));
  const root = { nodes, ownerDocument: { activeElement: null }, querySelector: selector => nodes.get(selector) ?? null };
  return root;
}

const control = (root, extra = {}) => ({ ...new FakeNode(), closest: () => root, ...extra });

test('the In Flight section shows each open fleet task and operator session with live fields', async t => {
  const { markup } = await drawn(t);
  assertClean(markup);
  const flight = sectionOf(markup, 'flight');
  assert.match(flight, /Wire the hooks/);
  assert.match(flight, /T-2/);
  assert.match(flight, /rust-developer-1/);
  assert.match(flight, />codex</);
  assert.match(flight, /1h 30m/);
  assert.match(flight, /3m ago/);
  assert.match(flight, /class="badge tool-badge"[^>]*>Bash</);
  assert.match(flight, /tests green on the tailer/);
  assert.match(flight, /s-op-live/);
  assert.match(flight, />antigravity</);
  assert.match(flight, /check the build/);
  assert.doesNotMatch(flight, /Build the journal/);
});

test('a missing hook field shows a dash', async t => {
  const { markup } = await drawn(t);
  const card = sectionOf(markup, 'flight').split('s-op-live')[1];
  assert.match(card, /Last hook<\/dt><dd>-</);
  assert.match(card, /Last tool<\/dt><dd>-</);
});

test('the summary strip counts in flight entries, completed tasks and operator sessions', async t => {
  const { markup } = await drawn(t);
  const strip = sectionOf(markup, 'summary');
  assert.match(strip, /In flight<\/small><strong>2</);
  assert.match(strip, /Completed tasks<\/small><strong>1</);
  assert.match(strip, /Operator sessions<\/small><strong>2</);
});

test('the Fleet Runs section draws each run with its task rows and marks an open task in flight', async t => {
  const { markup } = await drawn(t);
  const runs = sectionOf(markup, 'runs');
  assert.match(runs, /Work journal/);
  assert.match(runs, /fleet\/work-journal/);
  assert.match(runs, />2 tasks</);
  assert.match(runs, /<details class="card run-card" open data-run="run-1">/);
  const rows = runs.split('<tr').slice(2);
  assert.equal(rows.length, 2);
  assert.match(rows[0], /T-1/);
  assert.match(rows[0], /08:00/);
  assert.match(rows[0], /09:30/);
  assert.match(rows[0], /Landed the view/);
  assert.match(rows[1], /T-2/);
  assert.match(rows[1], /in flight/);
});

test('standalone spawned sessions draw as their own group in Fleet Runs', async t => {
  const standalone = [fleetEntry({ task_id: null, title: 'opus', session_ids: ['s-done'] })];
  const { markup } = await drawn(t, { answer: () => journalDay({ runs: [], standalone }) });
  const runs = sectionOf(markup, 'runs');
  assert.match(runs, /Standalone sessions<\/h3><span class="meta">1 session</);
  assert.match(runs, />opus</);
});

test('an entry that started on the day before shows its date', async t => {
  const early = fleetEntry({ started_at: '2026-12-11T23:10:00Z' });
  const { markup } = await drawn(t, { answer: () => journalDay({ runs: [run({ tasks: [early] })] }) });
  assert.match(sectionOf(markup, 'runs'), /2026-12-11 23:10/);
});

test('times show in the offset of the journal day', async t => {
  const { markup } = await drawn(t, { answer: () => journalDay({ offset: '+02:00' }) });
  assert.match(sectionOf(markup, 'runs'), /10:00/);
  assert.match(sectionOf(markup, 'runs'), /11:30/);
});

test('the Operator Sessions section shows harness, project, times, session id and summary', async t => {
  const { markup } = await drawn(t);
  const operator = sectionOf(markup, 'operator');
  const rows = operator.split('<tr').slice(2);
  assert.equal(rows.length, 2);
  assert.match(rows[0], /class="badge"[^>]*>claude</);
  assert.match(rows[0], /alpha/);
  assert.match(rows[0], /07:00/);
  assert.match(rows[0], /07:45/);
  assert.match(rows[0], /s-op-1/);
  assert.match(rows[0], /Fixed the login redirect/);
  assert.doesNotMatch(rows[0], /summary-mark/);
  assert.match(rows[1], /in flight/);
  assert.match(rows[1], /class="summary-mark"[^>]*>summary pending</);
});

test('a fallback summary carries a first prompt mark', async t => {
  const fallback = operatorEntry({ summary: 'fix the login', summary_source: 'prompt_fallback' });
  const { markup } = await drawn(t, { answer: () => journalDay({ operator: [fallback] }) });
  assert.match(sectionOf(markup, 'operator'), /class="summary-mark"[^>]*>first prompt</);
});

test('an empty day shows a note in each section and zero counts', async t => {
  const { markup } = await drawn(t, { answer: () => emptyDay('2026-12-12') });
  assertClean(markup);
  assert.match(sectionOf(markup, 'summary'), /In flight<\/small><strong>0</);
  assert.match(sectionOf(markup, 'flight'), /Nothing is in flight/);
  assert.match(sectionOf(markup, 'runs'), /No fleet runs on this day/);
  assert.match(sectionOf(markup, 'operator'), /No operator sessions on this day/);
});

test('the load sends only the project filter and asks the sessions of the day window', async t => {
  const { ctx } = await drawn(t, { filters: [['project', ALPHA], ['pool', 'claude']] });
  assert.equal(ctx.calls.journal.length, 1);
  assert.deepEqual(ctx.calls.journal[0].params, { filter: [`project:${encodeURIComponent(ALPHA)}`] });
  assert.equal(ctx.calls.journal[0].signal, SIGNAL);
  assert.deepEqual(ctx.calls.sessions[0].params, { from: '2026-12-12T00:00:00Z', to: '2026-12-13T00:00:00Z', limit: 1000 });
});

test('the load without a project filter sends no filter', async t => {
  const { ctx } = await drawn(t, { filters: [['pool', 'claude']] });
  assert.deepEqual(ctx.calls.journal[0].params, {});
});

test('the day bar has previous, a date input, Today and next, and next is off on today', async t => {
  const { markup } = await drawn(t);
  const bar = sectionOf(markup, 'day-bar');
  assert.match(bar, /id="journal-prev"[^>]*aria-label="Previous day"/);
  assert.match(bar, /<input type="date" id="journal-day"[^>]*value="2026-12-12"/);
  assert.match(bar, /id="journal-today"[^>]*>Today</);
  assert.match(bar, /id="journal-next"[^>]*disabled/);
});

test('next is on for a past day', async t => {
  const { markup } = await drawn(t, { answer: params => emptyDay(params.date ?? '2026-12-10') });
  assert.doesNotMatch(sectionOf(markup, 'day-bar'), /id="journal-next"[^>]*disabled/);
});

const dayOf = params => params.date ?? '2026-12-12';

async function stepped(t, act) {
  const { view, ctx } = await drawn(t, { answer: params => emptyDay(dayOf(params)) });
  const root = fakeRoot();
  await act(view, ctx, root);
  return { ctx, root };
}

test('previous asks the day before and repaints the body, the date input and next', async t => {
  const { ctx, root } = await stepped(t, (view, ctx, root) => view.actions.dayStep(control(root, { dataset: { step: '-1' } }), ctx));
  assert.equal(ctx.calls.journal.at(-1).params.date, '2026-12-11');
  assert.match(root.nodes.get('[data-part="journal"]').innerHTML, /No fleet runs on this day/);
  assert.equal(root.nodes.get('#journal-day').value, '2026-12-11');
  assert.equal(root.nodes.get('#journal-next').disabled, false);
});

test('the date input asks the picked day, and a partial value asks nothing', async t => {
  const { ctx } = await stepped(t, async (view, ctx, root) => {
    await view.actions.pickDay(control(root, { value: '' }), ctx);
    await view.actions.pickDay(control(root, { value: '2026-11-03' }), ctx);
  });
  assert.equal(ctx.calls.journal.length, 2);
  assert.equal(ctx.calls.journal.at(-1).params.date, '2026-11-03');
});

test('Today drops the date and a later load keeps the chosen day', async t => {
  const { view, ctx } = await drawn(t, { answer: params => emptyDay(dayOf(params)) });
  const root = fakeRoot();
  await view.actions.dayStep(control(root, { dataset: { step: '-1' } }), ctx);
  await view.load(ctx, SIGNAL);
  assert.equal(ctx.calls.journal.at(-1).params.date, '2026-12-11');
  await view.actions.today(control(root), ctx);
  assert.deepEqual(ctx.calls.journal.at(-1).params, {});
  assert.equal(root.nodes.get('#journal-next').disabled, true);
});

test('next after previous returns to the day', async t => {
  const { ctx } = await stepped(t, async (view, ctx, root) => {
    await view.actions.dayStep(control(root, { dataset: { step: '-1' } }), ctx);
    await view.actions.dayStep(control(root, { dataset: { step: '1' } }), ctx);
  });
  assert.equal(ctx.calls.journal.at(-1).params.date, '2026-12-12');
});

test('a failed day change shows a toast and keeps the body', async t => {
  const { view, ctx } = await drawn(t);
  ctx.api.journal = () => Promise.reject(new Error('invalid date'));
  const root = fakeRoot();
  root.nodes.get('[data-part="journal"]').innerHTML = 'kept';
  await view.actions.dayStep(control(root, { dataset: { step: '-1' } }), ctx);
  assert.deepEqual(ctx.toasts, ['Journal failed: invalid date']);
  assert.equal(root.nodes.get('[data-part="journal"]').innerHTML, 'kept');
});

test('a task row and an operator session open the Session drawer by record id', async t => {
  const { markup } = await drawn(t);
  const runs = sectionOf(markup, 'runs');
  assert.match(runs, /<tr data-row="session" data-session="rec-done"/);
  assert.match(runs, /<tr data-row="session" data-session="rec-run"/);
  assert.match(sectionOf(markup, 'operator'), /<tr data-row="session" data-session="rec-op"/);
  assert.match(sectionOf(markup, 'flight'), /<button class="text-button" data-session="rec-run"/);
});

test('an entry with no session record does not open the drawer', async t => {
  const { markup } = await drawn(t);
  const lastRow = sectionOf(markup, 'operator').split('<tr').at(-1);
  assert.doesNotMatch(lastRow, /data-session/);
  assert.match(lastRow, /No session record/);
});

test('a script in a summary, a title and a progress line comes out escaped', async t => {
  const hostile = '<script>alert(1)</script>';
  const day = journalDay({
    runs: [run({ title: hostile, tasks: [runningEntry({ title: hostile, live: { last_hook_at: null, last_tool_name: hostile, progress_line: hostile } })] })],
    operator: [operatorEntry({ summary: hostile, project: hostile })]
  });
  const { markup } = await drawn(t, { answer: () => day });
  assertClean(markup);
  assert.match(markup, /&lt;script&gt;alert\(1\)&lt;\/script&gt;/);
});

test('a PR link renders only for an http URL', async t => {
  const linked = journalDay({ runs: [run({ pr_url: 'https://github.com/o/r/pull/9' }), run({ run_id: 'run-2', pr_url: 'javascript:alert(1)' })] });
  const { markup } = await drawn(t, { answer: () => linked });
  assert.match(markup, /<a href="https:\/\/github.com\/o\/r\/pull\/9" rel="noreferrer" target="_blank">PR<\/a>/);
  assert.doesNotMatch(markup, /javascript:/);
});

test('a snapshot refetches the day and repaints the body', async t => {
  let summary = 'first';
  const { view, ctx } = await drawn(t, { answer: () => journalDay({ operator: [operatorEntry({ summary })] }) });
  const root = fakeRoot();
  summary = 'second';
  await view.live(ctx, root);
  assert.equal(ctx.calls.journal.length, 2);
  assert.match(root.nodes.get('[data-part="journal"]').innerHTML, /second/);
});

test('a snapshot keeps a collapsed run collapsed', async t => {
  const { view, ctx } = await drawn(t);
  const root = fakeRoot();
  const body = root.nodes.get('[data-part="journal"]');
  body.querySelectorAll = () => [{ dataset: { run: 'run-1' } }];
  await view.live(ctx, root);
  assert.match(body.innerHTML, /<details class="card run-card" data-run="run-1">/);
});

test('a snapshot while a fetch runs starts no second fetch', async t => {
  const { view, ctx } = await drawn(t);
  const root = fakeRoot();
  const first = view.live(ctx, root);
  await view.live(ctx, root);
  await first;
  assert.equal(ctx.calls.journal.length, 2);
});
