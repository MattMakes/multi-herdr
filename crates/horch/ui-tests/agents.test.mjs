import assert from 'node:assert/strict';
import { test } from 'node:test';
import agents, { createAgentsView } from '../ui/views/agents.js';
import { createApi } from '../ui/api.js';
import { VIEWS } from '../ui/state.js';

const HOSTILE = '<img src=x>';
const NOW = Date.parse('2026-12-01T18:00:00Z');
const SNAPSHOT = { filter_options: { teammates: ['opus', 'sonnet'], projects: ['/work/alpha', '/work/beta'] } };

const row = (id, state, extra = {}) => ({
  record_id: id, role: `role-${id}`, teammate: 'opus', via: null, kind: 'worker', agent: 'claude', model: 'claude-opus-5-5',
  project: '/work/alpha', run: 'run-41', phase: 'implementation', pool: 'claude', task_head: `task of ${id}`, cost_usd: 1.5,
  unpriced_events: 0, started_at: '2026-12-01T17:38:00Z', last_event_at: '2026-12-01T17:57:00Z', state, agent_status: null,
  backend: 'herdr', workspace_id: 'w2', pane_id: `w2:${id}`, reachable: true, ...extra
});

const ROWS = [
  row('p3', 'needs_input', { agent_status: 'blocked' }),
  row('p1', 'working', { agent_status: 'working', kind: 'orchestrator' }),
  row('p4', 'working', { project: '/work/beta', teammate: 'sonnet' }),
  row('p5', 'idle', { agent_status: 'done' }),
  row('p6', 'finished', { reachable: false }),
  row('p7', 'finished', { reachable: false, pane_id: null })
];

const FOCUSED = { ok: true, pane_id: 'w2:p3', backend: 'herdr' };
const focusAnswer = fail => fail ? Promise.reject(new Error(fail)) : Promise.resolve(FOCUSED);

function recordAgents(calls, answer, signal) {
  calls.push(['agents', signal]);
  return Promise.resolve(answer);
}

function recordFocus(calls, fail, body) {
  calls.push(['focus', body]);
  return focusAnswer(fail);
}

const fakeApi = (calls, answer, fail) => ({ agents: recordAgents.bind(null, calls, answer), focus: recordFocus.bind(null, calls, fail) });

function recordToast(toasts, message) {
  toasts.push(message);
}

function fakeContext({ rows = ROWS, filters = [], fail = null } = {}) {
  const calls = [];
  const toasts = [];
  const answer = { rows };
  const state = { view: 'agents', filters, sorts: {} };
  return { calls, toasts, answer, api: fakeApi(calls, answer, fail), snapshot: SNAPSHOT, state, toast: recordToast.bind(null, toasts) };
}

const noMatch = () => null;
const agentsPart = (box, selector) => selector === '[data-part="agents"]' ? box : null;

function fakeRoot() {
  const box = { innerHTML: '', querySelector: noMatch };
  return { box, querySelector: agentsPart.bind(null, box) };
}

async function loaded(options) {
  const view = createAgentsView();
  const ctx = fakeContext(options);
  const data = await view.load(ctx, undefined);
  return { view, ctx, data, markup: view.render(data, ctx) };
}

const flush = () => new Promise(resolve => setImmediate(resolve));
const groupOf = (markup, state) => markup.split('<section class="card agent-group"').find(part => part.startsWith(` data-group="${state}"`)) ?? '';

test('the Agents view is the 2nd view of the nav', () => assert.deepEqual(VIEWS[1].slice(0, 2), ['agents', 'Agents']));

const assertFunction = name => assert.equal(typeof agents[name], 'function', name);
const callName = call => call[0];

test('the default export is an Agents view with load, render, live and a jump action', () => {
  ['load', 'render', 'live'].forEach(assertFunction);
  assert.equal(typeof agents.actions.jump, 'function');
});

test('the view loads from the agents route', async () => {
  const { ctx, data } = await loaded();
  assert.deepEqual(ctx.calls.map(callName), ['agents']);
  assert.equal(data.rows.length, ROWS.length);
});

test('the summary counts each state', async () => {
  const { markup } = await loaded();
  assert.match(markup, /1 need input<\/span> · <span[^>]*>2 working<\/span> · <span[^>]*>1 idle<\/span> · <span[^>]*>2 finished</);
});

test('the groups come in the order needs input, working, idle, finished', async () => {
  const { markup } = await loaded();
  const order = [...markup.matchAll(/data-group="([a-z_]+)"/g)].map(match => match[1]);
  assert.deepEqual(order, ['needs_input', 'working', 'idle', 'finished']);
  assert.match(groupOf(markup, 'needs_input'), /Needs input · 1</);
  assert.match(groupOf(markup, 'working'), /Working · 2</);
});

test('a state with no row draws no group', async () => {
  const { markup } = await loaded({ rows: [row('p1', 'working')] });
  assert.doesNotMatch(markup, /data-group="(needs_input|idle|finished)"/);
});

test('a reachable pane gets a jump button that names its record and its pane', async () => {
  const { markup } = await loaded();
  assert.match(groupOf(markup, 'needs_input'), /<button class="jump" data-action="jump" data-record="p3" aria-label="Jump to pane w2:p3 in Herdr">w2:p3 ↗<\/button>/);
});

