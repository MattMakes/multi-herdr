import assert from 'node:assert/strict';
import path from 'node:path';
import { test } from 'node:test';
import { runMain, workspace } from './fixtures.mjs';
import { prefill } from './scenarios.mjs';

const USAGE = 'usage: ddd define prefill [ddd_dir] [--write] [--context [ID ...]] [--mode {interactive,auto}] [--depth {light,standard,deep}] [--print] [--json]';

test('prefill exits 1 on an unknown context id', (t) => {
  const run = runMain(t, prefill.main, [workspace(t), '--context', 'zeta', 'alpha']);
  assert.deepEqual([run.code, run.stderr], [1, "error: unknown context id(s) ['alpha', 'zeta']; known: ['subscriptions', 'billing', 'fulfilment']\n"]);
});

test('prefill exits 1 on a missing workspace', (t) => {
  const missing = path.join(path.dirname(workspace(t)), 'absent');
  const run = runMain(t, prefill.main, [missing]);
  assert.deepEqual([run.code, run.stderr], [1, `error: ${missing} does not exist\n`]);
});

test('prefill exits 2 on an invalid choice', (t) => {
  const run = runMain(t, prefill.main, ['--depth', 'huge']);
  assert.deepEqual([run.code, run.stderr], [2, `${USAGE}\nddd define prefill: error: argument --depth: invalid choice: 'huge' (choose from 'light', 'standard', 'deep')\n`]);
});

test('prefill --help prints the usage', (t) => {
  assert.deepEqual(runMain(t, prefill.main, ['-h']), { code: 0, stdout: `${USAGE}\n`, stderr: '' });
});
