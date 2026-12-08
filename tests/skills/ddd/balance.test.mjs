import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { balanceDelta, checkWorkspace, draftBalance, draftFinal, integrationMath, run1Problems, verifyFinal } from '../../../skills/ddd-orchestrate/scripts/lib/balance.mjs';
import { secBalance } from '../../../skills/ddd-orchestrate/scripts/lib/render/page/balance.mjs';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const REPO = path.resolve(HERE, '..', '..', '..');
const BIN = path.join(REPO, 'skills', 'ddd-orchestrate', 'scripts', 'bin', 'ddd.mjs');
const MEALKIT = path.join(HERE, 'fixtures', 'mealkit');
const FIXTURES = path.join(HERE, 'fixtures', 'balance');
const BALANCE = '07-balance/balance.json';
const FINAL = '07-balance/balance-final.json';
const DECOMPOSE = '03-decompose/decompose.json';
const PLAN = '09-code/implementation-plan.md';

const ddd = (...args) => spawnSync(process.execPath, [BIN, ...args], {
  encoding: 'utf8',
  env: { ...process.env, DDD_NO_RENDER: '1' },
});
const output = (run) => run.stdout + run.stderr;
const readJson = (dir, rel) => JSON.parse(fs.readFileSync(path.join(dir, rel), 'utf8'));
const writeJson = (dir, rel, value) => fs.writeFileSync(path.join(dir, rel), JSON.stringify(value, null, 2) + '\n');
const readText = (dir, rel) => fs.readFileSync(path.join(dir, rel), 'utf8');
const writeText = (dir, rel, text) => fs.writeFileSync(path.join(dir, rel), text);
const findId = (list, id) => list.find((x) => x.id === id);
const byId = (doc, id) => findId(doc.integrations, id);
const replaceById = (list, item) => list.map((i) => (i.id === item.id ? item : i));
const withoutIntegration = (fixture) => Object.fromEntries(Object.entries(fixture).filter(([k]) => k !== 'integration'));
const statusOf = (stdout, step) => stdout.split('\n').map((l) => l.split(/\s+/)).find((cols) => cols[0] === step)?.[1];
const copyInto = (dir) => (overlay) => fs.cpSync(path.join(FIXTURES, overlay), dir, { recursive: true });
const removeTree = (root) => () => fs.rmSync(root, { recursive: true, force: true });
const notId = (id) => (x) => x.id !== id;
const idOf = (i) => i.id;
const confirmedOf = (i) => i.strength_confirmed;
const sourceRef = (s) => `${s.kind} ${s.ref}`;
const missingFrom = (refs) => (ref) => !refs.includes(ref);
const RUN2_SOURCES = ['gateway code:billing:PaymentGateway', 'gateway code:fulfilment:CourierGateway', 'response-shape contracts:choose-meals'];

function tempRoot(t) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'ddd-balance-'));
  t.after(removeTree(root));
  return root;
}

function mealkit(t) {
  const dir = path.join(tempRoot(t), 'ddd');
  fs.cpSync(MEALKIT, dir, { recursive: true });
  return dir;
}

function markStatus(dir, step, status) {
  const manifest = readJson(dir, 'manifest.json');
  manifest.steps[step] = { status, updated: '2026-08-29T10:00:00Z' };
  writeJson(dir, 'manifest.json', manifest);
}

function workspace(t, ...overlays) {
  const dir = mealkit(t);
  overlays.forEach(copyInto(dir));
  markStatus(dir, 'balance', 'done');
  return dir;
}

function updateJson(dir, rel, fields) {
  const doc = readJson(dir, rel);
  Object.assign(doc, fields);
  writeJson(dir, rel, doc);
}

function patchItem(dir, rel, collection, id, fields) {
  const doc = readJson(dir, rel);
  Object.assign(findId(doc[collection], id), fields);
  writeJson(dir, rel, doc);
}

const patchIntegration = (dir, id, fields) => patchItem(dir, BALANCE, 'integrations', id, fields);

function deleteKey(dir, id, key) {
  const doc = readJson(dir, BALANCE);
  delete byId(doc, id)[key];
  writeJson(dir, BALANCE, doc);
}

function dropItem(dir, collection, id) {
  const doc = readJson(dir, BALANCE);
  doc[collection] = doc[collection].filter(notId(id));
  writeJson(dir, BALANCE, doc);
}

function patchRemedy(dir, id, fields) {
  const doc = readJson(dir, BALANCE);
  Object.assign(byId(doc, id).remedy, fields);
  writeJson(dir, BALANCE, doc);
}

function applyVerdict(dir, name) {
  const fixture = JSON.parse(fs.readFileSync(path.join(FIXTURES, 'verdicts', `${name}.json`), 'utf8'));
  const doc = readJson(dir, BALANCE);
  doc.integrations = replaceById(doc.integrations, fixture.integration);
  Object.assign(doc, withoutIntegration(fixture));
  writeJson(dir, BALANCE, doc);
}

function oneDeployable(dir) {
  const org = readJson(dir, '06-organise/organise.json');
  org.deployables = [{ ...org.deployables[0], contexts: ['subscriptions', 'billing', 'fulfilment'] }];
  org.deployable_count = 1;
  writeJson(dir, '06-organise/organise.json', org);
}

function setRelationshipPattern(dir, index, pattern) {
  const dc = readJson(dir, DECOMPOSE);
  dc.relationships[index].pattern = pattern;
  writeJson(dir, DECOMPOSE, dc);
}

function setMechanism(dir, index, mechanism) {
  const cn = readJson(dir, '05-connect/connect.json');
  cn.integration_patterns[index].mechanism = mechanism;
  writeJson(dir, '05-connect/connect.json', cn);
}

