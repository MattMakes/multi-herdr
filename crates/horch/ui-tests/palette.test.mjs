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

const tokenEntry = match => [match[1], match[2]];
const tokensOf = block => Object.fromEntries([...block.matchAll(/--([a-z0-9-]+):\s*(#[0-9a-f]{6})\b/g)].map(tokenEntry));
const THEMES = { dark: tokensOf(DARK_BLOCK), light: tokensOf(LIGHT_BLOCK) };
const paletteOf = tokens => Array.from({ length: PALETTE_SIZE }, (_, i) => tokens[`c${i}`]);

const laterPairs = (i, size) => Array.from({ length: size - i - 1 }, (_, k) => [i, i + k + 1]);
const pairsOf = size => Array.from({ length: size }, (_, i) => laterPairs(i, size)).flat();
const pairDistance = colors => ([i, j]) => ({ pair: `c${i}/c${j}`, value: deltaE2000(colors[i], colors[j]) });
const closest = (best, next) => next.value < best.value ? next : best;
const closestPair = colors => pairsOf(colors.length).map(pairDistance(colors)).reduce(closest);

function assertDistinct(theme) {
  const colors = paletteOf(THEMES[theme]);
  assert.equal(colors.filter(Boolean).length, PALETTE_SIZE);
  const { pair, value } = closestPair(colors);
  assert.ok(value >= MIN_DELTA_E, `${theme} ${pair} has ΔE ${value.toFixed(1)}`);
}

const weakOn = (color, tokens) => BACKGROUNDS.filter(bg => contrast(color, tokens[bg]) < MIN_CONTRAST);
const weakEntries = tokens => (color, i) => weakOn(color, tokens).map(bg => `c${i} on ${bg}`);
const weakColors = theme => paletteOf(THEMES[theme]).flatMap(weakEntries(THEMES[theme]));

test('CIEDE2000 gives 100 for black and white', () => assert.equal(deltaE2000('#000000', '#ffffff').toFixed(2), '100.00'));
test('CIEDE2000 gives 52.88 for pure red and pure blue', () => assert.equal(deltaE2000('#ff0000', '#0000ff').toFixed(2), '52.88'));

test('every pair of the dark palette has a CIEDE2000 distance of at least 20', () => assertDistinct('dark'));
test('every pair of the light palette has a CIEDE2000 distance of at least 20', () => assertDistinct('light'));
test('every dark palette color has 3:1 contrast on each background', () => assert.deepEqual(weakColors('dark'), []));
test('every light palette color has 3:1 contrast on each background', () => assert.deepEqual(weakColors('light'), []));

const ROSTER_21 = Array.from({ length: PALETTE_SIZE }, (_, i) => `teammate-${i}`);
const rosterColor = name => colorIndex(name, ROSTER_21);

test('a roster of 21 teammates gets 21 different colors', () => {
  assert.equal(new Set(ROSTER_21.map(rosterColor)).size, PALETTE_SIZE);
});

const FALLBACK_NAMES = ['frontend-developer', 'orchestrator'];
const SMALL_ROSTER = ['codex-terra'];
const smallRosterColor = name => colorIndex(name, SMALL_ROSTER);
const noRosterColor = name => colorIndex(name);

test('the fallback gives 2 names outside a small roster 2 different colors', () => {
  const colors = FALLBACK_NAMES.map(smallRosterColor);
  assert.notEqual(colors[0], colors[1]);
  assert.ok(!colors.includes(smallRosterColor('codex-terra')));
});

test('the fallback gives 2 names different colors when no roster arrived', () => {
  const colors = FALLBACK_NAMES.map(noRosterColor);
  assert.notEqual(colors[0], colors[1]);
  assert.equal(colorIndex('frontend-developer'), colors[0]);
});
