import assert from 'node:assert/strict';
import fs from 'node:fs';
import { test } from 'node:test';
import { editFile, findingsAfterEdit, stepFile, stepFindings, workspaceCopy } from './workspace.mjs';

const CLEAN = { errors: [], warnings: [], info: [] };

const unownEvent = (doc) => { doc.bounded_contexts[0].owns_events = ['subscription-started']; };
const ownEventTwice = (doc) => { doc.bounded_contexts[1].owns_events.push('meals-chosen'); };
const unownCommand = (doc) => { doc.bounded_contexts[1].owns_commands = ['charge-week']; };
const ownCommandTwice = (doc) => { doc.bounded_contexts[2].owns_commands.push('charge-card'); };
const ghostSubdomainEvent = (doc) => { doc.subdomains[0].events.push('ghost-event'); };
const ghostSubdomainCommand = (doc) => { doc.subdomains[1].commands.push('ghost-command'); };
const ghostOwnedEvent = (doc) => { doc.bounded_contexts[1].owns_events.push('ghost-event'); };
const ghostOwnedCommand = (doc) => { doc.bounded_contexts[1].owns_commands.push('ghost-command'); };
const ghostAggregate = (doc) => { doc.bounded_contexts[1].owns_aggregates = ['ledger']; };
const ghostCapability = (doc) => { doc.subdomains[2].capabilities.push('cap-ghost'); };
const ghostContextSubdomain = (doc) => { doc.bounded_contexts[2].subdomains.push('ghost-sub'); };
const ghostRelationshipEnd = (doc) => { doc.relationships[0].downstream = 'ghost-bc'; };
const duplicateSubdomain = (doc) => { doc.subdomains.push({ ...doc.subdomains[1] }); };
const duplicateContext = (doc) => { doc.bounded_contexts.push({ ...doc.bounded_contexts[2] }); };
const duplicateRelationship = (doc) => { doc.relationships.push({ ...doc.relationships[1] }); };
const oneContext = (doc) => { doc.bounded_contexts = [doc.bounded_contexts[0]]; doc.relationships = []; };

test('decompose: the fixture has no decompose finding', (t) => {
  assert.deepEqual(stepFindings(workspaceCopy(t), 'decompose'), CLEAN);
});

test('decompose: an event that no context owns is a warning', (t) => {
  const warnings = ["event 'meals-chosen' is not owned by any bounded context"];
  assert.deepEqual(findingsAfterEdit(t, 'decompose', unownEvent), { ...CLEAN, warnings });
});

test('decompose: an event that 2 contexts own is a warning', (t) => {
  const warnings = ["event 'meals-chosen' owned by several contexts: ['subscriptions', 'billing']"];
  assert.deepEqual(findingsAfterEdit(t, 'decompose', ownEventTwice), { ...CLEAN, warnings });
});

test('decompose: a command that no context owns is a warning', (t) => {
  const warnings = ["command 'charge-card' is not owned by any bounded context"];
  assert.deepEqual(findingsAfterEdit(t, 'decompose', unownCommand), { ...CLEAN, warnings });
});

test('decompose: a command that 2 contexts own is a warning', (t) => {
  const warnings = ["command 'charge-card' owned by several contexts: ['billing', 'fulfilment']"];
  assert.deepEqual(findingsAfterEdit(t, 'decompose', ownCommandTwice), { ...CLEAN, warnings });
});

test('decompose: a subdomain event that discover does not list is an error', (t) => {
  const errors = ["subdomains[subscriptions].events: unknown reference 'ghost-event'"];
  assert.deepEqual(findingsAfterEdit(t, 'decompose', ghostSubdomainEvent), { ...CLEAN, errors });
});

test('decompose: a subdomain command that discover does not list is an error', (t) => {
  const errors = ["subdomains[billing].commands: unknown reference 'ghost-command'"];
  assert.deepEqual(findingsAfterEdit(t, 'decompose', ghostSubdomainCommand), { ...CLEAN, errors });
});

test('decompose: an owned event that discover does not list is an error', (t) => {
  const errors = ["bounded_contexts[billing].owns_events: unknown reference 'ghost-event'"];
  assert.deepEqual(findingsAfterEdit(t, 'decompose', ghostOwnedEvent), { ...CLEAN, errors });
});

