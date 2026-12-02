import assert from 'node:assert/strict';
import { test } from 'node:test';
import { readFileSync } from 'node:fs';
import { colorIndex } from '../ui/format.js';
import { contrast, deltaE2000 } from './color-math.mjs';

const PALETTE_SIZE = 21;
const MIN_DELTA_E = 20;
const MIN_CONTRAST = 3;
const BACKGROUNDS = ['bg', 'raised', 'panel', 'control'];
const CSS = readFileSync(new URL('../ui/styles.css', import.meta.url), 'utf8');
const [DARK_BLOCK, LIGHT_BLOCK] = CSS.split('[data-theme=light]');

const tokensOf = block => Object.fromEntries([...block.matchAll(/--([a-z0-9-]+):\s*(#[0-9a-f]{6})\b/g)].map(m => [m[1], m[2]]));
const THEMES = { dark: tokensOf(DARK_BLOCK), light: tokensOf(LIGHT_BLOCK) };
const paletteOf = tokens => Array.from({ length: PALETTE_SIZE }, (_, i) => tokens[`c${i}`]);

const pairsOf = colors => colors.flatMap((a, i) => colors.slice(i + 1).map((b, j) => [i, i + j + 1]));
const pairDistance = colors => ([i, j]) => ({ pair: `c${i}/c${j}`, value: deltaE2000(colors[i], colors[j]) });
const closest = (best, next) => next.value < best.value ? next : best;
const closestPair = colors => pairsOf(colors).map(pairDistance(colors)).reduce(closest);

for (const [theme, tokens] of Object.entries(THEMES)) {
  test(`every pair of the ${theme} palette has a CIEDE2000 distance of at least ${MIN_DELTA_E}`, () => {
    const colors = paletteOf(tokens);
    assert.equal(colors.filter(Boolean).length, PALETTE_SIZE);
    const { pair, value } = closestPair(colors);
    assert.ok(value >= MIN_DELTA_E, `${theme} ${pair} has ΔE ${value.toFixed(1)}`);
  });

  test(`every ${theme} palette colour has ${MIN_CONTRAST}:1 contrast on each background`, () => {
    const weak = paletteOf(tokens).flatMap((color, i) =>
      BACKGROUNDS.filter(bg => contrast(color, tokens[bg]) < MIN_CONTRAST).map(bg => `c${i} on ${bg}`));
    assert.deepEqual(weak, []);
  });
}

test('a roster of 21 teammates gets 21 different colours', () => {
  const roster = Array.from({ length: PALETTE_SIZE }, (_, i) => `teammate-${i}`);
  assert.equal(new Set(roster.map(name => colorIndex(name, roster))).size, PALETTE_SIZE);
});

test('the fallback gives 2 names outside a small roster 2 different colours', () => {
  const roster = ['codex-terra'];
  const names = ['frontend-developer', 'orchestrator'];
  const colors = names.map(name => colorIndex(name, roster));
  assert.notEqual(colors[0], colors[1]);
  assert.ok(!colors.includes(colorIndex('codex-terra', roster)));
});

test('the fallback gives 2 names different colours when no roster arrived', () => {
  const names = ['frontend-developer', 'orchestrator'];
  const colors = names.map(name => colorIndex(name));
  assert.notEqual(colors[0], colors[1]);
  assert.equal(colorIndex(names[0]), colors[0]);
});
