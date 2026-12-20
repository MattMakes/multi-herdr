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
