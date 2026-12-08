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

function workspace(t, ...overlays) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'ddd-balance-'));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  const dir = path.join(root, 'ddd');
  fs.cpSync(MEALKIT, dir, { recursive: true });
  for (const overlay of overlays) fs.cpSync(path.join(FIXTURES, overlay), dir, { recursive: true });
  if (overlays.length) markStatus(dir, 'balance', 'done');
  return dir;
}

const ddd = (...args) => spawnSync(process.execPath, [BIN, ...args], {
  encoding: 'utf8',
  env: { ...process.env, DDD_NO_RENDER: '1' },
});
const output = (run) => run.stdout + run.stderr;
const readJson = (dir, rel) => JSON.parse(fs.readFileSync(path.join(dir, rel), 'utf8'));
const writeJson = (dir, rel, value) => fs.writeFileSync(path.join(dir, rel), JSON.stringify(value, null, 2) + '\n');
const readText = (dir, rel) => fs.readFileSync(path.join(dir, rel), 'utf8');
const writeText = (dir, rel, text) => fs.writeFileSync(path.join(dir, rel), text);
const BALANCE = '07-balance/balance.json';

function editJson(dir, rel, change) {
  const doc = readJson(dir, rel);
  change(doc);
  writeJson(dir, rel, doc);
}

function markStatus(dir, step, status) {
  editJson(dir, 'manifest.json', (m) => { m.steps[step] = { status, updated: '2026-08-29T10:00:00Z' }; });
}

const byId = (doc, id) => doc.integrations.find((i) => i.id === id);

function editIntegration(dir, id, change) {
  editJson(dir, BALANCE, (doc) => change(byId(doc, id), doc));
}

const replaceById = (list, item) => list.map((i) => (i.id === item.id ? item : i));

function applyVerdict(dir, name) {
  const fixture = JSON.parse(fs.readFileSync(path.join(FIXTURES, 'verdicts', `${name}.json`), 'utf8'));
  editJson(dir, BALANCE, (doc) => {
    doc.integrations = replaceById(doc.integrations, fixture.integration);
    if (fixture.notes_for_downstream) doc.notes_for_downstream = fixture.notes_for_downstream;
    if (fixture.decisions) doc.decisions = fixture.decisions;
  });
}

function draft(dir) {
  const run = ddd('balance', 'draft', dir);
  assert.equal(run.status, 0, output(run));
  return JSON.parse(run.stdout);
}

const pick = (i) => ({
  distance: i.distance, distance_score: i.distance_score, distance_high: i.distance_high,
  volatility: i.volatility, volatility_score: i.volatility_score,
  strength: i.strength, strength_score: i.strength_score, score: i.score, verdict: i.verdict,
});

function assertCheckPasses(dir) {
  const run = ddd('balance', 'check', dir);
  assert.equal(run.status, 0, output(run));
}

function assertCheckFails(dir, pattern) {
  const run = ddd('balance', 'check', dir);
  assert.equal(run.status, 1, output(run));
  assert.match(output(run), pattern);
}

const statusOf = (stdout, step) => stdout.split('\n').map((l) => l.split(/\s+/)).find((cols) => cols[0] === step)?.[1];

function oneDeployable(dir) {
  editJson(dir, '06-organise/organise.json', (org) => {
    org.deployables = [{ ...org.deployables[0], contexts: ['subscriptions', 'billing', 'fulfilment'] }];
    org.deployable_count = 1;
  });
}

test('draft on mealkit matches the hand-rated oracle', (t) => {
  const doc = draft(workspace(t));
  assert.equal(doc.step, 'balance');
  assert.equal(doc.deployable_count, 2);
  assert.equal(doc.distance_threshold, 'other-deployable');
  assert.deepEqual(pick(byId(doc, 'R1')), {
    distance: 'other-module', distance_score: 2, distance_high: false, volatility: 'high', volatility_score: 3,
    strength: 'contract', strength_score: 1, score: 6, verdict: 'low-cohesion',
  });
  assert.deepEqual(pick(byId(doc, 'R2')), {
    distance: 'other-deployable', distance_score: 3, distance_high: true, volatility: 'low', volatility_score: 1,
    strength: 'contract', strength_score: 1, score: 3, verdict: 'balanced',
  });
  assert.deepEqual(pick(byId(doc, 'EXT-billing-stripe')), {
    distance: 'other-team', distance_score: 4, distance_high: true, volatility: 'low', volatility_score: 1,
    strength: 'contract', strength_score: 1, score: 4, verdict: 'balanced',
  });
  const cc1 = byId(doc, 'CC1');
  assert.deepEqual([cc1.distance, cc1.distance_score, cc1.distance_high, cc1.volatility, cc1.volatility_score],
    ['other-deployable', 3, true, 'high', 3]);
  assert.deepEqual(doc.integrations.map((i) => i.strength_confirmed), [false, false, false, false]);
});

