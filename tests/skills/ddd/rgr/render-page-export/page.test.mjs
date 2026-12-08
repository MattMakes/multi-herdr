import assert from 'node:assert/strict';
import { test } from 'node:test';
import { PAGE_CASES, verdictBody } from './page-cases.mjs';
import { snapshotText } from './workspaces.mjs';

const matches = (name) => async () => assert.equal(await PAGE_CASES[name](), snapshotText(name));

test('worklist of the mealkit with passing gates', matches('worklist-mealkit-passing'));
test('worklist of the mealkit with every gate failing', matches('worklist-mealkit-failing'));
test('worklist orders decisions, questions, gate items, guesses and notes', matches('worklist-rich'));
test('worklist of an empty run is empty', matches('worklist-empty'));
test('verdict when the gates did not run', matches('verdict-not-run'));
test('verdict of the mealkit with passing gates', matches('verdict-passing'));
test('verdict with failing gates and gate run errors', matches('verdict-failing'));
test('verdict with 1 of each count', matches('verdict-one-each'));
test('verdict with plural counts of each kind', matches('verdict-plural'));
test('verdict with 1 kind of stopper', matches('verdict-one-kind'));
test('verdict when only the contracts gate fails', matches('verdict-contracts-fail'));

const failsWithOneError = (body) => {
  assert.match(body, /The automatic checks FAIL: 1 error\./);
  assert.match(body, /<b>1 error, 0 warnings<\/b> from the gates/);
};

test('verdict fails and counts 1 error when only the balance gate has an error', () => {
  failsWithOneError(verdictBody({ balance: { errors: ['R2 is unbalanced'], warnings: [] } }));
});

test('verdict counts a validate error that the balance gate repeats as a warning', () => {
  const body = verdictBody({ validate: { ok: false, errors: [['balance', 'R2 is uneasy']], warnings: [] }, balance: { errors: [], warnings: ['R2 is uneasy'] } });
  assert.match(body, /<b>1 error, 1 warning<\/b> from the gates/);
});

const countsOneWarning = (body) => assert.match(body, /<b>0 errors, 1 warning<\/b> from the gates/);

test('verdict counts 1 warning when only the balance gate has a warning', () => {
  countsOneWarning(verdictBody({ balanceFinal: { errors: [], warnings: ['R2 is uneasy'] } }));
});

test('verdict counts a validate warning that repeats a balance warning 1 time', () => {
  countsOneWarning(verdictBody({ validate: { ok: true, errors: [], warnings: [['balance', 'R2 is uneasy']] }, balance: { errors: [], warnings: ['R2 is uneasy'] } }));
});
