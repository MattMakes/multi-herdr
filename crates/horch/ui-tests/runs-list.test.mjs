import assert from 'node:assert/strict';
import { test } from 'node:test';
import { setImmediate as tick } from 'node:timers/promises';
import * as state from '../ui/state.js';
import { createRunsView } from '../ui/views/runs.js';
import { assertCleanRender, fixture } from './runs-real-shape.test.mjs';

const memoryStorage = () => ({ getItem: () => null, setItem: () => undefined });
const noRows = () => Promise.resolve({ rows: [] });

const pending = () => Promise.withResolvers();

function countCall(calls, answers, name) {
  calls[name] += 1;
  return answers[name]();
}

function countingApi(list, board) {
  const calls = { runsList: 0, runBoard: 0 };
  const answers = { runsList: list, runBoard: board };
  const api = {
    runsList: countCall.bind(null, calls, answers, 'runsList'),
    runBoard: countCall.bind(null, calls, answers, 'runBoard'),
    runTask: () => Promise.reject(new Error('no task')),
    runWorkflow: () => Promise.resolve({ workflows: [], nodes: [], edges: [] }),
    agents: noRows
  };
  return { api, calls, answers };
}

const contextOf = (api, query = '?view=runs') => ({
  api, storage: memoryStorage(), state: state.decode(query), navigateToRun: () => undefined, setRuns: () => undefined
});

const realList = () => Promise.resolve(fixture('runs.json'));
const realBoard = () => Promise.resolve(fixture('board-active.json'));
const fakeRoot = () => ({ querySelector: () => null });

const staleRun = { ...fixture('runs.json').workspaces[0].runs[0], slug: 'old-active', headline: null, stage_line: null, stale_days: 12 };
const withStaleRun = () => {
  const list = fixture('runs.json');
  list.workspaces.push({ workspace_id: 'sp9c72', label: 'sp9c72', orchestrator: null, workspace_total_headline: null, runs: [staleRun] });
  return list;
};

test('Runs asks for the run list 1 time and later loads only fetch the board', async () => {
  const { api, calls } = countingApi(realList, realBoard);
  const view = createRunsView();
  await view.load(contextOf(api));
  await view.load(contextOf(api, '?view=runs&mode=triage'));
  assert.deepEqual(calls, { runsList: 1, runBoard: 2 });
});

async function loadedView(api) {
  const view = createRunsView();
  const ctx = contextOf(api);
  await view.load(ctx);
  return { view, ctx };
}

const minuteLater = realNow => () => realNow() + 60000;
const liveCall = (view, ctx) => () => view.live(ctx, fakeRoot());

function liveLater(view, ctx, times) {
  const realNow = Date.now;
  Date.now = minuteLater(realNow);
  const runs = Array.from({ length: times }, liveCall(view, ctx));
  Date.now = realNow;
  return runs[0];
}

test('a live refresh does not start a 2nd board or list request while 1 is in flight', async () => {
  const { api, calls, answers } = countingApi(realList, realBoard);
  const { view, ctx } = await loadedView(api);
  const board = pending();
  const list = pending();
  answers.runBoard = () => board.promise;
  answers.runsList = () => list.promise;
  liveLater(view, ctx, 3);
  assert.deepEqual(calls, { runsList: 2, runBoard: 2 });
  board.resolve(fixture('board-active.json'));
  list.resolve(fixture('runs.json'));
});

test('a board refresh does not wait for a slow list request', async () => {
  const { api, calls, answers } = countingApi(realList, realBoard);
  const { view, ctx } = await loadedView(api);
  answers.runsList = () => pending().promise;
  liveLater(view, ctx, 1);
  await tick();
  assert.equal(calls.runBoard, 2);
});

test('the picker folds stale active runs into 1 group without a headline', async () => {
  const { api } = countingApi(() => Promise.resolve(withStaleRun()), realBoard);
  const view = createRunsView();
  const ctx = contextOf(api);
  const data = await view.load(ctx);
  const markup = assertCleanRender(() => view.render(data, ctx));
  assert.match(markup, /<details class="rb-ideas rb-stale"><summary id="rb-stale" data-action="run-stale">Active runs with no activity for 24 h · 1<\/summary>[\s\S]*data-run="old-active"[\s\S]*stale · no activity for 12 d/);
  assert.doesNotMatch(markup, /sp9c72 /);
  assert.equal((markup.match(/data-run="old-active"/g) ?? []).length, 1);
});

test('the picker names a workspace by its run, not by its raw Herdr id', async () => {
  const { api } = countingApi(realList, realBoard);
  const view = createRunsView();
  const ctx = contextOf(api);
  const data = await view.load(ctx);
  const markup = assertCleanRender(() => view.render(data, ctx));
  assert.match(markup, /<h2><span data-tip="Herdr workspace ws-demo">run-board-demo workspace<\/span> <\/h2>/);
  assert.doesNotMatch(markup, /● orchestrator/);
});

