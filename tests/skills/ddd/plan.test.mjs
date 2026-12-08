import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { test } from 'node:test';
import { BIN, MEALKIT_DDD } from './paths.mjs';

const STEPS = ['understand', 'discover', 'decompose', 'strategize', 'connect', 'organise', 'balance', 'define', 'code', 'contracts'];
const CONTEXTS = ['billing', 'fulfilment', 'subscriptions'];
const CLI = 'node "$(horch skills path ddd-orchestrate --script scripts/bin/ddd.mjs)"';

function tempRoot(t) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'ddd-plan-'));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  return root;
}

function workspace(t, statusOf) {
  const dir = path.join(tempRoot(t), 'ddd');
  fs.cpSync(MEALKIT_DDD, dir, { recursive: true });
  const file = path.join(dir, 'manifest.json');
  const manifest = JSON.parse(fs.readFileSync(file, 'utf8'));
  STEPS.forEach((step, i) => { manifest.steps[step] = { status: statusOf(step, i) }; });
  fs.writeFileSync(file, JSON.stringify(manifest, null, 2));
  return dir;
}

const doneThrough = (last) => (step, i) => (i <= STEPS.indexOf(last) ? 'done' : 'pending');
const allDoneExcept = (stale) => (step) => (step === stale ? 'stale' : 'done');

function plan(dir, ...flags) {
  return spawnSync(process.execPath, [BIN, 'plan', dir, ...flags], { encoding: 'utf8' });
}

function planJson(dir, ...flags) {
  const run = plan(dir, ...flags, '--json');
  assert.equal(run.status, 0, run.stderr + run.stdout);
  return JSON.parse(run.stdout);
}

const validateCheck = (dir, step) => `${CLI} validate ${dir} --step ${step}`;
const stepsOf = (result) => result.tasks.map((task) => task.step);

function assertSequential(result, dir, steps) {
  assert.deepEqual(stepsOf(result), steps);
  result.tasks.forEach((task, i) => {
    assert.equal(task.mode, 'single');
    assert.equal(task.persona, `ddd-${task.step}`);
    assert.equal(task.check, validateCheck(dir, task.step));
    assert.deepEqual(task.blocked_by, i === 0 ? [] : [result.tasks[i - 1].id]);
  });
}

function assertFanout(tasks, dir, step, blocker) {
  const contextTasks = tasks.filter((task) => task.step === step && task.mode === 'context');
  const merge = tasks.find((task) => task.step === step && task.mode === 'merge');
  assert.deepEqual(contextTasks.map((task) => task.context), CONTEXTS);
  for (const task of contextTasks) {
    assert.equal(task.persona, `ddd-${step}`);
    assert.deepEqual(task.blocked_by, blocker ? [blocker] : []);
    assert.equal(task.check, `${CLI} ${step} check-context ${dir} --context ${task.context}`);
  }
  assert.equal(merge.persona, `ddd-${step}`);
  assert.deepEqual(merge.blocked_by, contextTasks.map((task) => task.id));
  assert.equal(merge.check, validateCheck(dir, step));
  return merge.id;
}

test('a missing workspace plans steps 01 to 04 and stops at gate 1', (t) => {
  const dir = path.join(tempRoot(t), 'ddd');
  const result = planJson(dir);
  assertSequential(result, dir, ['understand', 'discover', 'decompose', 'strategize']);
  assert.equal(result.stop_at, 'gate-1');
  assert.equal(result.next_step, 'understand');
  assert.equal(result.mode, 'full');
});

test('a workspace done through 04 plans steps 05 to 07 and stops at gate 2', (t) => {
  const dir = workspace(t, doneThrough('strategize'));
  const result = planJson(dir);
  assertSequential(result, dir, ['connect', 'organise', 'balance']);
  assert.equal(result.stop_at, 'gate-2');
});

test('a stale decompose plans decompose and strategize and stops at gate 1', (t) => {
  const dir = workspace(t, allDoneExcept('decompose'));
  const result = planJson(dir);
  assertSequential(result, dir, ['decompose', 'strategize']);
  assert.equal(result.stop_at, 'gate-1');
});

