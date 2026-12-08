import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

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