function mixBillingSubdomains(dir) {
  const dc = readJson(dir, DECOMPOSE);
  findId(dc.bounded_contexts, 'billing').subdomains = ['billing', 'fulfilment'];
  writeJson(dir, DECOMPOSE, dc);
}

function addSharedKernel(dir) {
  const dc = readJson(dir, DECOMPOSE);
  dc.relationships.push({ id: 'R3', upstream: 'subscriptions', downstream: 'billing', pattern: 'shared-kernel', description: 'RecipeId' });
  writeJson(dir, DECOMPOSE, dc);
  writeText(dir, PLAN, readText(dir, PLAN).replace('- R2 fitness test', '- R3 fitness test: billing uses only the shared RecipeId kernel.\n- R2 fitness test'));
}

function leakRecipeId(dir) {
  const rel = '10-contracts/schemas/week-charged.schema.json';
  const schema = readJson(dir, rel);
  schema.properties.recipe = { $ref: '#/$defs/RecipeId' };
  schema.$defs = { RecipeId: { type: 'string' } };
  writeJson(dir, rel, schema);
}

const removeLine = (dir, rel, pattern) => writeText(dir, rel, readText(dir, rel).replace(pattern, ''));

function unbalancedWithRemedy(t, action, owner) {
  const dir = workspace(t, 'run1');
  applyVerdict(dir, 'unbalanced');
  patchRemedy(dir, 'CC1', { action, owner_step: owner });
  patchItem(dir, BALANCE, 'notes_for_downstream', 'N2', { for: [owner] });
  return dir;
}

function draft(dir) {
  const run = ddd('balance', 'draft', dir);
  assert.equal(run.status, 0, output(run));
  return JSON.parse(run.stdout);
}

function finalDraft(t) {
  const run = ddd('balance', 'final', workspace(t, 'run1'), '--draft');
  assert.equal(run.status, 0, output(run));
  return JSON.parse(run.stdout);
}

const pick = (i) => ({
  distance: i.distance, distance_score: i.distance_score, distance_high: i.distance_high,
  volatility: i.volatility, volatility_score: i.volatility_score,
  strength: i.strength, strength_score: i.strength_score, score: i.score, verdict: i.verdict,
});

const ORACLE = {
  R1: { distance: 'other-module', distance_score: 2, distance_high: false, volatility: 'high', volatility_score: 3, strength: 'contract', strength_score: 1, score: 6, verdict: 'low-cohesion' },
  R2: { distance: 'other-deployable', distance_score: 3, distance_high: true, volatility: 'low', volatility_score: 1, strength: 'contract', strength_score: 1, score: 3, verdict: 'balanced' },
  'EXT-billing-stripe': { distance: 'other-team', distance_score: 4, distance_high: true, volatility: 'low', volatility_score: 1, strength: 'contract', strength_score: 1, score: 4, verdict: 'balanced' },
};

function assertCheckPasses(dir) {
  const run = ddd('balance', 'check', dir);
  assert.equal(run.status, 0, output(run));
}

function assertCheckFails(dir, pattern) {
  const run = ddd('balance', 'check', dir);
  assert.equal(run.status, 1, output(run));
  assert.match(output(run), pattern);
}

function assertFinalFails(dir, pattern) {
  const run = ddd('balance', 'final', dir);
  assert.equal(run.status, 1, output(run));
  assert.match(output(run), pattern);
}

test('draft on mealkit reads the deployable count and threshold', (t) => {
  const doc = draft(mealkit(t));
  assert.deepEqual([doc.step, doc.deployable_count, doc.distance_threshold], ['balance', 2, 'other-deployable']);
});

test('draft rates R1 as the oracle does', (t) => {
  assert.deepEqual(pick(byId(draft(mealkit(t)), 'R1')), ORACLE.R1);
});

test('draft rates R2 as the oracle does', (t) => {
  assert.deepEqual(pick(byId(draft(mealkit(t)), 'R2')), ORACLE.R2);
});

test('draft rates the external billing to stripe integration as the oracle does', (t) => {
  assert.deepEqual(pick(byId(draft(mealkit(t)), 'EXT-billing-stripe')), ORACLE['EXT-billing-stripe']);
});

test('draft rates the CC1 distance and volatility as the oracle does', (t) => {
  const cc1 = byId(draft(mealkit(t)), 'CC1');
  assert.deepEqual([cc1.distance, cc1.distance_score, cc1.distance_high, cc1.volatility, cc1.volatility_score],
    ['other-deployable', 3, true, 'high', 3]);
});

test('draft leaves every strength unconfirmed', (t) => {
  assert.deepEqual(draft(mealkit(t)).integrations.map(confirmedOf), [false, false, false, false]);
});

test('draft --out writes the candidate to a file and prints nothing', (t) => {
  const dir = mealkit(t);
  const out = path.join(path.dirname(dir), 'candidate.json');
  const run = ddd('balance', 'draft', dir, '--out', out);
  assert.equal(run.status, 0, output(run));
  assert.equal(run.stdout, '');
  assert.equal(JSON.parse(fs.readFileSync(out, 'utf8')).integrations.length, 4);
});

test('draft takes the most demanding subdomain of a mixed context', (t) => {
  const dir = mealkit(t);
  mixBillingSubdomains(dir);
  const r2 = byId(draft(dir), 'R2');
  assert.deepEqual([r2.volatility, r2.volatility_score], ['low', 2]);
});

test('draft rates a shared database as intrusive', (t) => {
  const dir = mealkit(t);
  setMechanism(dir, 0, 'shared-db');
  const r1 = byId(draft(dir), 'R1');
  assert.deepEqual([r1.strength, r1.strength_score], ['intrusive', 4]);
});