const shiftedNow = (realNow, ms) => () => realNow() + ms;

function liveAfter(view, ctx, ms) {
  const realNow = Date.now;
  Date.now = shiftedNow(realNow, ms);
  const run = view.live(ctx, fakeRoot());
  Date.now = realNow;
  return run;
}

const withOpenRun = change => () => {
  const list = fixture('runs.json');
  Object.assign(list.workspaces[0].runs[0], change);
  return Promise.resolve(list);
};

test('a stale active run loads its board once and the live tick does not fetch it again', async () => {
  const { api, calls } = countingApi(withOpenRun({ stale_days: 5 }), realBoard);
  const { view, ctx } = await loadedView(api);
  await liveAfter(view, ctx, 60000);
  assert.equal(calls.runBoard, 1);
});

test('a live run fetches its board again no more often than each 5 s', async () => {
  const { api, calls } = countingApi(realList, realBoard);
  const { view, ctx } = await loadedView(api);
  await liveAfter(view, ctx, 1000);
  assert.equal(calls.runBoard, 1);
  await liveAfter(view, ctx, 6000);
  assert.equal(calls.runBoard, 2);
});

test('the picker row of the open run shows the headline of the board on screen', async () => {
  const boardText = '86 % done by work time (6/8 tasks) · 2 tasks left, about 40 worker-min · lands in at least 29 m to 49 m · waits on you: 1';
  const newerBoard = () => Promise.resolve({ ...fixture('board-active.json'), headline: { ...fixture('board-active.json').headline, text: boardText } });
  const { api } = countingApi(realList, newerBoard);
  const view = createRunsView();
  const ctx = contextOf(api);
  const data = await view.load(ctx);
  const markup = assertCleanRender(() => view.render(data, ctx));
  const row = markup.match(/data-run="run-board-demo"[\s\S]*?<\/button>/)[0];
  assert.match(row, /lands in at least 29 m to 49 m/);
  assert.doesNotMatch(row, /30 m to 50 m/);
});

const asOfRow = (markup, slug) => markup.match(new RegExp(`data-run="${slug}"[\\s\\S]*?<\\/button>`))[0];

test('in an as-of replay the picker row keeps the live headline of the list', async () => {
  const pastText = '50 % done by work time (4/8 tasks) · 4 tasks left, about 2 worker-hours · lands in at least 2 h to 3 h · waits on you: 0';
  const pastBoard = () => Promise.resolve({ ...fixture('board-active.json'), as_of: '2026-12-01T12:00:00Z', headline: { ...fixture('board-active.json').headline, text: pastText } });
  const { api } = countingApi(realList, pastBoard);
  const view = createRunsView();
  const ctx = contextOf(api, '?view=runs&as_of=2026-12-01T12:00:00Z');
  const data = await view.load(ctx);
  const row = asOfRow(assertCleanRender(() => view.render(data, ctx)), 'run-board-demo');
  assert.match(row, /lands in at least 30 m to 50 m/);
  assert.doesNotMatch(row, /2 h to 3 h/);
});

const landsIn = (low_s, high_s) => ({
  text: `lands in at least ${low_s / 60} m to ${high_s / 60} m`, target: 'checkin-time-to-land',
  total: { status: 'at_least', low_s, high_s, missing: ['run gate', 'close wait'] }
});
const withLands = (headline, low_s, high_s) => {
  const lands_in = landsIn(low_s, high_s);
  return { ...headline, lands_in, text: [headline.done_by_work_time.text, headline.left.text, lands_in.text, headline.waits_on_you.text].join(' · ') };
};

function twoRunList() {
  const list = fixture('runs.json');
  const [open] = list.workspaces[0].runs;
  list.workspaces[0].runs.push({ ...open, run_id: 'run-id-second', slug: 'second-run', headline: withLands(open.headline, 1500, 2400) });
  list.workspaces[0].workspace_total_headline = { text: 'stale total from the cached list' };
  return list;
}

const returning = value => () => value;
const resolved = value => returning(Promise.resolve(value));
const boardWithHeadline = headline => ({ ...fixture('board-active.json'), headline });
const totalRowOf = markup => markup.match(/<p class="rb-ws-total">[\s\S]*?<\/p>/)[0];

async function renderedPicker(list, board) {
  const { api } = countingApi(resolved(list), resolved(board));
  const view = createRunsView();
  const ctx = contextOf(api);
  const data = await view.load(ctx);
  return assertCleanRender(view.render.bind(null, data, ctx));
}

test('the workspace total is made from the fresh board headline that the open run row shows', async () => {
  const markup = await renderedPicker(twoRunList(), boardWithHeadline(withLands(fixture('board-active.json').headline, 1980, 3300)));
  assert.match(asOfRow(markup, 'run-board-demo'), /lands in at least 33 m to 55 m/);
  assert.match(totalRowOf(markup), /86 % done by work time \(12\/16 tasks\) · 4 tasks left, about 1 h 20 of worker time · lands in at least 33 m to 55 m · waits on you: 4/);
});

