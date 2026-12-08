import assert from 'node:assert/strict';
import path from 'node:path';
import { test } from 'node:test';
import { main } from '../../../../../skills/ddd-orchestrate/scripts/steps/ddd-strategize/lint.mjs';
import { capture, golden, transcript, workspace } from './harness.mjs';

function runIn(t, name) {
  const dir = workspace(t, name);
  return transcript(capture(t, main, [dir]), dir);
}

function enterParent(t, dir) {
  const before = process.cwd();
  t.after(() => process.chdir(before));
  process.chdir(path.dirname(dir));
}

test('strategize lint reports the mealkit fixture with 1 warning', t => {
  assert.equal(runIn(t, 'mealkit'), golden('lint-mealkit'));
});

test('strategize lint reports every classification, score and coverage fault', t => {
  assert.equal(runIn(t, 'lint-faults'), golden('lint-faults'));
});

test('strategize lint turns the decisive core warning into a note when organise has a note', t => {
  assert.equal(runIn(t, 'lint-noted'), golden('lint-noted'));
});

test('strategize lint warns when no subdomain is core and counts rationale code points', t => {
  assert.equal(runIn(t, 'lint-no-core'), golden('lint-no-core'));
});

test('strategize lint returns 1 when classifications is empty', t => {
  assert.equal(runIn(t, 'lint-empty'), golden('lint-empty'));
});

test('strategize lint returns 1 when strategize.json is missing', t => {
  assert.equal(runIn(t, 'no-strategize'), golden('lint-missing'));
});

test('strategize lint prints invalid JSON in strategize.json on stdout', t => {
  assert.equal(runIn(t, 'bad-strategize'), golden('lint-bad-strategize'));
});

test('strategize lint prints invalid JSON in decompose.json on stderr', t => {
  assert.equal(runIn(t, 'bad-decompose'), golden('lint-bad-decompose'));
});

test('strategize lint reads ./ddd when no workspace is given', t => {
  const dir = workspace(t, 'mealkit');
  enterParent(t, dir);
  assert.equal(transcript(capture(t, main, []), dir), golden('lint-mealkit'));
});

test('strategize lint -h prints the help', t => {
  assert.equal(transcript(capture(t, main, ['x', '-h']), '<none>'), golden('lint-help'));
});