test('draft rates a conformist relationship as model', (t) => {
  const dir = mealkit(t);
  setRelationshipPattern(dir, 1, 'conformist');
  const r2 = byId(draft(dir), 'R2');
  assert.deepEqual([r2.strength, r2.strength_score, r2.verdict], ['model', 2, 'balanced']);
});

test('draft rates a partnership as functional', (t) => {
  const dir = mealkit(t);
  setRelationshipPattern(dir, 1, 'partnership');
  const r2 = byId(draft(dir), 'R2');
  assert.deepEqual([r2.strength, r2.strength_score], ['functional', 3]);
});

test('with 2 deployables another module is a low distance', (t) => {
  const r1 = byId(draft(mealkit(t)), 'R1');
  assert.deepEqual([r1.distance, r1.distance_high], ['other-module', false]);
});

test('with 1 deployable another module is a high distance', (t) => {
  const dir = mealkit(t);
  oneDeployable(dir);
  const doc = draft(dir);
  assert.deepEqual([doc.deployable_count, doc.distance_threshold], [1, 'other-module']);
  assert.deepEqual([byId(doc, 'R1').distance, byId(doc, 'R1').distance_high], ['other-module', true]);
});

test('check rejects distance_high that ignores a 1-deployable threshold', (t) => {
  const dir = workspace(t, 'run1');
  oneDeployable(dir);
  updateJson(dir, BALANCE, { deployable_count: 1, distance_threshold: 'other-module' });
  assertCheckFails(dir, /R1.*distance_high/);
});

test('check rejects a deployable_count that differs from organise', (t) => {
  const dir = workspace(t, 'run1');
  oneDeployable(dir);
  assertCheckFails(dir, /deployable_count/);
});

test('check accepts the rated mealkit workspace', (t) => {
  assertCheckPasses(workspace(t, 'run1'));
});

test('check rejects an unconfirmed strength', (t) => {
  const dir = workspace(t, 'run1');
  patchIntegration(dir, 'R2', { strength_confirmed: false });
  assertCheckFails(dir, /R2.*strength_confirmed/);
});

test('check rejects a wrong verdict', (t) => {
  const dir = workspace(t, 'run1');
  patchIntegration(dir, 'R2', { verdict: 'unbalanced' });
  assertCheckFails(dir, /R2.*verdict/);
});

test('check rejects a score that is not the product of the 3 scores', (t) => {
  const dir = workspace(t, 'run1');
  patchIntegration(dir, 'R2', { score: 4 });
  assertCheckFails(dir, /R2.*score/);
});

test('check rejects a score that does not match its rating', (t) => {
  const dir = workspace(t, 'run1');
  patchIntegration(dir, 'R2', { strength_score: 2, score: 6 });
  assertCheckFails(dir, /R2.*strength_score/);
});

test('check rejects a relationship with no integration', (t) => {
  const dir = workspace(t, 'run1');
  dropItem(dir, 'integrations', 'R2');
  assertCheckFails(dir, /R2/);
});

test('balanced verdict: high strength and high distance pass with justified low volatility', (t) => {
  const dir = workspace(t, 'run1');
  applyVerdict(dir, 'balanced');
  assertCheckPasses(dir);
});

test('balanced verdict with high strength and distance needs low-volatility evidence', (t) => {
  const dir = workspace(t, 'run1');
  applyVerdict(dir, 'balanced');
  patchIntegration(dir, 'CC1', { volatility_evidence: ' ' });
  assertCheckFails(dir, /CC1.*volatility_evidence/);
});

test('unbalanced verdict passes with its remedy, note and open decision', (t) => {
  const dir = workspace(t, 'run1');
  applyVerdict(dir, 'unbalanced');
  assertCheckPasses(dir);
});

test('unbalanced verdict needs a remedy', (t) => {
  const dir = workspace(t, 'run1');
  applyVerdict(dir, 'unbalanced');
  deleteKey(dir, 'CC1', 'remedy');
  assertCheckFails(dir, /CC1.*remedy/);
});

test('unbalanced verdict needs a note addressed to the owner step', (t) => {
  const dir = workspace(t, 'run1');
  applyVerdict(dir, 'unbalanced');
  patchItem(dir, BALANCE, 'notes_for_downstream', 'N2', { for: ['organise'] });
  assertCheckFails(dir, /CC1.*N2.*connect/);
});

test('unbalanced verdict needs its decision to stay open', (t) => {
  const dir = workspace(t, 'run1');
  applyVerdict(dir, 'unbalanced');
  patchItem(dir, BALANCE, 'decisions', 'D2', { chosen: 'A' });
  assertCheckFails(dir, /CC1.*D2.*open/);
});

test('unbalanced verdict needs its decision to exist', (t) => {
  const dir = workspace(t, 'run1');
  applyVerdict(dir, 'unbalanced');
  dropItem(dir, 'decisions', 'D2');
  assertCheckFails(dir, /CC1.*D2/);
});

test('remedy lower-strength belongs to connect', (t) => {
  assertCheckPasses(unbalancedWithRemedy(t, 'lower-strength', 'connect'));
});

test('remedy lower-distance belongs to organise', (t) => {
  assertCheckPasses(unbalancedWithRemedy(t, 'lower-distance', 'organise'));
});

test('remedy merge-or-split belongs to decompose', (t) => {
  assertCheckPasses(unbalancedWithRemedy(t, 'merge-or-split', 'decompose'));
});

test('check rejects a remedy whose owner step does not match its action', (t) => {
  assertCheckFails(unbalancedWithRemedy(t, 'lower-distance', 'connect'), /CC1.*lower-distance.*organise/);
});

test('low-cohesion with high volatility needs an open decision', (t) => {
  const dir = workspace(t, 'run1');
  updateJson(dir, BALANCE, { decisions: [] });
  assertCheckFails(dir, /R1.*D1/);
});