test('draft --out writes the candidate to a file and prints nothing', (t) => {
  const dir = workspace(t);
  const out = path.join(path.dirname(dir), 'candidate.json');
  const run = ddd('balance', 'draft', dir, '--out', out);
  assert.equal(run.status, 0, output(run));
  assert.equal(run.stdout, '');
  assert.equal(JSON.parse(fs.readFileSync(out, 'utf8')).integrations.length, 4);
});

test('draft takes the most demanding subdomain of a mixed context', (t) => {
  const dir = workspace(t);
  editJson(dir, '03-decompose/decompose.json', (dc) => {
    dc.bounded_contexts.find((b) => b.id === 'billing').subdomains = ['billing', 'fulfilment'];
  });
  assert.deepEqual([byId(draft(dir), 'R2').volatility, byId(draft(dir), 'R2').volatility_score], ['low', 2]);
});

test('draft rates strength from the integration pattern', (t) => {
  const dir = workspace(t);
  editJson(dir, '03-decompose/decompose.json', (dc) => { dc.relationships[1].pattern = 'conformist'; });
  editJson(dir, '05-connect/connect.json', (cn) => { cn.integration_patterns[0].mechanism = 'shared-db'; });
  const doc = draft(dir);
  assert.deepEqual([byId(doc, 'R1').strength, byId(doc, 'R1').strength_score], ['intrusive', 4]);
  assert.deepEqual([byId(doc, 'R2').strength, byId(doc, 'R2').strength_score, byId(doc, 'R2').verdict], ['model', 2, 'balanced']);
});

test('draft rates a partnership as functional', (t) => {
  const dir = workspace(t);
  editJson(dir, '03-decompose/decompose.json', (dc) => { dc.relationships[1].pattern = 'partnership'; });
  assert.deepEqual([byId(draft(dir), 'R2').strength, byId(draft(dir), 'R2').strength_score], ['functional', 3]);
});

test('the distance threshold follows the deployable count', (t) => {
  const two = draft(workspace(t));
  const dir = workspace(t);
  oneDeployable(dir);
  const one = draft(dir);
  assert.equal(one.deployable_count, 1);
  assert.equal(one.distance_threshold, 'other-module');
  assert.deepEqual([byId(one, 'R1').distance, byId(one, 'R1').distance_high], ['other-module', true]);
  assert.deepEqual([byId(two, 'R1').distance, byId(two, 'R1').distance_high], ['other-module', false]);
});

test('check rejects distance_high that ignores a 1-deployable threshold', (t) => {
  const dir = workspace(t, 'run1');
  oneDeployable(dir);
  editJson(dir, BALANCE, (doc) => { doc.deployable_count = 1; doc.distance_threshold = 'other-module'; });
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
  editIntegration(dir, 'R2', (i) => { i.strength_confirmed = false; });
  assertCheckFails(dir, /R2.*strength_confirmed/);
});

test('check rejects a wrong verdict', (t) => {
  const dir = workspace(t, 'run1');
  editIntegration(dir, 'R2', (i) => { i.verdict = 'unbalanced'; });
  assertCheckFails(dir, /R2.*verdict/);
});

test('check rejects a score that is not the product of the 3 scores', (t) => {
  const dir = workspace(t, 'run1');
  editIntegration(dir, 'R2', (i) => { i.score = 4; });
  assertCheckFails(dir, /R2.*score/);
});

test('check rejects a score that does not match its rating', (t) => {
  const dir = workspace(t, 'run1');
  editIntegration(dir, 'R2', (i) => { i.strength_score = 2; i.score = 6; });
  assertCheckFails(dir, /R2.*strength_score/);
});

test('check rejects a relationship with no integration', (t) => {
  const dir = workspace(t, 'run1');
  editJson(dir, BALANCE, (doc) => { doc.integrations = doc.integrations.filter((i) => i.id !== 'R2'); });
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
  editIntegration(dir, 'CC1', (i) => { i.volatility_evidence = ' '; });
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
  editIntegration(dir, 'CC1', (i) => { delete i.remedy; });
  assertCheckFails(dir, /CC1.*remedy/);
});

test('unbalanced verdict needs a note addressed to the owner step', (t) => {
  const dir = workspace(t, 'run1');
  applyVerdict(dir, 'unbalanced');
  editJson(dir, BALANCE, (doc) => { doc.notes_for_downstream.find((n) => n.id === 'N2').for = ['organise']; });
  assertCheckFails(dir, /CC1.*N2.*connect/);
});

