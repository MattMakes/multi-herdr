import assert from 'node:assert/strict';
import { test } from 'node:test';
import { main } from '../../../../../skills/ddd-orchestrate/scripts/steps/ddd-connect/render.mjs';
import { capture, golden, transcript, workspace, written } from './harness.mjs';

const USAGE = 'usage: ddd connect render [-h] [--write-mermaid] [--write-md] [--check] [--quiet] [ddd_dir]\n';

function runIn(t, name, flags) {
  const dir = workspace(t, name);
  return { dir, text: transcript(capture(t, () => main([dir, ...flags])), dir) };
}

function usageError(message) {
  return { rc: 2, stdout: '', stderr: `${USAGE}ddd connect render: error: ${message}\n` };
}

test('connect render --write-mermaid rewrites connect.json and keeps every other key', t => {
  const run = runIn(t, 'connect-md-full', ['--write-mermaid']);
  assert.equal(`${run.text}=== connect.json\n${written(run.dir, '05-connect/connect.json')}`, golden('write-mermaid-full'));
});

test('connect render --write-md writes message-flows.md and prints its path', t => {
  const run = runIn(t, 'mealkit', ['--write-md']);
  assert.equal(`${run.text}=== message-flows.md\n${written(run.dir, '05-connect/message-flows.md')}`, golden('write-md-mealkit'));
});

test('connect render --check with --write-md writes the file and returns the lint code', t => {
  const run = runIn(t, 'connect-flow-steps', ['--write-md', '--check']);
  assert.equal(`${run.text}=== message-flows.md\n${written(run.dir, '05-connect/message-flows.md')}`, golden('write-md-check-flow-steps'));
});

test('connect render --quiet prints the same output as --check alone', t => {
  assert.equal(runIn(t, 'connect-messages', ['--check', '--quiet']).text, golden('check-messages'));
});

test('connect render accepts an unambiguous flag prefix', t => {
  assert.equal(runIn(t, 'connect-messages', ['--che']).text, golden('check-messages'));
});

test('connect render returns 2 when connect.json is missing', t => {
  const run = runIn(t, 'connect-missing', []);
  assert.equal(run.text, 'rc=2\n--- stdout\n--- stderr\nerror: <ddd>/05-connect/connect.json not found — draft connect.json first\n');
});

test('connect render rejects an ambiguous flag prefix', t => {
  assert.deepEqual(capture(t, () => main(['--write'])), usageError('ambiguous option: --write could match --write-mermaid, --write-md'));
});

test('connect render rejects an unknown flag', t => {
  assert.deepEqual(capture(t, () => main(['--bogus'])), usageError('unrecognized arguments: --bogus'));
});

test('connect render rejects a 2-letter flag prefix', t => {
  assert.deepEqual(capture(t, () => main(['-c'])), usageError('unrecognized arguments: -c'));
});

test('connect render rejects a second directory', t => {
  assert.deepEqual(capture(t, () => main(['one', 'two'])), usageError('unrecognized arguments: two'));
});

test('connect render treats an argument after -- as the directory', t => {
  const result = capture(t, () => main(['--', '--check']));
  assert.deepEqual([result.rc, result.stderr.endsWith('/--check/05-connect/connect.json not found — draft connect.json first\n')], [2, true]);
});

test('connect render --help prints the usage and the doc', t => {
  const result = capture(t, () => main(['-h']));
  assert.deepEqual([result.rc, result.stdout.startsWith(`${USAGE}\nRender and lint ddd/05-connect/connect.json`)], [0, true]);
});