test('a pane the collector cannot reach gets no button and says why', async () => {
  const { markup } = await loaded();
  const finished = groupOf(markup, 'finished');
  assert.doesNotMatch(finished, /data-action="jump"/);
  assert.match(finished, /Pane w2:p6 is not open in the Herdr session of the collector/);
  assert.match(finished, /This session recorded no pane/);
});

test('a row says what the pane host reports', async () => {
  const { markup } = await loaded();
  assert.match(groupOf(markup, 'needs_input'), /Waiting at an approval or a question/);
  assert.match(groupOf(markup, 'idle'), /At the prompt, not seen yet/);
});

test('the role opens the session drawer', async () => {
  const { markup } = await loaded();
  assert.match(markup, /<button class="text-button" data-session="p3" aria-label="Open session role-p3">/);
});

test('the global filters narrow the rows and the counts', async () => {
  const { markup } = await loaded({ filters: [['project', '/work/beta']] });
  assert.match(markup, /0 need input<\/span> · <span[^>]*>1 working</);
  assert.doesNotMatch(markup, /data-record="p3"/);
  assert.match(markup, /data-record="p4"/);
});

const NOWHERE = [['project', '/work/gamma']];

test('filters that hide every row say how many live panes they hide, never that none runs', async () => {
  const { markup } = await loaded({ filters: NOWHERE });
  assert.match(markup, /The filters hide 6 live panes\./);
  assert.doesNotMatch(markup, /No live panes|data-group=/);
});

test('filters that hide the only live pane name 1 pane', async () => {
  const { markup } = await loaded({ rows: [row('p1', 'working')], filters: NOWHERE });
  assert.match(markup, /The filters hide 1 live pane\./);
});

test('no row draws 1 note and no group', async () => {
  const { markup } = await loaded({ rows: [] });
  assert.match(markup, /No live panes\./);
  assert.doesNotMatch(markup, /data-group=/);
});