test('low-cohesion with high volatility needs a note', (t) => {
  const dir = workspace(t, 'run1');
  updateJson(dir, BALANCE, { notes_for_downstream: [] });
  assertCheckFails(dir, /R1.*N1/);
});

test('low-cohesion with high volatility names decompose or organise as owner', (t) => {
  const dir = workspace(t, 'run1');
  patchRemedy(dir, 'R1', { action: 'lower-strength', owner_step: 'connect' });
  patchItem(dir, BALANCE, 'notes_for_downstream', 'N1', { for: ['connect'] });
  assertCheckFails(dir, /R1.*decompose.*organise/);
});

test('low-cohesion with low volatility passes with a warning note and no decision', (t) => {
  const dir = workspace(t, 'run1');
  applyVerdict(dir, 'low-cohesion');
  const run = ddd('balance', 'check', dir);
  assert.equal(run.status, 0, output(run));
  assert.match(output(run), /warning: .*R1.*low-cohesion/);
});

test('low-cohesion with low volatility still needs its warning note', (t) => {
  const dir = workspace(t, 'run1');
  applyVerdict(dir, 'low-cohesion');
  deleteKey(dir, 'R1', 'note_id');
  assertCheckFails(dir, /R1.*note/);
});

test('validate accepts the rated balance step', (t) => {
  const run = ddd('validate', workspace(t, 'run1'));
  assert.equal(run.status, 0, output(run));
});

test('validate runs the balance check', (t) => {
  const dir = workspace(t, 'run1');
  patchIntegration(dir, 'R2', { verdict: 'unbalanced' });
  const run = ddd('validate', dir);
  assert.equal(run.status, 1, output(run));
  assert.match(run.stdout, /\[balance\] .*R2.*verdict/);
});

const balanceNote = (owner, from) => ({ id: 'N9', ...from, for: [owner], kind: 'boundary', text: 'balance N1: decide whether billing stays its own context' });

test('decompose check accepts a note that comes from balance', (t) => {
  const dir = workspace(t, 'run1');
  updateJson(dir, DECOMPOSE, { notes_for_downstream: [balanceNote('decompose', { from: 'balance' })] });
  assert.doesNotMatch(output(ddd('decompose', 'check', dir)), /N9.*not a later step/);
});

test('decompose check flags an earlier-step note that does not come from balance', (t) => {
  const dir = workspace(t, 'run1');
  updateJson(dir, DECOMPOSE, { notes_for_downstream: [balanceNote('decompose', {})] });
  assert.match(output(ddd('decompose', 'check', dir)), /N9.*not a later step/);
});

test('discover lint accepts a note that comes from balance', (t) => {
  const dir = workspace(t, 'run1');
  updateJson(dir, '02-discover/discover.json', { notes_for_downstream: [balanceNote('discover', { from: 'balance' })] });
  assert.doesNotMatch(output(ddd('discover', 'lint', dir)), /N9.*later steps only/);
});

test('validate --status hides a balance note while its owner step is done', (t) => {
  assert.doesNotMatch(ddd('validate', workspace(t, 'run1'), '--status').stdout, /\[balance N1\]/);
});

test('validate --status shows a balance note once its owner step is stale', (t) => {
  const dir = workspace(t, 'run1');
  const mark = ddd('mark', '--dir', dir, 'decompose', 'stale');
  assert.equal(mark.status, 0, output(mark));
  const run = ddd('validate', dir, '--status');
  assert.match(run.stdout, /notes addressed to ddd-decompose from upstream:\n(?:.*\n)*?\s+\[balance N1\]/);
});

const SECTION_START = '<section id="balance"';
const balanceSection = (html) => html.slice(html.indexOf(SECTION_START), html.indexOf('</section>', html.indexOf(SECTION_START)));
const rowIds = (html) => [...html.matchAll(/data-balance-row="([^"]+)"/g)].map((m) => m[1]);
const COLUMNS = ['Integration', 'Strength', 'Distance', 'Volatility', 'Verdict', 'Score', 'Evidence', 'Remedy/Owner'];
const headerCells = (html) => [...html.matchAll(/<th[^>]*>([^<]*)<\/th>/g)].map((m) => m[1]);

function review(dir) {
  const run = ddd('review', dir, '--no-diagrams');
  assert.equal(run.status, 0, output(run));
  return fs.readFileSync(path.join(dir, 'review.html'), 'utf8');
}

test('review renders the Coupling Balance table with every column', (t) => {
  const section = balanceSection(review(workspace(t, 'run1')));
  assert.match(section, /Coupling Balance/);
  assert.deepEqual(headerCells(section), COLUMNS);
});

test('review sorts the Coupling Balance rows by score', (t) => {
  const section = balanceSection(review(workspace(t, 'run1')));
  assert.deepEqual(rowIds(section), ['CC1', 'R1', 'EXT-billing-stripe', 'R2']);
  assert.match(section, /merge-or-split.*decompose/);
  assert.doesNotMatch(section, /data-run2-status/);
});

test('review shows the Run 2 badge and delta when balance-final.json exists', (t) => {
  const section = balanceSection(review(workspace(t, 'run1', 'run2')));
  assert.match(section, /data-run2-status="pass"/);
  assert.match(section, /data-delta-row="GW-fulfilment-courier"[^>]*data-change="added"/);
});

test('review lists balance check errors in the worklist', (t) => {
  const dir = workspace(t, 'run1');
  patchIntegration(dir, 'R2', { strength_confirmed: false });
  const html = review(dir);
  assert.match(html, /ddd balance check/);
  assert.match(html, /R2[^<]*strength_confirmed/);
});

