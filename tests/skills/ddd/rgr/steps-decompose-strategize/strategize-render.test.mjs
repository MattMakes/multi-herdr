import assert from 'node:assert/strict';
import path from 'node:path';
import { test } from 'node:test';
import { main } from '../../../../../skills/ddd-orchestrate/scripts/steps/ddd-strategize/render.mjs';
import { capture, exists, golden, maskStamp, producedAt, secondsNow, transcript, workspace, written } from './harness.mjs';

const CHART = '04-strategize/core-domain-chart.md';
const STRATEGIZE = '04-strategize/strategize.json';

function runIn(t, name, flags) {
  const dir = workspace(t, name);
  return { dir, text: transcript(capture(t, main, [dir, ...flags]), dir) };
}

function withFile(run, rel) {
  return `${run.text}=== ${rel}\n${written(run.dir, rel)}`;
}

function enterParent(t, dir) {
  const before = process.cwd();
  t.after(() => process.chdir(before));
  process.chdir(path.dirname(dir));
}

test('strategize render --stdout prints the mealkit chart', t => {
  assert.equal(runIn(t, 'mealkit', ['--stdout']).text, golden('render-mealkit'));
});

test('strategize render --stdout prints every optional section, nudge and adapter', t => {
  assert.equal(runIn(t, 'render-rich', ['--stdout']).text, golden('render-rich'));
});

test('strategize render --styled adds a class to each typed point', t => {
  assert.equal(runIn(t, 'render-rich', ['--stdout', '--styled']).text, golden('render-rich-styled'));
});

test('strategize render works with strategize.json alone', t => {
  assert.equal(runIn(t, 'render-bare', ['--stdout']).text, golden('render-bare'));
});

test('strategize render falls back to the project title when no name exists', t => {
  assert.equal(runIn(t, 'render-untitled', ['--stdout']).text, golden('render-untitled'));
});

test('strategize render writes core-domain-chart.md by default', t => {
  assert.equal(withFile(runIn(t, 'mealkit', []), CHART), golden('render-write'));
});

test('strategize render --out writes the chart to the given path', t => {
  const dir = workspace(t, 'mealkit');
  const out = path.join(dir, 'chart.md');
  const text = transcript(capture(t, main, ['--out', out, dir]), dir);
  assert.equal(`${text}=== chart.md\n${written(dir, 'chart.md')}`, golden('render-out'));
});

test('strategize render --out without a value writes the default chart', t => {
  assert.equal(withFile(runIn(t, 'mealkit', ['--out']), CHART), golden('render-write'));
});

test('strategize render --update-json stores chart_mermaid and stamps produced_at', t => {
  const since = secondsNow();
  const run = runIn(t, 'mealkit', ['--update-json', '--stdout']);
  const stamp = producedAt(run.dir, STRATEGIZE);
  assert.match(stamp, /^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$/);
  assert.equal(stamp >= since, true);
  assert.equal(maskStamp(withFile(run, STRATEGIZE), stamp), golden('render-update-json'));
});

test('strategize render returns 2 when strategize.json is missing', t => {
  const run = runIn(t, 'render-missing', []);
  assert.equal(exists(run.dir, CHART), false);
  assert.equal(run.text, golden('render-missing'));
});

test('strategize render returns 2 on invalid JSON in strategize.json', t => {
  assert.equal(runIn(t, 'bad-strategize', []).text, golden('render-bad-strategize'));
});

test('strategize render returns 2 on invalid JSON in discover.json', t => {
  assert.equal(runIn(t, 'bad-discover', []).text, golden('render-bad-discover'));
});

test('strategize render reads ./ddd when no workspace is given', t => {
  const dir = workspace(t, 'mealkit');
  enterParent(t, dir);
  assert.equal(transcript(capture(t, main, ['--stdout']), dir), golden('render-mealkit'));
});

test('strategize render -h prints the help', t => {
  assert.equal(transcript(capture(t, main, ['-h']), '<none>'), golden('render-help'));
});