test('decompose: an owned command that discover does not list is an error', (t) => {
  const errors = ["bounded_contexts[billing].owns_commands: unknown reference 'ghost-command'"];
  assert.deepEqual(findingsAfterEdit(t, 'decompose', ghostOwnedCommand), { ...CLEAN, errors });
});

test('decompose: an owned aggregate that discover does not list is a warning', (t) => {
  const warnings = ["bounded_contexts[billing].owns_aggregates: unknown reference 'ledger'"];
  assert.deepEqual(findingsAfterEdit(t, 'decompose', ghostAggregate), { ...CLEAN, warnings });
});

test('decompose: a capability that understand does not list is a warning', (t) => {
  const warnings = ["subdomains[fulfilment].capabilities: unknown reference 'cap-ghost'"];
  assert.deepEqual(findingsAfterEdit(t, 'decompose', ghostCapability), { ...CLEAN, warnings });
});

test('decompose: a context subdomain that is not declared is an error', (t) => {
  const errors = ["bounded_contexts[fulfilment].subdomains: unknown reference 'ghost-sub'"];
  assert.deepEqual(findingsAfterEdit(t, 'decompose', ghostContextSubdomain), { ...CLEAN, errors });
});

test('decompose: a relationship end that is not a context is an error', (t) => {
  const errors = ["relationships[R1]: unknown reference 'ghost-bc'"];
  assert.deepEqual(findingsAfterEdit(t, 'decompose', ghostRelationshipEnd), { ...CLEAN, errors });
});

test('decompose: a duplicate subdomain id is an error', (t) => {
  const errors = ["subdomains: duplicate id 'billing'"];
  assert.deepEqual(findingsAfterEdit(t, 'decompose', duplicateSubdomain), { ...CLEAN, errors });
});

test('decompose: a duplicate context id is an error and doubles its ownership', (t) => {
  const found = findingsAfterEdit(t, 'decompose', duplicateContext);
  assert.deepEqual(found.errors, ["bounded_contexts: duplicate id 'fulfilment'"]);
  assert.deepEqual(found.warnings, [
    "event 'box-packed' owned by several contexts: ['fulfilment', 'fulfilment']",
    "event 'box-shipped' owned by several contexts: ['fulfilment', 'fulfilment']",
    "command 'pack-box' owned by several contexts: ['fulfilment', 'fulfilment']",
    "command 'ship-box' owned by several contexts: ['fulfilment', 'fulfilment']",
  ]);
});

test('decompose: a duplicate relationship id is an error', (t) => {
  const errors = ["relationships: duplicate id 'R2'"];
  assert.deepEqual(findingsAfterEdit(t, 'decompose', duplicateRelationship), { ...CLEAN, errors });
});

test('decompose: a single context is a note and leaves the other events unowned', (t) => {
  assert.deepEqual(findingsAfterEdit(t, 'decompose', oneContext), {
    errors: [],
    warnings: [
      "event 'week-charged' is not owned by any bounded context",
      "event 'box-packed' is not owned by any bounded context",
      "event 'box-shipped' is not owned by any bounded context",
      "command 'charge-week' is not owned by any bounded context",
      "command 'pack-box' is not owned by any bounded context",
      "command 'ship-box' is not owned by any bounded context",
      "command 'charge-card' is not owned by any bounded context",
    ],
    info: ['single bounded context — fine for a small system; connect/organise will be light'],
  });
});

test('decompose: without discover the event and command checks do not run', (t) => {
  const dir = workspaceCopy(t);
  editFile(stepFile(dir, 'decompose'), unownEvent);
  editFile(stepFile(dir, 'decompose'), ghostSubdomainEvent);
  fs.rmSync(stepFile(dir, 'discover'));
  const warnings = ["predecessor 'discover' artifact missing — step was bootstrapped without it?"];
  assert.deepEqual(stepFindings(dir, 'decompose'), { ...CLEAN, warnings });
});

test('decompose: without understand the capability check does not run', (t) => {
  const dir = workspaceCopy(t);
  editFile(stepFile(dir, 'decompose'), ghostCapability);
  fs.rmSync(stepFile(dir, 'understand'));
  assert.deepEqual(stepFindings(dir, 'decompose'), CLEAN);
});
