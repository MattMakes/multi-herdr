import assert from 'node:assert/strict';
import fs from 'node:fs';
import { test } from 'node:test';
import { editFile, findingsAfterEdit, stepFile, stepFindings, workspaceCopy } from './workspace.mjs';

const CLEAN = { errors: [], warnings: [], info: [] };

const dropCoreContext = (doc) => { doc.contexts = doc.contexts.slice(1); };
const ghostContext = (doc) => { doc.contexts.push({ ...doc.contexts[2], context: 'ghost-bc' }); };
const duplicateContext = (doc) => { doc.contexts.push({ ...doc.contexts[1] }); };
const ghostDeployable = (doc) => { doc.contexts[1].deployable = 'ghost-deploy'; };
const otherPattern = (doc) => { doc.contexts[2].implementation_pattern = 'transaction-script'; };
const billingActiveRecord = (doc) => { doc.contexts[1].implementation_pattern = 'active-record'; };
const domainModelWithoutAggregates = (doc) => { doc.contexts[1].implementation_pattern = 'event-sourced-domain-model'; };
const ghostAggregateCommand = (doc) => { doc.contexts[0].aggregates[0].commands.push('ghost-command'); };
const ghostAggregateEvent = (doc) => { doc.contexts[0].aggregates[0].events.push('ghost-event'); };
const noInvariants = (doc) => { doc.contexts[0].aggregates[0].invariants = []; };
const ghostCanvas = (doc) => { doc.contexts[0].aggregates[0].canvas_path = 'ddd/09-code/ghost.md'; };
const ghostPlan = (doc) => { doc.handoff.plan_path = 'ddd/09-code/ghost-plan.md'; };
const ghostDesign = (doc) => { doc.contexts[2].design_path = 'ddd/09-code/ghost-design.md'; };
const mixPatterns = (doc) => { doc.classifications[2].implementation_pattern = 'transaction-script'; };
const moveFulfilmentIntoBilling = (doc) => { doc.bounded_contexts[1].subdomains.push('fulfilment'); };

test('code: the fixture has no code finding', (t) => {
  assert.deepEqual(stepFindings(workspaceCopy(t), 'code'), CLEAN);
});

test('code: a core context without a tactical design is an error', (t) => {
  const errors = ["core context 'subscriptions' has no tactical design"];
  assert.deepEqual(findingsAfterEdit(t, 'code', dropCoreContext), { ...CLEAN, errors });
});

test('code: a designed context that decompose does not list is an error', (t) => {
  const errors = ["contexts[].context: unknown reference 'ghost-bc'"];
  assert.deepEqual(findingsAfterEdit(t, 'code', ghostContext), { ...CLEAN, errors });
});

test('code: a context designed twice is an error', (t) => {
  const errors = ["contexts: duplicate id 'billing'"];
  assert.deepEqual(findingsAfterEdit(t, 'code', duplicateContext), { ...CLEAN, errors });
});

test('code: a deployable that organise does not list is an error', (t) => {
  const errors = ["contexts[billing].deployable: unknown reference 'ghost-deploy'"];
  assert.deepEqual(findingsAfterEdit(t, 'code', ghostDeployable), { ...CLEAN, errors });
});

test('code: a pattern that differs from strategize is a warning', (t) => {
  const warnings = ['contexts[fulfilment] uses transaction-script but strategize chose active-record'];
  assert.deepEqual(findingsAfterEdit(t, 'code', otherPattern), { ...CLEAN, warnings });
});

test('code: a domain model without aggregates is a warning', (t) => {
  const warnings = [
    'contexts[billing] uses event-sourced-domain-model but strategize chose transaction-script',
    'contexts[billing] is a domain model but has no aggregates designed',
  ];
  assert.deepEqual(findingsAfterEdit(t, 'code', domainModelWithoutAggregates), { ...CLEAN, warnings });
});

