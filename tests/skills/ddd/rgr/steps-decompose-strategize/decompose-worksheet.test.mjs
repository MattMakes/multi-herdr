import assert from 'node:assert/strict';
import { test } from 'node:test';
import { main } from '../../../../../skills/ddd-orchestrate/scripts/steps/ddd-decompose/worksheet.mjs';
import { capture, golden, transcript, workspace } from './harness.mjs';

function runIn(t, name, flags) {
  const dir = workspace(t, name);
  return transcript(capture(t, main, [dir, ...flags]), dir);
}

const runArgs = (t, args) => transcript(capture(t, main, args), process.cwd());

test('decompose worksheet prints the mealkit boundary worksheet', t => {
  assert.equal(runIn(t, 'mealkit', []), golden('worksheet-mealkit'));
});

test('decompose worksheet --json prints the mealkit signals', t => {
  assert.equal(runIn(t, 'mealkit', ['--json']), golden('worksheet-mealkit-json'));
});

test('decompose worksheet gives a hint for each kind of external and existing system', t => {
  assert.equal(runIn(t, 'worksheet-rich', []), golden('worksheet-rich'));
});

test('decompose worksheet --json lists the policies, lanes and hints of the rich case', t => {
  assert.equal(runIn(t, 'worksheet-rich', ['--json']), golden('worksheet-rich-json'));
});

test('decompose worksheet assumes 1 to 3 deployables when no scale target exists', t => {
  assert.equal(runIn(t, 'scale-none', []), golden('worksheet-scale-none'));
});

test('decompose worksheet returns 2 when discover.json is missing', t => {
  assert.equal(runIn(t, 'no-discover', []), golden('worksheet-no-discover'));
});

test('decompose worksheet returns 2 on invalid JSON in discover.json', t => {
  assert.equal(runIn(t, 'bad-discover', []), golden('worksheet-bad-discover'));
});

test('decompose worksheet throws on invalid JSON in manifest.json', t => {
  const dir = workspace(t, 'bad-manifest');
  assert.throws(capture.bind(null, t, main, [dir]), SyntaxError);
});

test('decompose worksheet -h prints the help', t => {
  assert.equal(runArgs(t, ['--help']), golden('worksheet-help'));
});

test('decompose worksheet returns 2 without a workspace argument', t => {
  assert.equal(runArgs(t, []), golden('worksheet-no-dir'));
});

test('decompose worksheet returns 2 on a second positional argument', t => {
  assert.equal(runArgs(t, ['a', 'b']), golden('worksheet-two-dirs'));
});

test('decompose worksheet returns 2 on an unknown flag', t => {
  assert.equal(runArgs(t, ['--nope', 'a']), golden('worksheet-unknown-flag'));
});

test('decompose worksheet returns 2 on a flag with a value', t => {
  assert.equal(runArgs(t, ['--json=1', 'a']), golden('worksheet-flag-value'));
});

test('decompose worksheet reads a dash argument after -- as the workspace', t => {
  assert.equal(runArgs(t, ['--', '-x']), golden('worksheet-dash-dir'));
});
