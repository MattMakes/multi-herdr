import assert from 'node:assert/strict';
import path from 'node:path';
import { test } from 'node:test';
import { runGates } from '../../../../../skills/ddd-orchestrate/scripts/lib/review.mjs';
import { runDdd, workspaceCopy, workspaceWith } from './workspace.mjs';

const USAGE = 'usage: ddd validate [dir] [--step <name>] [--status] [--strict] [--json] [--no-notes]';
const wrongStep = (doc) => { doc.step = 'coding'; };

test('cli: validate on the fixture exits 0 and ends with RESULT: OK', (t) => {
  const run = runDdd(['validate', workspaceCopy(t)]);
  assert.deepEqual([run.status, run.stderr], [0, '']);
  assert.match(run.stdout, /\nRESULT: OK\n$/);
});

test('cli: validate --strict exits 1 on a warning', (t) => {
  const run = runDdd(['validate', workspaceCopy(t), '--strict']);
  assert.equal(run.status, 1);
  assert.match(run.stdout, /\nRESULT: FAIL\n$/);
});

test('cli: validate exits 1 on an error', (t) => {
  const run = runDdd(['validate', workspaceWith(t, [['code', wrongStep]])]);
  assert.equal(run.status, 1);
  assert.match(run.stdout, /\[code\] envelope\.step is 'coding', expected 'code'/);
});

test('cli: validate --json prints the report fields', (t) => {
  const dir = workspaceCopy(t);
  const report = JSON.parse(runDdd(['validate', dir, '--json']).stdout);
  assert.deepEqual(Object.keys(report), ['ddd_dir', 'ok', 'errors', 'warnings', 'info', 'steps']);
  assert.equal(report.ddd_dir, path.resolve(dir));
});

test('cli: validate --step prints the step line', (t) => {
  const run = runDdd(['validate', workspaceCopy(t), '--step', 'define']);
  assert.match(run.stdout, /^validated define: 0 error\(s\), 1 warning\(s\)$/m);
});

test('cli: validate --step on a missing artifact exits 1', (t) => {
  const run = runDdd(['validate', workspaceCopy(t), '--step=balance']);
  assert.equal(run.status, 1);
  assert.match(run.stdout, /^validated balance: artifact missing$/m);
});

test('cli: a usage error exits 2 with the usage line', () => {
  const run = runDdd(['validate', '--bogus']);
  assert.deepEqual([run.status, run.stdout, run.stderr], [2, '', `${USAGE}\nddd validate: error: unrecognized arguments: --bogus\n`]);
});

test('cli: validate --help exits 0 and prints the usage', () => {
  const run = runDdd(['validate', '--help']);
  assert.equal(run.status, 0);
  assert.ok(run.stdout.startsWith(`${USAGE}\n\n  dir `));
  assert.match(run.stdout, /Exit code 0 = no errors, 1 = errors \(or warnings with --strict\), 2 = usage\/IO problem\.\n$/);
});

test('cli: validate on a missing folder exits 2', (t) => {
  const dir = path.join(workspaceCopy(t), 'nowhere');
  const run = runDdd(['validate', dir]);
  assert.deepEqual([run.status, run.stdout, run.stderr], [2, '', `error: ${dir} does not exist (run ddd init or ddd-understand first)\n`]);
});

test('gates: the validate gate reports the fixture without writing', (t) => {
  const gates = runGates(workspaceCopy(t));
  assert.deepEqual([gates.validate.ok, gates.validate.errors, gates.validate.stale, gates.errors], [true, [], [], []]);
});

test('gates: a validate gate that throws is recorded as a gate error', (t) => {
  const dir = path.join(workspaceCopy(t), 'nowhere');
  const gates = runGates(dir);
  assert.equal(gates.validate, null);
  assert.deepEqual(gates.errors, [`validate gate could not be run: error: ${path.resolve(dir)} does not exist (run ddd init or ddd-understand first)`]);
});

test('gates: a failing validate gate is not ok', (t) => {
  const gates = runGates(workspaceWith(t, [['code', wrongStep]]));
  assert.deepEqual([gates.validate.ok, gates.validate.errors], [false, [['code', "code.step: 'coding' not in ['understand', 'discover', 'decompose', 'strategize', 'connect', 'organise', 'define', 'code']"], ['code', "envelope.step is 'coding', expected 'code'"]]]);
});