test('final passes on a clean workspace and changes no file', (t) => {
  const dir = workspace(t, 'run1', 'run2');
  const before = [readText(dir, 'manifest.json'), readText(dir, BALANCE)];
  const run = ddd('balance', 'final', dir);
  assert.equal(run.status, 0, output(run));
  assert.deepEqual([readText(dir, 'manifest.json'), readText(dir, BALANCE)], before);
});

test('final keeps steps 08 to 10 done', (t) => {
  const dir = workspace(t, 'run1', 'run2');
  ddd('balance', 'final', dir);
  const status = ddd('validate', dir, '--status').stdout;
  assert.deepEqual(['define', 'code', 'contracts'].map((s) => statusOf(status, s)), ['done', 'done', 'done']);
});

test('final fails without balance-final.md', (t) => {
  const dir = workspace(t, 'run1', 'run2');
  fs.rmSync(path.join(dir, '07-balance', 'balance-final.md'));
  assertFinalFails(dir, /balance-final\.md/);
});

test('final fails on an unbalanced Run 2 integration', (t) => {
  const dir = workspace(t, 'run1', 'run2');
  patchItem(dir, FINAL, 'integrations', 'CC1', { strength: 'model', strength_score: 2, verdict: 'unbalanced', score: 18 });
  assertFinalFails(dir, /CC1.*unbalanced/);
});

test('final fails when a contract payload carries a foreign domain type', (t) => {
  const dir = workspace(t, 'run1', 'run2');
  leakRecipeId(dir);
  assertFinalFails(dir, /week-charged.*recipe.*RecipeId.*subscriptions/);
});

test('final accepts a foreign type that a shared kernel authorizes', (t) => {
  const dir = workspace(t, 'run1', 'run2');
  leakRecipeId(dir);
  addSharedKernel(dir);
  const run = ddd('balance', 'final', dir);
  assert.equal(run.status, 0, output(run));
});

test('final fails when Slice 0 has no fitness test for a boundary', (t) => {
  const dir = workspace(t, 'run1', 'run2');
  removeLine(dir, PLAN, /^- R2 fitness test.*\n/m);
  assertFinalFails(dir, /Slice 0.*R2/);
});

test('final fails when Slice 0 has no frozen-baseline rule', (t) => {
  const dir = workspace(t, 'run1', 'run2');
  removeLine(dir, PLAN, /^Frozen baseline.*\n/m);
  assertFinalFails(dir, /Slice 0.*frozen baseline/);
});

test('final --draft starts Run 2 from the Run 1 integrations', (t) => {
  const doc = finalDraft(t);
  assert.deepEqual([doc.run, doc.run_1_produced_at], [2, '2026-08-29T10:00:00Z']);
  assert.deepEqual(doc.integrations.map(idOf), ['R1', 'R2', 'CC1', 'EXT-billing-stripe']);
  assert.deepEqual(doc.integrations.map(confirmedOf), [false, false, false, false]);
});

test('final --draft lists the gateways and response shapes', (t) => {
  const refs = finalDraft(t).sources.map(sourceRef);
  assert.deepEqual(RUN2_SOURCES.filter(missingFrom(refs)), []);
});

test('final --draft writes no file', (t) => {
  const dir = workspace(t, 'run1');
  ddd('balance', 'final', dir, '--draft');
  assert.equal(fs.existsSync(path.join(dir, FINAL)), false);
});

const STEP_FILES = {
  decompose: DECOMPOSE,
  strategize: '04-strategize/strategize.json',
  connect: '05-connect/connect.json',
  organise: '06-organise/organise.json',
  discover: '02-discover/discover.json',
};
const fixtureJson = (root, rel) => JSON.parse(fs.readFileSync(path.join(root, rel), 'utf8'));
const stepEntry = ([step, rel]) => [step, fixtureJson(MEALKIT, rel)];
const draftSteps = () => Object.fromEntries(Object.entries(STEP_FILES).map(stepEntry));
const run1Doc = () => fixtureJson(path.join(FIXTURES, 'run1'), BALANCE);
const verdictFixture = (name) => fixtureJson(path.join(FIXTURES, 'verdicts'), `${name}.json`);
const isId = (id) => (x) => x.id === id;
const ofId = (id) => (list) => list.filter(isId(id));
const changeOf = (d) => [d.id, d.change];
const sourceRefOf = (i) => i.source_ref;
const noteSummary = (n) => [n.id, n.kind, n.for, n.text];

function draftWith(edit) {
  const steps = draftSteps();
  edit(steps);
  return draftBalance(steps, null);
}

function withVerdict(name) {
  const doc = run1Doc();
  const fixture = verdictFixture(name);
  doc.integrations = replaceById(doc.integrations, fixture.integration);
  return Object.assign(doc, withoutIntegration(fixture));
}

const subscriptionsGeneric = (steps) => { findSubdomain(steps, 'subscriptions').type = 'generic'; };
const findSubdomain = (steps, name) => steps.strategize.classifications.find((c) => c.subdomain === name);
const noClassifications = (steps) => { steps.strategize.classifications = []; };
const distributedConcern = (steps) => { steps.connect.coupling_concerns[0].smell = 'distributed-transaction'; };
const splitTeams = (steps) => { steps.organise.teams = [{ id: 'a', owns_contexts: ['subscriptions'] }, { id: 'b', owns_contexts: ['billing', 'fulfilment'] }]; };
const addMessage = (message) => (steps) => { steps.connect.messages.push(message); };
const dropDeployableCount = (steps) => { delete steps.organise.deployable_count; };

function undecidedR2(steps) {
  delete steps.decompose.relationships[1].pattern;
  steps.connect.integration_patterns = [];
}

function bankParty(steps) {
  delete steps.discover;
  steps.connect.parties = [{ id: 'bank', kind: 'external-system' }, { id: 'subscriber', kind: 'user' }];
  steps.connect.messages.push({ id: 'pay-out', producer: 'billing', consumers: ['bank'] });
}

