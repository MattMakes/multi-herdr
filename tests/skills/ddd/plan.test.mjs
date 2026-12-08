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

const removeDir = (dir) => () => fs.rmSync(dir, { recursive: true, force: true });

function tempRoot(t) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'ddd-plan-'));
  t.after(removeDir(root));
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

const singleShape = (task) => ({ mode: task.mode, persona: task.persona, check: task.check, blocked_by: task.blocked_by });
const expectedSingle = (dir, step, blockedBy) => ({ mode: 'single', persona: `ddd-${step}`, check: validateCheck(dir, step), blocked_by: blockedBy });
const priorIds = (tasks) => tasks.map((task, i) => (i === 0 ? [] : [tasks[i - 1].id]));

const expectedSingleAt = (dir, blockers) => (step, i) => expectedSingle(dir, step, blockers[i]);

function assertSequential(result, dir, steps) {
  assert.deepEqual(stepsOf(result), steps);
  assert.deepEqual(result.tasks.map(singleShape), steps.map(expectedSingleAt(dir, priorIds(result.tasks))));
}

const ofStep = (step, mode) => (task) => task.step === step && task.mode === mode;
const contextShape = (task) => ({ context: task.context, persona: task.persona, blocked_by: task.blocked_by, check: task.check });
const expectedContext = (dir, step, blocker) => (context) => ({
  context, persona: `ddd-${step}`, blocked_by: blocker ? [blocker] : [], check: `${CLI} ${step} check-context ${dir} --context ${context}`,
});

function assertFanout(tasks, dir, step, blocker) {
  const contextTasks = tasks.filter(ofStep(step, 'context'));
  assert.deepEqual(contextTasks.map(contextShape), CONTEXTS.map(expectedContext(dir, step, blocker)));
  const merge = tasks.find(ofStep(step, 'merge'));
  const expectedMerge = { persona: `ddd-${step}`, blocked_by: contextTasks.map((task) => task.id), check: validateCheck(dir, step) };
  assert.deepEqual({ persona: merge.persona, blocked_by: merge.blocked_by, check: merge.check }, expectedMerge);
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

test('a workspace done through 07 chains the 08, 09 and 10 fan-outs through their merge tasks', (t) => {
  const dir = workspace(t, doneThrough('balance'));
  const { tasks } = planJson(dir);
  const defineMerge = assertFanout(tasks, dir, 'define', null);
  const codeMerge = assertFanout(tasks, dir, 'code', defineMerge);
  assertFanout(tasks, dir, 'contracts', codeMerge);
  assert.equal(new Set(tasks.map((task) => task.id)).size, 13);
});

const finalShape = (task) => ({ step: task.step, mode: task.mode, persona: task.persona, blocked_by: task.blocked_by, check: task.check });

test('a workspace done through 07 ends with the final balance pass blocked by the contracts merge', (t) => {
  const dir = workspace(t, doneThrough('balance'));
  const result = planJson(dir);
  const contractsMerge = result.tasks.find(ofStep('contracts', 'merge')).id;
  const expected = { step: 'balance', mode: 'final', persona: 'ddd-balance', blocked_by: [contractsMerge], check: `${CLI} balance final ${dir}` };
  assert.deepEqual(finalShape(result.tasks.at(-1)), expected);
  assert.equal(result.stop_at, 'handoff');
});

const allDone = () => 'done';
const stepAndMode = (task) => [task.step, task.mode];

test('a workspace with all 10 steps done plans only the final balance pass', (t) => {
  const result = planJson(workspace(t, allDone));
  assert.deepEqual(result.tasks.map(stepAndMode), [['balance', 'final']]);
  assert.equal(result.stop_at, 'handoff');
});

const statusRow = (statusOf) => (step, i) => ({ step, status: statusOf(step, i) });

test('status mode queues no task and reports the 10 step statuses', (t) => {
  const dir = workspace(t, doneThrough('strategize'));
  const result = planJson(dir, '--mode', 'status');
  assert.deepEqual(result.tasks, []);
  assert.deepEqual(result.statuses, STEPS.map(statusRow(doneThrough('strategize'))));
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
