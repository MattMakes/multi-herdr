import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { SCRIPTS } from './paths.mjs';

const CONFIG = path.join(SCRIPTS, '.static-analysisrc.json');
const UPSTREAM_LINK = path.join(path.dirname(fileURLToPath(import.meta.url)), 'upstream', '.static-analysisrc.json');

const COMMITTED = {
  abcScore: 347.48,
  cyclomaticComplexity: 99,
  essentialComplexity: 15,
  globalDataComplexity: 8,
  halsteadDifficulty: 56.86,
  halsteadEffort: 685314.96,
  halsteadVolume: 16566.04,
  maintainabilityIndex: 10.89,
  moduleDesignComplexity: 73,
  peakLiveVariables: 34,
  scopeDepthRatio: 4.09,
  scopeDepthWeightedLoc: 379,
  specifiedDataComplexity: 6,
  variableSpan: 251,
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