test('draft adds a risk note for low-cohesion with low volatility', () => {
  const doc = draftWith(subscriptionsGeneric);
  assert.equal(byId(doc, 'R1').note_id, 'N1');
  assert.deepEqual(doc.notes_for_downstream.map(noteSummary), [['N1', 'risk', ['decompose'], 'R1 is low-cohesion with low volatility (score 2). No decision is needed.']]);
  assert.deepEqual(doc.decisions, []);
});

test('draft rates a context with no classified subdomain as volatile', () => {
  const r1 = byId(draftWith(noClassifications), 'R1');
  assert.deepEqual([r1.volatility, r1.volatility_score, r1.volatility_evidence],
    ['high', 3, 'strategize: subscriptions has no classified subdomain, so it rates as volatile']);
});

test('draft rates a distributed-transaction concern as functional', () => {
  const cc1 = byId(draftWith(distributedConcern), 'CC1');
  assert.deepEqual([cc1.strength, cc1.strength_evidence], ['functional', 'CC1: concern smell distributed-transaction']);
});

test('draft marks a relationship with no pattern and no mechanism as undecided', () => {
  const r2 = byId(draftWith(undecidedR2), 'R2');
  assert.deepEqual([r2.pattern, r2.mechanism, r2.strength_evidence], ['undecided', 'undecided', 'R2: pattern undecided drafts as model']);
});

test('draft rates contexts of different teams as other-team', () => {
  const r1 = byId(draftWith(splitTeams), 'R1');
  assert.deepEqual([r1.distance, r1.distance_evidence], ['other-team', 'organise: subscriptions and billing have different owners, or one is an external system']);
});

test('draft keeps 1 integration for each external pair', () => {
  const doc = draftWith(addMessage({ id: 'refund-card', producer: 'billing', consumers: ['stripe'], contract: 'conformist' }));
  assert.deepEqual(ofId('EXT-billing-stripe')(doc.integrations).map(sourceRefOf), ['charge-card']);
});

test('draft takes the delivery of an external message that no flow step carries', () => {
  const ext = byId(draftWith(addMessage({ id: 'book-courier', producer: 'fulfilment', consumers: ['courier'], delivery: 'async' })), 'EXT-fulfilment-courier');
  assert.deepEqual([ext.upstream, ext.downstream, ext.pattern, ext.mechanism], ['courier', 'fulfilment', 'undecided', 'async']);
});

test('draft marks an external message with no delivery as undecided', () => {
  const ext = byId(draftWith(addMessage({ id: 'book-courier', producer: 'fulfilment', consumers: ['courier'] })), 'EXT-fulfilment-courier');
  assert.equal(ext.mechanism, 'undecided');
});

test('draft reads external systems from the connect parties', () => {
  const ids = draftWith(bankParty).integrations.map(idOf);
  assert.deepEqual(ids, ['R1', 'R2', 'CC1', 'EXT-billing-bank']);
});

test('draft counts the deployables when organise has no deployable_count', () => {
  const doc = draftWith(dropDeployableCount);
  assert.deepEqual([doc.deployable_count, doc.distance_threshold], [2, 'other-deployable']);
});

test('draft defaults the mode and depth without a manifest', () => {
  const doc = draftBalance(draftSteps(), null);
  assert.deepEqual([doc.mode, doc.depth], ['interactive', 'standard']);
});

test('draft copies the mode and depth of the manifest', () => {
  const doc = draftBalance(draftSteps(), { mode: 'auto', depth: 'light' });
  assert.deepEqual([doc.mode, doc.depth, doc.inputs[0]], ['auto', 'light', 'ddd/03-decompose/decompose.json']);
});

test('integration math reports a distance_score that does not match the distance', () => {
  const problems = integrationMath({ ...byId(run1Doc(), 'R2'), distance_score: 2 }, 'other-deployable');
  assert.ok(problems.includes('integrations[R2]: distance_score 2 does not match distance other-deployable (3)'), problems.join('\n'));
});

test('integration math reports a volatility_score that does not match the volatility', () => {
  const problems = integrationMath({ ...byId(run1Doc(), 'R2'), volatility_score: 3 }, 'other-deployable');
  assert.ok(problems.includes('integrations[R2]: volatility_score 3 does not match volatility low'), problems.join('\n'));
});

test('check reports a missing balance document', () => {
  assert.deepEqual(run1Problems(null, {}), { errors: ['07-balance/balance.json is missing - run ddd balance draft'], warnings: [] });
});

test('check reports a distance_threshold that the deployable count does not give', () => {
  const doc = { ...run1Doc(), distance_threshold: 'other-module' };
  assert.ok(run1Problems(doc, draftSteps()).errors.includes('distance_threshold is other-module but deployable_count 2 gives other-deployable'));
});

test('check needs the warning note to have kind risk', () => {
  const doc = withVerdict('low-cohesion');
  doc.notes_for_downstream[0].kind = 'boundary';
  assert.deepEqual(run1Problems(doc, draftSteps()).errors, ['integrations[R1]: note N1 must have kind risk']);
});

test('check needs the warning note to exist', () => {
  const doc = { ...withVerdict('low-cohesion'), notes_for_downstream: [] };
  assert.deepEqual(run1Problems(doc, draftSteps()).errors, ['integrations[R1]: note N1 is missing from notes_for_downstream']);
});

test('check needs the warning note to go to decompose or organise', () => {
  const doc = withVerdict('low-cohesion');
  doc.notes_for_downstream[0].for = ['connect'];
  assert.deepEqual(run1Problems(doc, draftSteps()).errors, ['integrations[R1]: note N1 is not addressed to decompose or organise']);
});

test('check skips the coverage rule without decompose and connect', () => {
  assert.deepEqual(run1Problems(run1Doc(), { organise: draftSteps().organise }).errors, []);
});

