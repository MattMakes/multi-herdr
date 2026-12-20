import assert from 'node:assert/strict';
import { test } from 'node:test';
import { main } from '../../../../../skills/ddd-orchestrate/scripts/steps/ddd-strategize/worksheet.mjs';
import { capture, golden, transcript, workspace } from './harness.mjs';

function runIn(t, name, flags) {
  const dir = workspace(t, name);
  return transcript(capture(t, main, [dir, ...flags]), dir);
}

const runArgs = (t, args) => transcript(capture(t, main, args), process.cwd());

test('strategize worksheet prints the mealkit sheets', t => {
  assert.equal(runIn(t, 'mealkit', []), golden('sworksheet-mealkit'));
});

test('strategize worksheet --json prints the mealkit signals', t => {
  assert.equal(runIn(t, 'mealkit', ['--json']), golden('sworksheet-mealkit-json'));
});

test('strategize worksheet links goals, impacts, deliverables and systems by link and by mention', t => {
  assert.equal(runIn(t, 'sworksheet-rich', []), golden('sworksheet-rich'));
});

test('strategize worksheet --json lists the hosts, stages and hits of the rich case', t => {
  assert.equal(runIn(t, 'sworksheet-rich', ['--json']), golden('sworksheet-rich-json'));
});

test('strategize worksheet prints unknown teams when no scale target exists', t => {
  assert.equal(runIn(t, 'scale-none', []), golden('sworksheet-scale-none'));
});

test('strategize worksheet returns 2 when decompose.json is missing', t => {
  assert.equal(runIn(t, 'no-decompose', []), golden('sworksheet-no-decompose'));
});

test('strategize worksheet returns 2 on invalid JSON in decompose.json', t => {
  assert.equal(runIn(t, 'bad-decompose', []), golden('sworksheet-bad-decompose'));
});

test('strategize worksheet returns 2 on invalid JSON in understand.json', t => {
  assert.equal(runIn(t, 'bad-understand', []), golden('sworksheet-bad-understand'));
});

test('strategize worksheet -h prints the help', t => {
  assert.equal(runArgs(t, ['-h']), golden('sworksheet-help'));
});

test('strategize worksheet returns 2 without a workspace argument', t => {
  assert.equal(runArgs(t, []), golden('sworksheet-no-dir'));
});

test('strategize worksheet returns 2 on a second positional argument', t => {
  assert.equal(runArgs(t, ['a', 'b']), golden('sworksheet-two-dirs'));
});

test('strategize worksheet returns 2 on an unknown flag', t => {
  assert.equal(runArgs(t, ['--nope', 'a']), golden('sworksheet-unknown-flag'));
});

test('strategize worksheet returns 2 on a flag with a value', t => {
  assert.equal(runArgs(t, ['--json=1', 'a']), golden('sworksheet-flag-value'));
});

test('strategize worksheet reads a dash argument after -- as the workspace', t => {
  assert.equal(runArgs(t, ['--', '-x']), golden('sworksheet-dash-dir'));
});