test('a stale organise plans organise and balance and stops at gate 2', (t) => {
  const dir = workspace(t, allDoneExcept('organise'));
  const result = planJson(dir);
  assertSequential(result, dir, ['organise', 'balance']);
  assert.equal(result.stop_at, 'gate-2');
});

test('a workspace done through 07 fans out steps 08 to 10 per context and ends with the final balance pass', (t) => {
  const dir = workspace(t, doneThrough('balance'));
  const result = planJson(dir);
  const defineMerge = assertFanout(result.tasks, dir, 'define', null);
  const codeMerge = assertFanout(result.tasks, dir, 'code', defineMerge);
  const contractsMerge = assertFanout(result.tasks, dir, 'contracts', codeMerge);
  const last = result.tasks.at(-1);
  assert.equal(result.tasks.length, 13);
  assert.deepEqual(
    { step: last.step, mode: last.mode, persona: last.persona, blocked_by: last.blocked_by, check: last.check },
    { step: 'balance', mode: 'final', persona: 'ddd-balance', blocked_by: [contractsMerge], check: `${CLI} balance final ${dir}` },
  );
  assert.equal(result.stop_at, 'handoff');
  assert.equal(new Set(result.tasks.map((task) => task.id)).size, 13);
});

test('a workspace with all 10 steps done plans only the final balance pass', (t) => {
  const dir = workspace(t, () => 'done');
  const result = planJson(dir);
  assert.deepEqual(result.tasks.map((task) => [task.step, task.mode]), [['balance', 'final']]);
  assert.equal(result.stop_at, 'handoff');
});

test('status mode queues no task and reports the 10 step statuses', (t) => {
  const dir = workspace(t, doneThrough('strategize'));
  const result = planJson(dir, '--mode', 'status');
  assert.deepEqual(result.tasks, []);
  assert.deepEqual(result.statuses.map((row) => [row.step, row.status]), STEPS.map((step, i) => [step, i <= 3 ? 'done' : 'pending']));
  assert.equal(result.next_step, 'connect');
  assert.equal(typeof result.open_decisions, 'number');
  assert.equal(typeof result.blocking_questions, 'number');
});

test('next mode on a missing workspace plans only understand', (t) => {
  const dir = path.join(tempRoot(t), 'ddd');
  assertSequential(planJson(dir, '--mode', 'next'), dir, ['understand']);
});

test('next mode at step 08 plans only the 3 define context tasks and the define merge', (t) => {
  const dir = workspace(t, doneThrough('balance'));
  const result = planJson(dir, '--mode', 'next');
  assert.equal(result.tasks.length, 4);
  assertFanout(result.tasks, dir, 'define', null);
});

test('strategic mode on a missing workspace plans steps 01 to 04', (t) => {
  const dir = path.join(tempRoot(t), 'ddd');
  const result = planJson(dir, '--mode', 'strategic');
  assertSequential(result, dir, ['understand', 'discover', 'decompose', 'strategize']);
  assert.equal(result.stop_at, 'gate-1');
});

test('strategic mode on a workspace done through 04 plans nothing', (t) => {
  const dir = workspace(t, doneThrough('strategize'));
  const result = planJson(dir, '--mode', 'strategic');
  assert.deepEqual(result.tasks, []);
  assert.equal(result.stop_at, 'gate-1');
});

test('from:connect plans connect, organise and balance and stops at gate 2', (t) => {
  const dir = workspace(t, () => 'done');
  const result = planJson(dir, '--mode', 'from:connect');
  assertSequential(result, dir, ['connect', 'organise', 'balance']);
  assert.equal(result.stop_at, 'gate-2');
});

test('from:bogus exits non-zero and names the invalid step', (t) => {
  const dir = workspace(t, () => 'done');
  const run = plan(dir, '--mode', 'from:bogus');
  assert.notEqual(run.status, 0);
  assert.match(run.stderr, /bogus/);
});

test('the text plan lists each task and the stop gate', (t) => {
  const dir = workspace(t, doneThrough('strategize'));
  const run = plan(dir);
  assert.equal(run.status, 0, run.stderr);
  assert.match(run.stdout, /connect/);
  assert.match(run.stdout, /ddd-organise/);
  assert.match(run.stdout, /gate-2/);
});
