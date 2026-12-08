import assert from 'node:assert/strict';
import { test } from 'node:test';
import { main } from '../../../../../skills/ddd-orchestrate/scripts/steps/ddd-connect/render.mjs';
import { capture, golden, transcript, workspace } from './harness.mjs';

function printRun(t, name) {
  const dir = workspace(t, name);
  return transcript(capture(t, () => main([dir])), dir);
}

test('connect render prints the mealkit message flows', t => {
  assert.equal(printRun(t, 'mealkit'), golden('md-mealkit'));
});

test('connect render prints every optional section, alias and arrow', t => {
  assert.equal(printRun(t, 'connect-md-full'), golden('md-full'));
});

test('connect render prints the minimal sections without upstream steps', t => {
  assert.equal(printRun(t, 'connect-md-minimal'), golden('md-minimal'));
});
