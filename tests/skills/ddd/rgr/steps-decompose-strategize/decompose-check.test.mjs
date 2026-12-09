import assert from 'node:assert/strict';
import { test } from 'node:test';
import { main } from '../../../../../skills/ddd-orchestrate/scripts/steps/ddd-decompose/check.mjs';
import { capture, golden, maskStamp, producedAt, secondsNow, transcript, workspace, written } from './harness.mjs';

const DECOMPOSE = '03-decompose/decompose.json';

function runIn(t, name, flags) {
  const dir = workspace(t, name);
  return { dir, text: transcript(capture(t, main, [dir, ...flags]), dir) };
}

const runArgs = (t, args) => transcript(capture(t, main, args), process.cwd());

function withFile(run, rel) {
  return `${run.text}=== ${rel}\n${written(run.dir, rel)}`;
}

test('decompose check reports the mealkit fixture with 1 warning and 2 notes', t => {
  assert.equal(runIn(t, 'mealkit', []).text, golden('check-mealkit'));
});

test('decompose check --json prints the mealkit result object', t => {
  assert.equal(runIn(t, 'mealkit', ['--json']).text, golden('check-mealkit-json'));
});

test('decompose check reports every ownership, relationship, note and scale fault', t => {
  assert.equal(runIn(t, 'check-faults', []).text, golden('check-faults'));
});

test('decompose check --json lists the matrix, orphans, duplicates and straddling aggregates of the faults', t => {
  assert.equal(runIn(t, 'check-faults', ['--json']).text, golden('check-faults-json'));
});

test('decompose check without discover.json skips the orphan line and the timestamp check', t => {
  assert.equal(runIn(t, 'no-discover', []).text, golden('check-no-discover'));
});

test('decompose check notes a context count outside the band of a 4 to 9 deployable target', t => {
  assert.equal(runIn(t, 'scale-mid', []).text, golden('check-scale-mid'));
});

test('decompose check accepts a context count equal to the deployable floor', t => {
  assert.equal(runIn(t, 'scale-floor', []).text, golden('check-scale-floor'));
});

test('decompose check --write-map draws separate-ways dashed and marks mutual patterns', t => {
  assert.equal(withFile(runIn(t, 'map-patterns', ['--write-map', '--json']), DECOMPOSE), golden('check-write-map-patterns'));
});

test('decompose check assumes 1 to 3 deployables when no scale target exists', t => {
  assert.equal(runIn(t, 'scale-none', []).text, golden('check-scale-none'));
});

test('decompose check --write-map patches context_map_mermaid in place', t => {
  assert.equal(withFile(runIn(t, 'mealkit', ['--write-map']), DECOMPOSE), golden('check-write-map'));
});

test('decompose check --write-map re-dumps the file when the key is not a string', t => {
  assert.equal(withFile(runIn(t, 'map-missing', ['--write-map', '--json']), DECOMPOSE), golden('check-write-map-redump'));
});

test('decompose check --stamp sets produced_at to now and clears the staleness warning', t => {
  const since = secondsNow();
  const run = runIn(t, 'mealkit', ['--stamp']);
  const stamp = producedAt(run.dir, DECOMPOSE);
  assert.match(stamp, /^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$/);
  assert.equal(stamp >= since, true);
  assert.equal(maskStamp(withFile(run, DECOMPOSE), stamp), golden('check-stamp'));
});

test('decompose check --sync-glossary appends the missing context terms', t => {
  assert.equal(withFile(runIn(t, 'mealkit', ['--sync-glossary']), 'glossary.md'), golden('check-sync-glossary'));
});

test('decompose check --sync-glossary creates glossary.md when it is missing', t => {
  assert.equal(withFile(runIn(t, 'no-glossary', ['--sync-glossary']), 'glossary.md'), golden('check-sync-glossary-new'));
});

test('decompose check --sync-glossary adds nothing on a second run', t => {
  const dir = workspace(t, 'mealkit');
  capture(t, main, [dir, '--sync-glossary']);
  assert.equal(transcript(capture(t, main, [dir, '--sync-glossary']), dir), golden('check-sync-glossary-again'));
});

test('decompose check returns 2 when decompose.json is missing', t => {
  assert.equal(runIn(t, 'empty', []).text, golden('check-missing'));
});

test('decompose check returns 2 on invalid JSON in decompose.json', t => {
  assert.equal(runIn(t, 'bad-decompose', []).text, golden('check-bad-decompose'));
});

test('decompose check returns 2 on invalid JSON in understand.json', t => {
  assert.equal(runIn(t, 'bad-understand', []).text, golden('check-bad-understand'));
});

test('decompose check -h prints the help', t => {
  assert.equal(runArgs(t, ['-h']), golden('check-help'));
});

test('decompose check returns 2 without a workspace argument', t => {
  assert.equal(runArgs(t, []), golden('check-no-dir'));
});

test('decompose check returns 2 on a second positional argument', t => {
  assert.equal(runArgs(t, ['a', 'b']), golden('check-two-dirs'));
});

test('decompose check returns 2 on an unknown flag', t => {
  assert.equal(runArgs(t, ['--nope', 'a']), golden('check-unknown-flag'));
});

test('decompose check returns 2 on an ambiguous flag prefix', t => {
  assert.equal(runArgs(t, ['--s', 'a']), golden('check-ambiguous-flag'));
});

test('decompose check returns 2 on a flag with a value', t => {
  assert.equal(runArgs(t, ['--json=1', 'a']), golden('check-flag-value'));
});

test('decompose check accepts a unique flag prefix', t => {
  assert.equal(runIn(t, 'mealkit', ['--js']).text, golden('check-mealkit-json'));
});

test('decompose check reads a dash argument after -- as the workspace', t => {
  assert.equal(runArgs(t, ['--', '-x']), golden('check-dash-dir'));
});