test('check reports only schema errors for a balance document that breaks the schema', (t) => {
  const dir = workspace(t, 'run1');
  updateJson(dir, BALANCE, { integrations: 'none' });
  const result = checkWorkspace(dir);
  assert.ok(result.errors.length > 0);
  assert.deepEqual([result.errors.filter((e) => e.startsWith('balance')).length, result.warnings], [result.errors.length, []]);
});

function patchSchema(dir, name, edit) {
  const rel = `10-contracts/schemas/${name}.schema.json`;
  const schema = readJson(dir, rel);
  edit(schema);
  writeJson(dir, rel, schema);
}

const run2Workspace = (t) => workspace(t, 'run1', 'run2');
const finalErrors = (dir) => verifyFinal(dir).errors;
const refProperty = (name, type) => (schema) => { schema.properties[name] = { $ref: `#/$defs/${type}` }; schema.$defs = { [type]: { type: 'string' } }; };

const SUBSCRIPTION_LEAK = 'contract choose-meals: field subscription publishes the internal aggregate type Subscription of subscriptions as a cross-context contract type';

test('final reports an internal aggregate of its own context once for each code entry that names it', (t) => {
  const dir = run2Workspace(t);
  patchSchema(dir, 'choose-meals', refProperty('subscription', 'Subscription'));
  assert.deepEqual(finalErrors(dir), [SUBSCRIPTION_LEAK, SUBSCRIPTION_LEAK]);
});

test('final accepts a contract that carries a value object of its own context', (t) => {
  const dir = run2Workspace(t);
  patchSchema(dir, 'choose-meals', refProperty('recipe', 'RecipeId'));
  assert.deepEqual(finalErrors(dir), []);
});

function nestedTypes(schema) {
  schema['x-type'] = 'MealsChosen';
  schema.properties.lines = { type: 'array', items: { allOf: [{ title: 'WeekChoice' }] } };
  schema.properties.extra = { type: 'object', additionalProperties: { 'x-domain-type': 'Week' } };
}

test('final finds domain types at the root and inside items, allOf and additionalProperties', (t) => {
  const dir = run2Workspace(t);
  patchSchema(dir, 'week-charged', nestedTypes);
  assert.deepEqual(finalErrors(dir), [
    'contract week-charged: field (root) carries domain type MealsChosen of bounded context subscriptions',
    'contract week-charged: field lines carries domain type WeekChoice of bounded context subscriptions',
    'contract week-charged: field extra carries domain type Week of bounded context subscriptions',
  ]);
});

test('final reads a contract schema whose name does not end in .schema.json', (t) => {
  const dir = run2Workspace(t);
  patchSchema(dir, 'week-charged', refProperty('recipe', 'RecipeId'));
  fs.renameSync(path.join(dir, '10-contracts/schemas/week-charged.schema.json'), path.join(dir, '10-contracts/schemas/week-charged.json'));
  patchItem(dir, '10-contracts/contracts.json', 'entries', 'week-charged', { schema: 'ddd/10-contracts/schemas/week-charged.json' });
  assert.deepEqual(finalErrors(dir), ['contract week-charged: field recipe carries domain type RecipeId of bounded context subscriptions']);
});

test('final reports a missing implementation plan', (t) => {
  const dir = run2Workspace(t);
  fs.rmSync(path.join(dir, PLAN));
  assert.deepEqual(finalErrors(dir), ['Slice 0: 09-code/implementation-plan.md is missing']);
});

test('final reports a plan with no Slice 0 section', (t) => {
  const dir = run2Workspace(t);
  writeText(dir, PLAN, '# Plan\n\n## Slice 1\n- R1 fitness test\n');
  assert.deepEqual(finalErrors(dir), ['Slice 0: 09-code/implementation-plan.md has no Slice 0 section']);
});

test('final reads a Slice 0 section that runs to the end of the plan', (t) => {
  const dir = run2Workspace(t);
  writeText(dir, PLAN, readText(dir, PLAN).split('## Slice 1')[0]);
  assert.deepEqual(finalErrors(dir), []);
});

test('final reports a missing balance-final.json', (t) => {
  const dir = run2Workspace(t);
  fs.rmSync(path.join(dir, FINAL));
  const result = verifyFinal(dir);
  assert.deepEqual([result.errors, result.warnings, result.doc], [['07-balance/balance-final.json is missing - run ddd balance final --draft'], [], null]);
});

test('final reports a balance-final.json that is not JSON', (t) => {
  const dir = run2Workspace(t);
  writeText(dir, FINAL, 'not json');
  assert.deepEqual(finalErrors(dir), ['07-balance/balance-final.json is not valid JSON']);
});

function defineOutbound(dir, context, outbound) {
  const rel = '08-define/define.json';
  const doc = readJson(dir, rel);
  findContext(doc.canvases, context).outbound = outbound;
  writeJson(dir, rel, doc);
}

const findContext = (list, context) => list.find((c) => c.context === context);
const sourceText = (doc, ref) => doc.sources.find((s) => s.ref === ref)?.text;

function addPorts(dir, context, ports) {
  const rel = '09-code/code.json';
  const doc = readJson(dir, rel);
  findContext(doc.contexts, context).ports.push(...ports);
  writeJson(dir, rel, doc);
}

test('final --draft adds 1 integration for each new define pair', (t) => {
  const dir = workspace(t, 'run1');
  dropItem(dir, 'integrations', 'R2');
  defineOutbound(dir, 'fulfilment', [{ collaborator: 'billing', relationship: 'conformist' }]);
  const doc = draftFinal(dir);
  assert.deepEqual(doc.integrations.map(idOf), ['R1', 'CC1', 'EXT-billing-stripe', 'DEF-billing-fulfilment']);
  assert.deepEqual([byId(doc, 'DEF-billing-fulfilment').pattern, byId(doc, 'DEF-billing-fulfilment').source_ref], ['published-language', 'define:billing']);
});

