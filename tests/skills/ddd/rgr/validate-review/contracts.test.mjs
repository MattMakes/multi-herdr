import assert from 'node:assert/strict';
import fs from 'node:fs';
import { test } from 'node:test';
import { findingsAfterEdit, stepFile, stepFindings, workspaceCopy, workspaceWith } from './workspace.mjs';

const CLEAN = { errors: [], warnings: [], info: [] };
const WEEK_CHARGED_UNCOVERED = { ...CLEAN, errors: ["connect message 'week-charged' crosses a party boundary but has no contract entry"] };

const entryIndex = (doc, id) => doc.entries.findIndex((e) => e.id === id);
const messageOf = (doc, id) => doc.messages.find((m) => m.id === id);
const dropEntry = (id) => (doc) => { doc.entries.splice(entryIndex(doc, id), 1); };
const cloneEntry = (from, id) => (doc) => { doc.entries.push({ ...doc.entries[entryIndex(doc, from)], id }); };
const setEntry = (id, key, value) => (doc) => { doc.entries[entryIndex(doc, id)][key] = value; };
const setMessage = (id, key, value) => (doc) => { messageOf(doc, id)[key] = value; };
const addParty = (id, kind) => (doc) => { doc.parties = [{ id, name: id, kind }]; };
const addMessage = (id, producer, consumers) => (doc) => { doc.messages.push({ ...doc.messages[3], id, producer, consumers }); };
const deployBillingInWarehouse = (doc) => { doc.deployables[1].contexts.push('billing'); };
const deployAppInWarehouse = (doc) => { doc.deployables[1].contexts.push('subscriptions', 'billing'); };

test('contracts: the fixture has no contracts finding', (t) => {
  assert.deepEqual(stepFindings(workspaceCopy(t), 'contracts'), CLEAN);
});

test('contracts: an entry that is not a connect message is a warning', (t) => {
  const warnings = ['entries[ghost-msg] is not a connect message — new contract or renamed id?'];
  assert.deepEqual(findingsAfterEdit(t, 'contracts', cloneEntry('week-charged', 'ghost-msg')), { ...CLEAN, warnings });
});

test('contracts: a duplicate entry id is an error', (t) => {
  const errors = ["entries: duplicate id 'charge-card'"];
  assert.deepEqual(findingsAfterEdit(t, 'contracts', cloneEntry('charge-card', 'charge-card')), { ...CLEAN, errors });
});

test('contracts: an entry domain that is not a party is a warning', (t) => {
  const warnings = ["entries[choose-meals].domain: unknown reference 'ghost-party'"];
  assert.deepEqual(findingsAfterEdit(t, 'contracts', setEntry('choose-meals', 'domain', 'ghost-party')), { ...CLEAN, warnings });
});

test('contracts: an entry consumer that is not a party is an error', (t) => {
  const errors = ["entries[charge-card].consumers: unknown reference 'ghost-party'"];
  assert.deepEqual(findingsAfterEdit(t, 'contracts', setEntry('charge-card', 'consumers', ['ghost-party'])), { ...CLEAN, errors });
});

test('contracts: a missing schema file is an error', (t) => {
  const errors = ["entries[week-charged].schema 'ddd/10-contracts/schemas/ghost.json' not found on disk"];
  assert.deepEqual(findingsAfterEdit(t, 'contracts', setEntry('week-charged', 'schema', 'ddd/10-contracts/schemas/ghost.json')), { ...CLEAN, errors });
});

test('contracts: a missing example file is an error', (t) => {
  const errors = ["entries[week-charged].example 'ddd/10-contracts/examples/ghost.json' not found on disk"];
  assert.deepEqual(findingsAfterEdit(t, 'contracts', setEntry('week-charged', 'example', 'ddd/10-contracts/examples/ghost.json')), { ...CLEAN, errors });
});

test('contracts: an entry without semantics is a warning', (t) => {
  const warnings = ['entries[choose-meals] has no semantics — which business rule constrains this message?'];
  assert.deepEqual(findingsAfterEdit(t, 'contracts', setEntry('choose-meals', 'semantics', [])), { ...CLEAN, warnings });
});

test('contracts: a boundary message without an entry is an error', (t) => {
  assert.deepEqual(findingsAfterEdit(t, 'contracts', dropEntry('week-charged')), WEEK_CHARGED_UNCOVERED);
});

