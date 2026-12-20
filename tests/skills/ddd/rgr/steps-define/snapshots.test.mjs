import assert from 'node:assert/strict';
import { test } from 'node:test';
import { snapshot } from './fixtures.mjs';
import { SCENARIOS } from './scenarios.mjs';

function checkSnapshot(name, scenario, t) {
  assert.deepEqual(scenario(t), snapshot(name));
}

function registerSnapshot([name, scenario]) {
  test(`${name} matches its snapshot`, checkSnapshot.bind(undefined, name, scenario));
}

Object.entries(SCENARIOS).forEach(registerSnapshot);