test('code: an aggregate command that discover does not list is an error', (t) => {
  const errors = ["contexts[subscriptions].aggregates[subscription].commands: unknown reference 'ghost-command'"];
  assert.deepEqual(findingsAfterEdit(t, 'code', ghostAggregateCommand), { ...CLEAN, errors });
});

test('code: an aggregate event that discover does not list is an error', (t) => {
  const errors = ["contexts[subscriptions].aggregates[subscription].events: unknown reference 'ghost-event'"];
  assert.deepEqual(findingsAfterEdit(t, 'code', ghostAggregateEvent), { ...CLEAN, errors });
});

test('code: an aggregate without invariants is a warning', (t) => {
  const warnings = ["aggregate 'subscription' has no invariants — if nothing must be protected, it may not need to be an aggregate"];
  assert.deepEqual(findingsAfterEdit(t, 'code', noInvariants), { ...CLEAN, warnings });
});

test('code: a missing aggregate canvas is a warning', (t) => {
  const warnings = ["canvas_path 'ddd/09-code/ghost.md' not found on disk"];
  assert.deepEqual(findingsAfterEdit(t, 'code', ghostCanvas), { ...CLEAN, warnings });
});

test('code: a missing handoff plan is a warning', (t) => {
  const warnings = ["handoff.plan_path 'ddd/09-code/ghost-plan.md' not found on disk"];
  assert.deepEqual(findingsAfterEdit(t, 'code', ghostPlan), { ...CLEAN, warnings });
});

test('code: a missing context design is a warning', (t) => {
  const warnings = ["contexts[fulfilment].design_path 'ddd/09-code/ghost-design.md' not found on disk"];
  assert.deepEqual(findingsAfterEdit(t, 'code', ghostDesign), { ...CLEAN, warnings });
});

test('code: a context whose subdomains mix patterns has no expected pattern', (t) => {
  const dir = workspaceCopy(t);
  editFile(stepFile(dir, 'decompose'), moveFulfilmentIntoBilling);
  editFile(stepFile(dir, 'code'), billingActiveRecord);
  assert.deepEqual(stepFindings(dir, 'code'), CLEAN);
});

test('code: a context whose subdomains share 1 pattern expects it', (t) => {
  const dir = workspaceCopy(t);
  editFile(stepFile(dir, 'strategize'), mixPatterns);
  const warnings = ['contexts[fulfilment] uses active-record but strategize chose transaction-script'];
  assert.deepEqual(stepFindings(dir, 'code'), { ...CLEAN, warnings });
});

test('code: without strategize a missing core design is not checked', (t) => {
  const dir = workspaceCopy(t);
  editFile(stepFile(dir, 'code'), dropCoreContext);
  fs.rmSync(stepFile(dir, 'strategize'));
  assert.deepEqual(stepFindings(dir, 'code'), CLEAN);
});

test('code: without discover the aggregate references are not checked', (t) => {
  const dir = workspaceCopy(t);
  editFile(stepFile(dir, 'code'), ghostAggregateCommand);
  editFile(stepFile(dir, 'code'), ghostAggregateEvent);
  fs.rmSync(stepFile(dir, 'discover'));
  assert.deepEqual(stepFindings(dir, 'code'), CLEAN);
});

test('code: without organise the deployable is not checked', (t) => {
  const dir = workspaceCopy(t);
  editFile(stepFile(dir, 'code'), ghostDeployable);
  fs.rmSync(stepFile(dir, 'organise'));
  assert.deepEqual(stepFindings(dir, 'code'), CLEAN);
});

test('code: without decompose the designed contexts are not checked', (t) => {
  const dir = workspaceCopy(t);
  editFile(stepFile(dir, 'code'), ghostContext);
  editFile(stepFile(dir, 'code'), dropCoreContext);
  fs.rmSync(stepFile(dir, 'decompose'));
  assert.deepEqual(stepFindings(dir, 'code'), CLEAN);
});