test('the page-made total states minutes of worker time in m, never in min', async () => {
  const list = twoRunList();
  const second = list.workspaces[0].runs.at(-1).headline;
  second.left = { ...second.left, open_p50_s: 600 };
  const total = totalRowOf(await renderedPicker(list, fixture('board-active.json')));
  assert.match(total, /4 tasks left, about 50 m of worker time ·/);
  assert.doesNotMatch(total, /min\b/);
});

const boardSaying = text => boardWithHeadline({ ...fixture('board-active.json').headline, text });

function lateRefresh(view, ctx, answers) {
  const late = pending();
  answers.runBoard = returning(late.promise);
  return { late, refresh: liveAfter(view, ctx, 6000) };
}

test('a live refresh that ends after a scope switch does not paint the board of the old scope', async () => {
  const { api, answers } = countingApi(realList, realBoard);
  const { view, ctx } = await loadedView(api);
  const { late, refresh } = lateRefresh(view, ctx, answers);
  answers.runBoard = resolved(boardSaying('project scope board'));
  view.render(await view.load(contextOf(api, '?view=runs&scope=project')), ctx);
  late.resolve(boardSaying('old scope board'));
  await refresh;
  assert.match(view.render(undefined, ctx), /project scope board/);
  assert.doesNotMatch(view.render(undefined, ctx), /old scope board/);
});

const RUN_START = fixture('board-active.json').run.started_at;
const SPEND = { data_starts_at: '2026-11-01T00:00:00Z', totals: { cost_usd: 4006.12, events: 900, unpriced_events: 0 } };
const replyWith = extra => () => Promise.resolve({ ...SPEND, ...extra });
const refuseCost = () => Promise.reject(new Error('HTTP 503'));
const totalsOf = (cost, events, unpriced) => ({ totals: { cost_usd: cost, events, unpriced_events: unpriced } });

async function costShown(breakdown, query = '?view=runs') {
  const { api } = countingApi(realList, realBoard);
  const calls = [];
  const view = createRunsView();
  const ctx = contextOf({ ...api, breakdown: params => calls.push(params) && breakdown() }, query);
  const markup = assertCleanRender(view.render.bind(null, await view.load(ctx), ctx));
  return { calls, cost: markup.match(/<p class="rb-cost">[\s\S]*?<\/p>/)[0].replace(/<[^>]*>/g, ''), markup };
}

test('a run shows its total since its start at list price and links to Explore', async () => {
  const { calls, cost, markup } = await costShown(replyWith({}));
  assert.equal(calls.length, 1);
  assert.deepEqual([calls[0].from, calls[0].filter], [RUN_START, ['run:run-board-demo']]);
  assert.match(cost, /^\$4,006\.12 at list price\. This is not a bill: the fleet runs on a subscription\./);
  assert.doesNotMatch(cost, /without a price|before/);
  assert.match(markup, new RegExp(`data-action="run-cost" data-run="run-board-demo" data-from="${RUN_START}" data-to=""`));
});

test('the cost of a replayed run ends at the replayed time', async () => {
  const { calls, markup } = await costShown(replyWith({}),'?view=runs&as_of=2026-12-01T12:00:00Z');
  assert.equal(calls[0].to, '2026-12-01T12:00:00Z');
  assert.match(markup, /data-action="run-cost"[^>]* data-to="2026-12-01T12:00:00Z"/);
});

test('the cost of a run marks the events without a price', async () => {
  const { cost } = await costShown(replyWith(totalsOf(12.5, 40, 3)));
  assert.match(cost, /^\$12\.50\* at list price/);
  assert.match(cost, /\* 3 events without a price are not in this total\./);
});

test('a run whose events all have no price shows no 0 cost', async () => {
  const { cost } = await costShown(replyWith(totalsOf(0, 3, 3)));
  assert.equal(cost.includes('$'), false);
  assert.match(cost, /3 events without a price/);
});

test('a run without events says that no cost is recorded', async () => {
  const { cost, markup } = await costShown(replyWith(totalsOf(0, 0, 0)));
  assert.equal(cost, 'No cost is recorded for this run.');
  assert.doesNotMatch(markup, /data-action="run-cost"/);
});

test('the cost says from which day it counts when the records start after the run', async () => {
  const { cost } = await costShown(replyWith({ data_starts_at: '2026-12-03T00:00:00Z' }));
  assert.match(cost, /The records start on 2026-12-03, after the start of the run\./);
});

test('a failed cost request keeps the board and says so', async () => {
  const { cost, markup } = await costShown(refuseCost);
  assert.equal(cost, 'Could not read the cost of this run: HTTP 503');
  assert.match(markup, /class="rb-counts"/);
});
