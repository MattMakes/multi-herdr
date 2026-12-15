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

const OWN_OF = {
  define: (ctx) => [`08-define/contexts/${ctx}.json`, `08-define/contexts/${ctx}.md`],
  code: (ctx) => [`09-code/contexts/${ctx}.json`, `09-code/contexts/${ctx}.md`, `09-code/${ctx}/`, `09-code/.prefill/${ctx}.md`],
  contracts: (ctx) => [`10-contracts/contexts/${ctx}.json`, `10-contracts/contexts/${ctx}.md`],
};
const FOLDER_OF = { define: '08-define', code: '09-code', contracts: '10-contracts' };
const ownShape = (task) => ({ id: task.id, own: task.own });
const inDir = (dir) => (rel) => (rel.endsWith('/') ? `${path.join(dir, rel)}/` : path.join(dir, rel));
const expectedOwn = (dir, step) => (ctx) => ({ id: `${FOLDER_OF[step]}-${ctx}`, own: OWN_OF[step](ctx).map(inDir(dir)) });

const ownOf = (task) => task.own ?? [];
const isContextTask = (task) => task.mode === 'context';
const hasOwnKey = (task) => 'own' in task;
const assertStepOwn = (tasks, dir) => (step) =>
  assert.deepEqual(tasks.filter(ofStep(step, 'context')).map(ownShape), CONTEXTS.map(expectedOwn(dir, step)));

test('each fan-out context task names the files it owns, and no 2 context tasks of a step share a file', (t) => {
  const dir = workspace(t, doneThrough('balance'));
  const { tasks } = planJson(dir);
  ['define', 'code', 'contracts'].forEach(assertStepOwn(tasks, dir));
  const owned = tasks.flatMap(ownOf);
  assert.equal(new Set(owned).size, owned.length);
  assert.equal(tasks.filter(hasOwnKey).every(isContextTask), true);
});