test('contracts: a message to an external system without an entry is an error', (t) => {
  const errors = ["connect message 'charge-card' crosses a party boundary but has no contract entry"];
  assert.deepEqual(findingsAfterEdit(t, 'contracts', dropEntry('charge-card')), { ...CLEAN, errors });
});

test('contracts: an entry for an in-process message is a warning', (t) => {
  const warnings = ['entries[meals-chosen] is an in-process call (organise co-locates its parties in one deployable) — a wire contract invents a seam the build does not have; cover it with a code-level test instead'];
  assert.deepEqual(findingsAfterEdit(t, 'contracts', cloneEntry('week-charged', 'meals-chosen')), { ...CLEAN, warnings });
});

test('contracts: a response message needs no entry', (t) => {
  const dir = workspaceWith(t, [['contracts', dropEntry('week-charged')], ['connect', setMessage('week-charged', 'kind', 'response')]]);
  assert.deepEqual(stepFindings(dir, 'contracts'), CLEAN);
});

test('contracts: a message without consumers needs no entry', (t) => {
  const dir = workspaceWith(t, [['contracts', dropEntry('week-charged')], ['connect', setMessage('week-charged', 'consumers', [])]]);
  assert.deepEqual(stepFindings(dir, 'contracts'), CLEAN);
});

test('contracts: a message its producer consumes needs no entry', (t) => {
  const dir = workspaceWith(t, [['contracts', dropEntry('week-charged')], ['connect', setMessage('week-charged', 'consumers', ['fulfilment', 'billing'])]]);
  assert.deepEqual(stepFindings(dir, 'contracts'), CLEAN);
});

test('contracts: a message between actors needs no entry', (t) => {
  const dir = workspaceWith(t, [['contracts', dropEntry('choose-meals')], ['connect', setMessage('choose-meals', 'consumers', ['packer'])]]);
  assert.deepEqual(stepFindings(dir, 'contracts'), CLEAN);
});

test('contracts: an actor party joins the actors', (t) => {
  const dir = workspaceWith(t, [['connect', addParty('robot', 'actor')], ['connect', addMessage('robot-ping', 'robot', ['packer'])]]);
  assert.deepEqual(stepFindings(dir, 'contracts'), CLEAN);
});

test('contracts: an external party joins the externals', (t) => {
  const dir = workspaceWith(t, [['connect', addParty('robot', 'external-system')], ['connect', addMessage('robot-ping', 'robot', ['packer'])]]);
  const errors = ["connect message 'robot-ping' crosses a party boundary but has no contract entry"];
  assert.deepEqual(stepFindings(dir, 'contracts'), { ...CLEAN, errors });
});

test('contracts: without organise an in-process message needs an entry', (t) => {
  const dir = workspaceCopy(t);
  fs.rmSync(stepFile(dir, 'organise'));
  const errors = ["connect message 'meals-chosen' crosses a party boundary but has no contract entry"];
  assert.deepEqual(stepFindings(dir, 'contracts'), { ...CLEAN, errors });
});

test('contracts: a message to a context in 2 deployables needs an entry', (t) => {
  const dir = workspaceWith(t, [['organise', deployBillingInWarehouse]]);
  const errors = ["connect message 'meals-chosen' crosses a party boundary but has no contract entry"];
  assert.deepEqual(stepFindings(dir, 'contracts'), { ...CLEAN, errors });
});

test('contracts: a message between contexts that share 2 deployables needs an entry', (t) => {
  const dir = workspaceWith(t, [['organise', deployAppInWarehouse]]);
  const errors = ["connect message 'meals-chosen' crosses a party boundary but has no contract entry"];
  assert.deepEqual(stepFindings(dir, 'contracts'), { ...CLEAN, errors });
});

test('contracts: an external message without consumers needs no entry', (t) => {
  const edits = [['contracts', dropEntry('charge-card')], ['connect', setMessage('charge-card', 'producer', 'stripe')], ['connect', setMessage('charge-card', 'consumers', [])]];
  assert.deepEqual(stepFindings(workspaceWith(t, edits), 'contracts'), CLEAN);
});

test('contracts: without connect the entries are not matched to messages', (t) => {
  const dir = workspaceWith(t, [['contracts', cloneEntry('week-charged', 'ghost-msg')]]);
  fs.rmSync(stepFile(dir, 'connect'));
  assert.deepEqual(stepFindings(dir, 'contracts'), CLEAN);
});
