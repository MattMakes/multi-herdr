import assert from 'node:assert/strict';
import { test } from 'node:test';
import { EXPLORER_CASES } from './explorer-cases.mjs';
import { snapshotText } from './workspaces.mjs';

const matches = (name) => async () => assert.equal(await EXPLORER_CASES[name](), snapshotText(name));

test('domain tree of the mealkit fixture', matches('domain-mealkit'));
test('domain tree with services, ports, read models, tests and words', matches('domain-rich'));
test('domain tree from a define step only', matches('domain-define-only'));
test('domain tree of an empty run', matches('domain-empty'));
test('contexts merge decompose, define, code, teams and strategy', matches('contexts-rich'));
test('contracts of the mealkit fixture', matches('contracts-mealkit'));
test('contracts with channels, provenance, a response, a missing schema and an orphan', matches('contracts-rich'));
test('contracts of an empty run', matches('contracts-empty'));
test('artifacts of the mealkit fixture', matches('artifacts-mealkit'));
test('artifacts with a step that does not parse', matches('artifacts-broken'));
test('everything guessed or asked, blocking questions first', matches('everything-mealkit'));
test('everything guessed or asked with 1 of each', matches('everything-one'));
test('everything guessed or asked with nothing recorded', matches('everything-none'));
test('everything guessed or asked of an empty run', matches('everything-empty'));
