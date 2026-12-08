import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { test } from 'node:test';
import { main } from '../../../../../skills/ddd-orchestrate/scripts/steps/ddd-organise/check.mjs';
import { DOC } from '../../../../../skills/ddd-orchestrate/scripts/steps/ddd-organise/organise-lib.mjs';
import { capture, golden, transcript, workspace } from './harness.mjs';

function checkRun(t, name) {
  const dir = workspace(t, name);
  return transcript(capture(t, () => main([dir])), dir);
}

test('organise check passes the mealkit fixture with 1 warning', t => {
  assert.equal(checkRun(t, 'mealkit'), golden('organise-mealkit'));
});

test('organise check reports every ownership, count and scale error', t => {
  assert.equal(checkRun(t, 'organise-errors'), golden('organise-errors'));
});

test('organise check reports every deployable, traffic and team warning', t => {
  assert.equal(checkRun(t, 'organise-warnings'), golden('organise-warnings'));
});

test('organise check warns when the manifest has no scale target', t => {
  assert.equal(checkRun(t, 'organise-no-scale'), golden('organise-no-scale'));
});

test('organise check throws when organise.json is missing', t => {
  const dir = workspace(t, 'organise-missing');
  assert.throws(() => main([dir]), { message: `error: ${path.join(dir, '06-organise/organise.json')} not found — write it first`, exitCode: 1 });
});

test('organise check throws on invalid JSON', t => {
  const dir = workspace(t, 'mealkit');
  const file = path.join(dir, '06-organise/organise.json');
  fs.writeFileSync(file, '{ nope');
  assert.throws(() => main([dir]), { message: new RegExp(`^error: invalid JSON in ${file}: `), exitCode: 1 });
});

test('organise check throws when the argument is not a directory', t => {
  assert.throws(() => main(['/no/such/ddd']), { message: 'error: /no/such/ddd is not a directory', exitCode: 1 });
});

test('organise check prints the doc and returns 2 without an argument', t => {
  assert.deepEqual(capture(t, () => main([])), { rc: 2, stdout: `${DOC}\n`, stderr: '' });
});

test('organise check --help prints the doc and returns 0', t => {
  assert.deepEqual(capture(t, () => main(['--help'])), { rc: 0, stdout: DOC, stderr: '' });
});