test('unbalanced verdict needs its decision to stay open', (t) => {
  const dir = workspace(t, 'run1');
  applyVerdict(dir, 'unbalanced');
  editJson(dir, BALANCE, (doc) => { doc.decisions.find((d) => d.id === 'D2').chosen = 'A'; });
  assertCheckFails(dir, /CC1.*D2.*open/);
});

test('unbalanced verdict needs its decision to exist', (t) => {
  const dir = workspace(t, 'run1');
  applyVerdict(dir, 'unbalanced');
  editJson(dir, BALANCE, (doc) => { doc.decisions = doc.decisions.filter((d) => d.id !== 'D2'); });
  assertCheckFails(dir, /CC1.*D2/);
});

function unbalancedWithRemedy(t, action, owner) {
  const dir = workspace(t, 'run1');
  applyVerdict(dir, 'unbalanced');
  editJson(dir, BALANCE, (doc) => {
    Object.assign(byId(doc, 'CC1').remedy, { action, owner_step: owner });
    doc.notes_for_downstream.find((n) => n.id === 'N2').for = [owner];
  });
  return dir;
}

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
  editJson(dir, BALANCE, (doc) => { doc.decisions = []; });
  assertCheckFails(dir, /R1.*D1/);
});

test('low-cohesion with high volatility needs a note', (t) => {
  const dir = workspace(t, 'run1');
  editJson(dir, BALANCE, (doc) => { doc.notes_for_downstream = []; });
  assertCheckFails(dir, /R1.*N1/);
});

test('low-cohesion with high volatility names decompose or organise as owner', (t) => {
  const dir = workspace(t, 'run1');
  editJson(dir, BALANCE, (doc) => {
    Object.assign(byId(doc, 'R1').remedy, { action: 'lower-strength', owner_step: 'connect' });
    doc.notes_for_downstream[0].for = ['connect'];
  });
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
  editIntegration(dir, 'R1', (i) => { delete i.note_id; });
  assertCheckFails(dir, /R1.*note/);
});

test('validate accepts the rated balance step', (t) => {
  const run = ddd('validate', workspace(t, 'run1'));
  assert.equal(run.status, 0, output(run));
});

test('validate runs the balance check', (t) => {
  const dir = workspace(t, 'run1');
  editIntegration(dir, 'R2', (i) => { i.verdict = 'unbalanced'; });
  const run = ddd('validate', dir);
  assert.equal(run.status, 1, output(run));
  assert.match(run.stdout, /\[balance\] .*R2.*verdict/);
});

const balanceNote = (owner, from) => ({ id: 'N9', ...from, for: [owner], kind: 'boundary', text: 'balance N1: decide whether billing stays its own context' });

test('decompose check accepts a note that comes from balance', (t) => {
  const dir = workspace(t, 'run1');
  editJson(dir, '03-decompose/decompose.json', (dc) => { dc.notes_for_downstream = [balanceNote('decompose', { from: 'balance' })]; });
  assert.doesNotMatch(output(ddd('decompose', 'check', dir)), /N9.*not a later step/);
});

test('decompose check flags an earlier-step note that does not come from balance', (t) => {
  const dir = workspace(t, 'run1');
  editJson(dir, '03-decompose/decompose.json', (dc) => { dc.notes_for_downstream = [balanceNote('decompose', {})]; });
  assert.match(output(ddd('decompose', 'check', dir)), /N9.*not a later step/);
});