test('server text is escaped and the markup holds no bad value', async () => {
  const hostile = row('p9', 'working', { role: HOSTILE, task_head: HOSTILE, pane_id: HOSTILE, model: HOSTILE, via: HOSTILE, project: HOSTILE });
  const { markup } = await loaded({ rows: [hostile, row('p8', 'idle', { last_event_at: null, cost_usd: null })] });
  assert.doesNotMatch(markup, /<img|<script|\sstyle=|\son[a-z]+=|<!--/i);
  assert.doesNotMatch(markup, /NaN|Infinity|undefined|\[object/);
});

test('the age counts from the start of the session', async t => {
  t.mock.timers.enable({ apis: ['Date'], now: NOW });
  const { markup } = await loaded({ rows: [row('p1', 'working')] });
  assert.match(markup, />0h 22m</);
  assert.match(markup, />0h 3m ago</);
});

test('the jump action posts the record and says that the window stays where it is', async () => {
  const { view, ctx } = await loaded();
  await view.actions.jump({ dataset: { record: 'p3' } }, ctx);
  assert.deepEqual(ctx.calls.at(-1), ['focus', { record_id: 'p3' }]);
  assert.deepEqual(ctx.toasts, ['Herdr focused pane w2:p3. Switch to your terminal window.']);
});

test('a failed jump shows the error of the server', async () => {
  const { view, ctx } = await loaded({ fail: 'the pane host did not focus pane w2:p3' });
  await view.actions.jump({ dataset: { record: 'p3' } }, ctx);
  assert.deepEqual(ctx.toasts, ['Jump failed: the pane host did not focus pane w2:p3']);
});

test('a snapshot reloads the rows and rewrites the part only when it changed', async () => {
  const { view, ctx } = await loaded();
  const root = fakeRoot();
  view.live(ctx, root);
  await flush();
  assert.equal(root.box.innerHTML, '');
  ctx.answer.rows = [row('p3', 'working')];
  view.live(ctx, root);
  await flush();
  assert.match(root.box.innerHTML, /0 need input/);
  assert.match(root.box.innerHTML, /data-group="working"/);
});

function holdResolve(pending, resolve) {
  pending.push(resolve);
}

const heldAnswer = pending => new Promise(holdResolve.bind(null, pending));

function holdAgents(ctx) {
  const pending = [];
  ctx.api.agents = heldAnswer.bind(null, pending);
  return pending;
}

async function answerNewestFirst(pending, answers) {
  pending[1](answers[1]);
  await flush();
  pending[0](answers[0]);
  await flush();
}

test('an older answer never overwrites a newer one', async () => {
  const { view, ctx } = await loaded();
  const root = fakeRoot();
  const pending = holdAgents(ctx);
  view.live(ctx, root);
  view.live(ctx, root);
  await answerNewestFirst(pending, [{ rows: [row('p1', 'idle')] }, { rows: [row('p1', 'working')] }]);
  assert.match(root.box.innerHTML, /data-group="working"/);
  assert.doesNotMatch(root.box.innerHTML, /data-group="idle"/);
});

const refused = () => Promise.reject(new Error('HTTP 503'));
const STALE_NOTE = 'Could not refresh: the present state is not known. Last read at 18:00Z.';

async function failedReload(t, options) {
  t.mock.timers.enable({ apis: ['Date'], now: NOW });
  const { view, ctx } = await loaded(options);
  const root = fakeRoot();
  const agentsRoute = ctx.api.agents;
  ctx.api.agents = refused;
  t.mock.timers.tick(5 * 60000);
  await view.live(ctx, root);
  return { view, ctx, root, agentsRoute };
}

test('a failed reload keeps the rows and says that the present state is not known', async t => {
  const { root } = await failedReload(t);
  assert.ok(root.box.innerHTML.includes(STALE_NOTE), root.box.innerHTML);
  assert.match(root.box.innerHTML, /data-record="p3"/);
});

test('a failed reload with no row says only that the state is not known', async t => {
  const { root } = await failedReload(t, { rows: [] });
  assert.ok(root.box.innerHTML.includes(STALE_NOTE), root.box.innerHTML);
  assert.doesNotMatch(root.box.innerHTML, /No live panes|0 need input/);
});

test('the note of a failed reload stays through a repaint and goes with the next answer', async t => {
  const { view, ctx, root, agentsRoute } = await failedReload(t);
  assert.ok(view.render(undefined, ctx).includes(STALE_NOTE));
  ctx.api.agents = agentsRoute;
  await view.live(ctx, root);
  assert.doesNotMatch(root.box.innerHTML, /not known/);
});

function holdReject(pending, resolve, reject) {
  pending.push(reject);
}

test('a reload that fails after a newer load does not call the new rows old', async () => {
  const { view, ctx } = await loaded();
  const root = fakeRoot();
  const agentsRoute = ctx.api.agents;
  const pending = [];
  ctx.api.agents = () => new Promise(holdReject.bind(null, pending));
  const refresh = view.live(ctx, root);
  ctx.api.agents = agentsRoute;
  await view.load(ctx, undefined);
  pending[0](new Error('HTTP 503'));
  await refresh;
  assert.doesNotMatch(view.render(undefined, ctx), /not known/);
});

const okText = () => Promise.resolve('{"ok":true,"rows":[]}');
const OK_RESPONSE = { ok: true, status: 200, statusText: 'OK', text: okText };
const tokenOf = init => init.headers?.['X-Horch-Token'];

function recordFetch(calls, url, init) {
  calls.push([url, init.method, init.body, tokenOf(init)]);
  return Promise.resolve(OK_RESPONSE);
}

const recordingFetch = calls => recordFetch.bind(null, calls);

test('the API reads /api/agents and posts /api/focus with the token', async () => {
  const calls = [];
  const api = createApi({ fetch: recordingFetch(calls), token: 'tok' });
  await api.agents();
  await api.focus({ record_id: 'p3' });
  assert.deepEqual(calls[0].slice(0, 2), ['/api/agents', 'GET']);
  assert.deepEqual(calls[1], ['/api/focus', 'POST', '{"record_id":"p3"}', 'tok']);
});

const RUN_ROWS = [
  row('w1', 'working', { run: 'run-board', task_id: 'T-7' }),
  row('w2', 'working', { run: 'run-board', task_id: null }),
  row('o1', 'working', { kind: 'orchestrator', run: 'run-board', task_id: null }),
  row('o2', 'idle', { kind: 'orchestrator', run: null })
];

test('a session row of a ledger task links to the task deep dive on Runs', async () => {
  const { markup } = await loaded({ rows: RUN_ROWS });
  assert.match(markup, /<button class="run-chip" data-action="open-run" data-run="run-board" data-task="T-7" aria-label="Open task T-7 of run run-board on Runs">T-7<\/button>/);
  assert.equal(markup.match(/data-action="open-run"/g).length, 2);
});

test('an orchestrator row of a run links to the Check-in of the run', async () => {
  const { markup } = await loaded({ rows: RUN_ROWS });
  assert.match(markup, /<button class="run-chip" data-action="open-run" data-run="run-board" aria-label="Open run run-board on Runs">run-board<\/button>/);
});

const chip = dataset => ({ dataset });

function navigatingContext() {
  const ctx = fakeContext();
  const opened = [];
  return { ctx: { ...ctx, navigateToRun: opened.push.bind(opened) }, opened };
}

test('the task chip opens Check-in with the task deep dive and the run chip opens Check-in alone', () => {
  const { ctx, opened } = navigatingContext();
  agents.actions['open-run'](chip({ run: 'run-board', task: 'T-7' }), ctx);
  agents.actions['open-run'](chip({ run: 'run-board' }), ctx);
  assert.deepEqual(opened, [
    { run: 'run-board', mode: 'checkin', dive: ['task:T-7'] },
    { run: 'run-board', mode: 'checkin', dive: [] }
  ]);
});

test('a run chip escapes the run and the task', async () => {
  const { markup } = await loaded({ rows: [row('w9', 'working', { run: HOSTILE, task_id: HOSTILE })] });
  assert.doesNotMatch(markup, /<img/);
  assert.match(markup, /data-run="&lt;img src=x&gt;"/);
});