test('the text plan prints the --own flags of each context task', (t) => {
  const dir = workspace(t, doneThrough('balance'));
  const run = plan(dir, '--mode', 'next');
  assert.equal(run.status, 0, run.stderr);
  const own = OWN_OF.define('billing').map((rel) => `--own ${path.join(dir, rel)}`).join(' ');
  assert.ok(run.stdout.includes(`08-define-billing: ${own}`), run.stdout);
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

const USAGE = 'usage: ddd plan <dir> [--mode full|next|strategic|from:<step>|status] [--json]';
const usageError = (message) => `${USAGE}\nddd plan: error: ${message}\n`;

function assertExit(run, status, stderr) {
  assert.equal(run.status, status, run.stderr + run.stdout);
  assert.equal(run.stderr, stderr);
}

function runCli(...args) {
  return spawnSync(process.execPath, [BIN, 'plan', ...args], { encoding: 'utf8' });
}

test('-h prints the usage line and exits 0', () => {
  const run = runCli('-h');
  assert.equal(run.status, 0, run.stderr);
  assert.equal(run.stdout, `${USAGE}\n`);
});

test('--help prints the usage line and exits 0', () => {
  const run = runCli('--help');
  assert.equal(run.status, 0, run.stderr);
  assert.equal(run.stdout, `${USAGE}\n`);
});

test('--mode with no value exits 2 and says it expects a value', () => {
  assertExit(runCli('ddd', '--mode'), 2, usageError('--mode expects a value'));
});

test('an unknown flag exits 2 and names the argument', () => {
  assertExit(runCli('ddd', '--bogus'), 2, usageError('unrecognized argument: --bogus'));
});

test('a second directory exits 2 and names the argument', () => {
  assertExit(runCli('ddd', 'other'), 2, usageError('unrecognized argument: other'));
});

test('no directory exits 2 and says the directory is required', () => {
  assertExit(runCli('--json'), 2, usageError('the following arguments are required: dir'));
});

test('an unknown mode exits 2 and names the mode', () => {
  assertExit(runCli('ddd', '--mode', 'bogus'), 2, usageError("invalid mode 'bogus'"));
});

test('from: with an unknown step exits 2 and lists the valid steps', () => {
  const expected = `ddd plan: error: invalid step 'bogus' in --mode from:bogus (choose from ${STEPS.join(', ')})\n`;
  assertExit(runCli('ddd', '--mode', 'from:bogus'), 2, expected);
});

test('--mode=status plans the same as --mode status', (t) => {
  const dir = workspace(t, doneThrough('strategize'));
  assert.deepEqual(planJson(dir, '--mode=status'), planJson(dir, '--mode', 'status'));
});

test('a manifest that is not JSON exits 1 and names the manifest', (t) => {
  const dir = workspace(t, allDone);
  const manifest = path.join(dir, 'manifest.json');
  fs.writeFileSync(manifest, '{');
  assertExit(plan(dir), 1, `ddd plan: error: ${manifest} is not valid JSON\n`);
});

function withoutContexts(dir) {
  const file = path.join(dir, '03-decompose', 'decompose.json');
  const decompose = JSON.parse(fs.readFileSync(file, 'utf8'));
  decompose.bounded_contexts = [{ name: 'no id' }];
  fs.writeFileSync(file, JSON.stringify(decompose));
  return file;
}

test('a fan-out step with no bounded context ids exits 1 and names decompose.json', (t) => {
  const dir = workspace(t, doneThrough('balance'));
  const file = withoutContexts(dir);
  const expected = `ddd plan: error: ${file} has no bounded_contexts[]; steps 08 to 10 fan out per bounded context\n`;
  assertExit(plan(dir), 1, expected);
});

const skipping = (skipped) => (step, i) => (step === skipped ? 'skipped' : doneThrough('strategize')(step, i));

test('full mode leaves a skipped step out of the plan', (t) => {
  const dir = workspace(t, skipping('organise'));
  assert.deepEqual(stepsOf(planJson(dir)), ['connect', 'balance']);
});

test('a step entry with no status reads as pending', (t) => {
  const dir = workspace(t, (step) => (step === 'understand' ? undefined : 'done'));
  const result = planJson(dir, '--mode', 'status');
  assert.deepEqual(result.statuses[0], { step: 'understand', status: 'pending' });
  assert.equal(result.next_step, 'understand');
});

test('next mode with all 10 steps done plans only the final balance pass', (t) => {
  const result = planJson(workspace(t, allDone), '--mode', 'next');
  assert.deepEqual(result.tasks.map(stepAndMode), [['balance', 'final']]);
  assert.equal(result.next_step, 'balance');
});

function withFinalBalance(dir) {
  fs.mkdirSync(path.join(dir, '07-balance'), { recursive: true });
  fs.writeFileSync(path.join(dir, '07-balance', 'balance-final.json'), '{}');
  return dir;
}

test('a workspace with run 2 done plans nothing and has no next step', (t) => {
  const result = planJson(withFinalBalance(workspace(t, allDone)));
  assert.deepEqual(result.tasks, []);
  assert.equal(result.next_step, null);
  assert.equal(result.stop_at, 'handoff');
});

test('status mode with all 10 steps done stops at the handoff', (t) => {
  assert.equal(planJson(workspace(t, allDone), '--mode', 'status').stop_at, 'handoff');
});

function addQuestions(dir, questions) {
  const file = path.join(dir, '01-understand', 'understand.json');
  const doc = JSON.parse(fs.readFileSync(file, 'utf8'));
  doc.open_questions = [...(doc.open_questions ?? []), ...questions];
  fs.writeFileSync(file, JSON.stringify(doc));
}

test('blocking_questions counts only the open questions marked blocking', (t) => {
  const dir = workspace(t, allDone);
  const before = planJson(dir).blocking_questions;
  addQuestions(dir, [{ q: 'a', blocking: true }, { q: 'b', blocking: false }, 'c', { q: 'd', blocking: true }]);
  assert.equal(planJson(dir).blocking_questions, before + 2);
});

test('the text plan of an empty queue says there is no task', (t) => {
  const run = plan(workspace(t, doneThrough('strategize')), '--mode', 'status');
  assert.equal(run.status, 0, run.stderr);
  assert.match(run.stdout, /\n\nno tasks to queue\n\nstop at: gate-2\n/);
});

const textPlan = (dir) => [
  `ddd plan ${dir} (mode full)`,
  'next: understand',
  '',
  'id             step        mode    persona         blocked_by',
  '01-understand  understand  single  ddd-understand  -',
  '02-discover    discover    single  ddd-discover    01-understand',
  '03-decompose   decompose   single  ddd-decompose   02-discover',
  '04-strategize  strategize  single  ddd-strategize  03-decompose',
  '',
  'stop at: gate-1',
  'open decisions: 0, blocking questions: 0',
  '',
].join('\n');

test('the text plan pads each column to its widest cell', (t) => {
  const dir = path.join(tempRoot(t), 'ddd');
  const run = plan(dir);
  assert.equal(run.status, 0, run.stderr);
  assert.equal(run.stdout, textPlan(dir));
});