test('discover lint accepts a note that comes from balance', (t) => {
  const dir = workspace(t, 'run1');
  editJson(dir, '02-discover/discover.json', (d) => { d.notes_for_downstream = [balanceNote('discover', { from: 'balance' })]; });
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

const balanceSection = (html) => html.slice(html.indexOf('<section id="balance"'), html.indexOf('</section>', html.indexOf('<section id="balance"')));
const rowIds = (html) => [...html.matchAll(/data-balance-row="([^"]+)"/g)].map((m) => m[1]);

function review(dir) {
  const run = ddd('review', dir, '--no-diagrams');
  assert.equal(run.status, 0, output(run));
  return fs.readFileSync(path.join(dir, 'review.html'), 'utf8');
}

test('review renders the Coupling Balance table sorted by score', (t) => {
  const section = balanceSection(review(workspace(t, 'run1')));
  assert.match(section, /Coupling Balance/);
  for (const col of ['Integration', 'Strength', 'Distance', 'Volatility', 'Verdict', 'Score', 'Evidence', 'Remedy/Owner']) {
    assert.match(section, new RegExp(`<th[^>]*>${col}</th>`));
  }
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
  editIntegration(dir, 'R2', (i) => { i.strength_confirmed = false; });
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
  const status = ddd('validate', dir, '--status').stdout;
  assert.deepEqual(['define', 'code', 'contracts'].map((s) => statusOf(status, s)), ['done', 'done', 'done']);
});

test('final fails without balance-final.md', (t) => {
  const dir = workspace(t, 'run1', 'run2');
  fs.rmSync(path.join(dir, '07-balance', 'balance-final.md'));
  const run = ddd('balance', 'final', dir);
  assert.equal(run.status, 1, output(run));
  assert.match(output(run), /balance-final\.md/);
});

test('final fails on an unbalanced Run 2 integration', (t) => {
  const dir = workspace(t, 'run1', 'run2');
  editJson(dir, '07-balance/balance-final.json', (doc) => {
    Object.assign(byId(doc, 'CC1'), { strength: 'model', strength_score: 2, verdict: 'unbalanced', score: 18 });
  });
  const run = ddd('balance', 'final', dir);
  assert.equal(run.status, 1, output(run));
  assert.match(output(run), /CC1.*unbalanced/);
});

function leakRecipeId(dir) {
  editJson(dir, '10-contracts/schemas/week-charged.schema.json', (s) => {
    s.properties.recipe = { $ref: '#/$defs/RecipeId' };
    s.$defs = { RecipeId: { type: 'string' } };
  });
}

test('final fails when a contract payload carries a foreign domain type', (t) => {
  const dir = workspace(t, 'run1', 'run2');
  leakRecipeId(dir);
  const run = ddd('balance', 'final', dir);
  assert.equal(run.status, 1, output(run));
  assert.match(output(run), /week-charged.*recipe.*RecipeId.*subscriptions/);
});

test('final accepts a foreign type that a shared kernel authorizes', (t) => {
  const dir = workspace(t, 'run1', 'run2');
  leakRecipeId(dir);
  editJson(dir, '03-decompose/decompose.json', (dc) => {
    dc.relationships.push({ id: 'R3', upstream: 'subscriptions', downstream: 'billing', pattern: 'shared-kernel', description: 'RecipeId' });
  });
  const plan = '09-code/implementation-plan.md';
  writeText(dir, plan, readText(dir, plan).replace('- R2 fitness test', '- R3 fitness test: billing uses only the shared RecipeId kernel.\n- R2 fitness test'));
  const run = ddd('balance', 'final', dir);
  assert.equal(run.status, 0, output(run));
});

test('final fails when Slice 0 has no fitness test for a boundary', (t) => {
  const dir = workspace(t, 'run1', 'run2');
  const plan = '09-code/implementation-plan.md';
  writeText(dir, plan, readText(dir, plan).replace(/^- R2 fitness test.*\n/m, ''));
  const run = ddd('balance', 'final', dir);
  assert.equal(run.status, 1, output(run));
  assert.match(output(run), /Slice 0.*R2/);
});

test('final fails when Slice 0 has no frozen-baseline rule', (t) => {
  const dir = workspace(t, 'run1', 'run2');
  const plan = '09-code/implementation-plan.md';
  writeText(dir, plan, readText(dir, plan).replace(/^Frozen baseline.*\n/m, ''));
  const run = ddd('balance', 'final', dir);
  assert.equal(run.status, 1, output(run));
  assert.match(output(run), /Slice 0.*frozen baseline/);
});

test('final --draft builds the Run 2 candidate from Run 1 and the tactical steps', (t) => {
  const dir = workspace(t, 'run1');
  const run = ddd('balance', 'final', dir, '--draft');
  assert.equal(run.status, 0, output(run));
  const doc = JSON.parse(run.stdout);
  assert.equal(doc.run, 2);
  assert.equal(doc.run_1_produced_at, '2026-08-29T10:00:00Z');
  assert.deepEqual(doc.integrations.map((i) => i.id), ['R1', 'R2', 'CC1', 'EXT-billing-stripe']);
  assert.ok(doc.integrations.every((i) => i.strength_confirmed === false));
  const refs = doc.sources.map((s) => `${s.kind} ${s.ref}`);
  assert.ok(refs.includes('gateway code:billing:PaymentGateway'), refs.join('\n'));
  assert.ok(refs.includes('gateway code:fulfilment:CourierGateway'), refs.join('\n'));
  assert.ok(refs.includes('response-shape contracts:choose-meals'), refs.join('\n'));
  assert.equal(fs.existsSync(path.join(dir, '07-balance', 'balance-final.json')), false);
});