test('final --draft lists a driven port with an ACL description as a gateway', (t) => {
  const dir = workspace(t, 'run1');
  addPorts(dir, 'billing', [{ name: 'StripeAdapter', kind: 'driven', description: 'ACL in front of Stripe' }, { name: 'TaxGateway', kind: 'driven' }]);
  const doc = draftFinal(dir);
  assert.deepEqual([sourceText(doc, 'code:billing:StripeAdapter'), sourceText(doc, 'code:billing:TaxGateway')], ['ACL in front of Stripe', '']);
});

test('final --draft leaves run_1_produced_at empty when Run 1 has no produced_at', (t) => {
  const dir = workspace(t, 'run1');
  updateJson(dir, BALANCE, { produced_at: undefined });
  assert.equal(draftFinal(dir).run_1_produced_at, '');
});

const rated = (id, verdict, score) => ({ id, verdict, score });

test('balance delta names added, removed, changed and unchanged integrations', () => {
  const run1 = { integrations: [rated('A', 'balanced', 2), rated('B', 'balanced', 3), rated('C', 'balanced', 4)] };
  const final = { integrations: [rated('A', 'balanced', 2), rated('B', 'balanced', 6), rated('D', 'unbalanced', 9)] };
  assert.deepEqual(balanceDelta(run1, final).map(changeOf), [['A', 'unchanged'], ['B', 'changed'], ['C', 'removed'], ['D', 'added']]);
});

test('balance delta names a changed verdict at the same score', () => {
  const delta = balanceDelta({ integrations: [rated('A', 'balanced', 2)] }, { integrations: [rated('A', 'low-cohesion', 2)] });
  assert.deepEqual(delta.map(changeOf), [['A', 'changed']]);
});

test('balance delta without Run 1 marks every integration as added', () => {
  assert.deepEqual(balanceDelta(null, { integrations: [rated('A', 'balanced', 2)] }), [{ id: 'A', before: null, after: rated('A', 'balanced', 2), change: 'added' }]);
});

const pageOf = (doc, balanceFinal) => secBalance({ steps: { balance: doc } }, { balanceFinal }).html;
const pageDoc = (...integrations) => ({ distance_threshold: 'other-deployable', deployable_count: 2, integrations });

test('the balance table shows an empty state before step 7 runs', () => {
  const html = secBalance({ steps: {} }, {}).html;
  assert.match(html, /<p class="x-empty">Nothing here yet: step 7 \(balance\) rates every integration once it runs\.<\/p>/);
});

test('the balance table shows the warning note of an integration', () => {
  assert.match(pageOf(pageDoc({ id: 'R1', verdict: 'low-cohesion', score: 2, note_id: 'N1' })), /warning note N1/);
});

test('the balance table shows a dash for an integration with no remedy and no note', () => {
  assert.match(pageOf(pageDoc({ id: 'R2', verdict: 'balanced', score: 3 })), /<td>&mdash;<\/td>/);
});

test('the balance table gives an unknown verdict a plain chip', () => {
  assert.match(pageOf(pageDoc({ id: 'R2', verdict: 'odd', score: 3 })), /<span class="x-chip">odd<\/span>/);
});

test('the balance table skips rows that are not objects', () => {
  const html = pageOf(pageDoc('junk', { id: 'R2', verdict: 'balanced', score: 3 }));
  assert.deepEqual([rowIds(html), html.match(/data-count="(\d+)"/)[1]], [['R2'], '1']);
});

test('the balance table shows a failed Run 2 without a delta when it has no document', () => {
  const html = pageOf(pageDoc(), { errors: ['boom'], warnings: ['careful'], doc: null });
  assert.match(html, /data-run2-status="fail"/);
  assert.match(html, /1 error\(s\), 1 warning\(s\)/);
  assert.doesNotMatch(html, /balance-delta/);
});

test('balance exits 2 for a directory that does not exist', (t) => {
  const run = ddd('balance', 'check', path.join(tempRoot(t), 'absent'));
  assert.equal(run.status, 2, output(run));
  assert.match(run.stderr, /^error: .*absent does not exist\n$/);
});

test('final --draft exits 1 without Run 1', (t) => {
  const run = ddd('balance', 'final', mealkit(t), '--draft');
  assert.equal(run.status, 1, output(run));
  assert.equal(run.stderr, 'error: 07-balance/balance.json is missing - Run 1 comes first\n');
});

const USAGE_LINE = 'usage: ddd balance draft|check|final <dir> [--out FILE] [--draft]';

test('balance rejects an unknown verb with exit 2', (t) => {
  const run = ddd('balance', 'bogus', mealkit(t));
  assert.equal(run.status, 2, output(run));
  assert.equal(run.stderr, `${USAGE_LINE}\nddd balance: error: unknown verb 'bogus' (choose from draft, check, final)\n`);
});

test('balance rejects a second directory with exit 2', (t) => {
  const run = ddd('balance', 'check', mealkit(t), 'extra');
  assert.equal(run.status, 2, output(run));
  assert.match(run.stderr, /ddd balance: error: unrecognized arguments: extra\n$/);
});

test('balance rejects --out with no file with exit 2', (t) => {
  const run = ddd('balance', 'draft', mealkit(t), '--out');
  assert.equal(run.status, 2, output(run));
  assert.match(run.stderr, /ddd balance: error: argument --out: expected one argument\n$/);
});

test('balance --help prints the usage', () => {
  const run = ddd('balance', '--help');
  assert.deepEqual([run.status, run.stdout], [0, `${USAGE_LINE}\n`]);
});
