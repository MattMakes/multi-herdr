import assert from 'node:assert/strict';
import { test } from 'node:test';
import { main } from '../../../../../skills/ddd-orchestrate/scripts/steps/ddd-connect/render.mjs';
import { capture, golden, transcript, workspace } from './harness.mjs';

function checkRun(t, name) {
  const dir = workspace(t, name);
  return transcript(capture(t, () => main([dir, '--check'])), dir);
}

test('connect render --check passes the mealkit fixture with 3 notes', t => {
  assert.equal(checkRun(t, 'mealkit'), golden('check-mealkit'));
});

test('connect render --check reports every flow and step fault', t => {
  assert.equal(checkRun(t, 'connect-flow-steps'), golden('check-flow-steps'));
});

test('connect render --check reports every message catalogue fault', t => {
  assert.equal(checkRun(t, 'connect-messages'), golden('check-messages'));
});

test('connect render --check reports integration, policy, party and concern faults', t => {
  assert.equal(checkRun(t, 'connect-integration'), golden('check-integration'));
});

test('connect render --check skips party checks without a decompose step', t => {
  assert.equal(checkRun(t, 'connect-no-upstream'), golden('check-no-upstream'));
});
