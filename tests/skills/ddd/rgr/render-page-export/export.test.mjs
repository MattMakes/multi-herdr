import assert from 'node:assert/strict';
import { test } from 'node:test';
import { EXPORT_CASES } from './export-cases.mjs';
import { snapshotText } from './workspaces.mjs';

const matches = (name) => async () => assert.equal(await EXPORT_CASES[name](), snapshotText(name));

test('architecture spec of the mealkit fixture', matches('arch-mealkit'));
test('architecture spec of a dense graph with three-point routes', matches('arch-dense-1'));
test('architecture spec of a dense graph with straight routes and spread labels', matches('arch-dense-3'));
test('architecture spec of a dense graph that needs a wider viewBox', matches('arch-dense-60'));
test('architecture spec falls back to a row per deployable past 12 columns', matches('arch-wide'));
test('architecture spec of stacked deployable rows routes around the rows between', matches('arch-stack'));
test('architecture spec of a graph with unknown parties and empty deployables', matches('arch-warnings'));
test('architecture spec without a title or deployables', matches('arch-untitled'));
test('architecture graph warns about unknown parties, empty deployables and undeployed contexts', matches('graph-warnings'));
test('sequence spec of each mealkit flow', matches('sequence-mealkit'));
test('sequence spec abbreviates a long participant label', matches('sequence-long-name'));
test('deliver reports each receipt, each failure and each dropped label', matches('deliver-receipts'));
test('export blueprint exit codes and messages for usage, missing manifest, missing skill and nothing to export', matches('export-cli'));
