import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { SCRIPTS } from './paths.mjs';

const CONFIG = path.join(SCRIPTS, '.static-analysisrc.json');
const UPSTREAM_LINK = path.join(path.dirname(fileURLToPath(import.meta.url)), 'upstream', '.static-analysisrc.json');

const COMMITTED = {
  abcScore: 548.2,
  cyclomaticComplexity: 156,
  essentialComplexity: 16,
  globalDataComplexity: 8,
  halsteadDifficulty: 98.52,
  halsteadEffort: 1949873.81,
  halsteadVolume: 27460.3,
  maintainabilityIndex: -1,
  moduleDesignComplexity: 104,
  peakLiveVariables: 67,
  scopeDepthRatio: 4.09,
  scopeDepthWeightedLoc: 1231,
  specifiedDataComplexity: 8,
  variableSpan: 431,
};

const thresholds = () => JSON.parse(fs.readFileSync(CONFIG, 'utf8')).thresholds;
const levels = ([metric, level]) => ['warn', 'error'].map((key) => ({ metric, key, value: level[key], lowerIsBad: level.lowerIsBad }));
const loosened = ({ metric, value, lowerIsBad }) => (lowerIsBad ? value < COMMITTED[metric] : value > COMMITTED[metric]);
const describeLevel = ({ metric, key, value }) => `${metric}.${key} ${value} is looser than ${COMMITTED[metric]}`;

test('the copied-file config sets only the committed metrics', () => {
  assert.deepEqual(Object.keys(thresholds()).sort(), Object.keys(COMMITTED).sort());
});

test('no copied-file threshold is looser than the committed ratchet', () => {
  const looser = Object.entries(thresholds()).flatMap(levels).filter(loosened).map(describeLevel);
  assert.deepEqual(looser, []);
});

test('the upstream tests use the same config file', () => {
  assert.equal(fs.realpathSync(UPSTREAM_LINK), fs.realpathSync(CONFIG));
});
