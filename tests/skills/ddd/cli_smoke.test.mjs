import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const REPO = path.resolve(HERE, '..', '..', '..');
const DDD = path.join(REPO, 'skills', 'ddd-orchestrate', 'scripts', 'bin', 'ddd.mjs');
const FIXTURE = path.join(HERE, 'fixtures', 'mealkit');
const STEPS = ['understand', 'discover', 'decompose', 'strategize', 'connect', 'organise', 'balance', 'define', 'code', 'contracts'];

function workspaceCopy(t) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'ddd-smoke-'));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  const dir = path.join(root, 'ddd');
  fs.cpSync(FIXTURE, dir, { recursive: true });
  return dir;
}

const firstWord = line => line.split(/\s+/)[0];
const isStep = word => STEPS.includes(word);
const statusRowSteps = stdout => stdout.split('\n').map(firstWord).filter(isStep);

test('validate --status lists the 10 steps in order and names the next step', t => {
  const dir = workspaceCopy(t);
  const run = spawnSync(process.execPath, [DDD, 'validate', dir, '--status'], { encoding: 'utf8' });
  assert.equal(run.status, 0, run.stderr + run.stdout);
  assert.deepEqual(statusRowSteps(run.stdout), STEPS);
  assert.match(run.stdout, /^next: \S+/m);
});
