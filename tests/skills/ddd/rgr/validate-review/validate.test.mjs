import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { test } from 'node:test';
import { validate } from '../../../../../skills/ddd-orchestrate/scripts/lib/validate.mjs';
import { editFile, manifestFile, messagesOf, readJson, stepFile, stepFindings, workspaceCopy, workspaceWith } from './workspace.mjs';

const CLEAN = { errors: [], warnings: [], info: [] };
const PREDECESSOR = "predecessor 'balance' artifact missing — step was bootstrapped without it?";
const EARLY = '2026-08-01T00:00:00Z';
const NOTE = { id: 'N1', for: ['balance'], kind: 'risk', text: 'watch the weekly charge' };

const setKey = (key, value) => (doc) => { doc[key] = value; };
const removeKey = (key) => (doc) => { delete doc[key]; };
const setStatus = (step, status) => (doc) => { doc.steps[step].status = status; };
const blockFirstQuestion = (doc) => { doc.open_questions[0].blocking = true; };
const setPlainWord = (key, value) => (doc) => { doc.plain_words[key] = value; };
const supersede = (value) => (doc) => { doc.decisions[0].supersedes = value; };
const breakSchemaAndRefs = (doc) => { delete doc.events; doc.pivotal_events = ['ghost-event']; };
const addNote = (doc) => { doc.notes_for_downstream = [NOTE]; };
const removeScaleTarget = (doc) => { delete doc.scale_target; };

const rowOf = (report, step) => report.steps.find((r) => r.step === step);
const quiet = (dir, opts = {}) => validate(dir, { persist: false, ...opts });

function withManifest(t, edit) {
  const dir = workspaceCopy(t);
  editFile(manifestFile(dir), edit);
  return dir;
}

function staleDecompose(t) {
  return workspaceWith(t, [['decompose', setKey('produced_at', EARLY)]]);
}

test('validate: the fixture passes with 1 warning', (t) => {
  const r = quiet(workspaceCopy(t));
  assert.deepEqual([r.ok, r.exitCode, r.errors, r.warnings, r.info], [true, 0, [], [['define', PREDECESSOR]], []]);
});

test('validate: the fixture report names balance as next and has no stale step', (t) => {
  const r = quiet(workspaceCopy(t));
  assert.deepEqual([r.next, r.notes, r.stale, r.staleWritten, r.step, r.strict], ['balance', [], [], false, null, false]);
});

test('validate: the report rows give status, artifact, updated, questions and counts', (t) => {
  const r = quiet(workspaceCopy(t));
  assert.deepEqual(rowOf(r, 'define'), { step: 'define', status: 'done', artifact: true, updated: '2026-08-29T10:00:00Z', open_questions: 1, errors: 0, warnings: 1 });
  assert.deepEqual(rowOf(r, 'balance'), { step: 'balance', status: 'pending', artifact: false, updated: '', open_questions: 0, errors: 0, warnings: 0 });
  assert.deepEqual(rowOf(r, 'contracts').open_questions, 3);
});

test('validate: the report returns the folder, manifest and artifacts', (t) => {
  const dir = workspaceCopy(t);
  const r = quiet(dir);
  assert.equal(r.ddd_dir, path.resolve(dir));
  assert.deepEqual(r.manifest, readJson(manifestFile(dir)));
  assert.deepEqual(r.artifacts.code, readJson(stepFile(dir, 'code')));
  assert.equal(r.artifacts.__manifest__, r.manifest);
});

test('validate: strict turns a warning into a failure', (t) => {
  const r = quiet(workspaceCopy(t), { strict: true });
  assert.deepEqual([r.ok, r.exitCode, r.strict], [false, 1, true]);
});

test('validate: an error fails the report', (t) => {
  const r = quiet(workspaceWith(t, [['code', setKey('step', 'coding')]]));
  assert.deepEqual([r.ok, r.exitCode], [false, 1]);
});

test('validate: a missing folder is an exit error with code 2', (t) => {
  const dir = path.join(workspaceCopy(t), 'nowhere');
  assert.throws(quiet.bind(undefined, dir, {}), { exitCode: 2, message: `error: ${dir} does not exist (run ddd init or ddd-understand first)` });
});

test('validate: a file in place of the folder is an exit error with code 2', (t) => {
  const file = manifestFile(workspaceCopy(t));
  assert.throws(quiet.bind(undefined, file, {}), { exitCode: 2 });
});

test('validate: a missing manifest is a warning and leaves no next step', (t) => {
  const dir = workspaceCopy(t);
  fs.rmSync(manifestFile(dir));
  const r = quiet(dir);
  assert.deepEqual(messagesOf(r.warnings, 'manifest'), ['manifest.json missing — run ddd init']);
  assert.deepEqual([r.manifest, r.next, r.notes, rowOf(r, 'code').status, rowOf(r, 'code').updated], [null, null, [], 'pending', '']);
});

test('validate: an unparseable manifest is an error', (t) => {
  const dir = workspaceCopy(t);
  fs.writeFileSync(manifestFile(dir), '{ nope');
  const r = quiet(dir);
  assert.equal(r.errors.length, 1);
  assert.equal(r.errors[0][0], 'manifest');
  assert.match(r.errors[0][1], /^invalid JSON: /);
  assert.equal(r.manifest, null);
});

test('validate: a manifest that breaks its schema is an error per problem', (t) => {
  const r = quiet(withManifest(t, setKey('mode', 'turbo')));
  assert.deepEqual(messagesOf(r.errors, 'manifest'), ["manifest.mode: 'turbo' not in ['interactive', 'auto']"]);
});

test('validate: an unparseable step artifact is an error and is not validated', (t) => {
  const dir = workspaceCopy(t);
  const file = stepFile(dir, 'code');
  fs.writeFileSync(file, '[1,');
  const r = quiet(dir);
  assert.equal(messagesOf(r.errors, 'code').length, 2);
  assert.match(messagesOf(r.errors, 'code')[0], new RegExp(`^invalid JSON in ${file}: `));
  assert.equal(messagesOf(r.errors, 'code')[1], "manifest says 'done' but 09-code/code.json is missing — re-run ddd-code or mark it pending");
});

test('validate: a done step without its artifact is an error', (t) => {
  const dir = workspaceCopy(t);
  fs.rmSync(stepFile(dir, 'code'));
  assert.deepEqual(stepFindings(dir, 'code').errors, ["manifest says 'done' but 09-code/code.json is missing — re-run ddd-code or mark it pending"]);
});

test('validate: a stale step without its artifact is an error', (t) => {
  const dir = withManifest(t, setStatus('code', 'stale'));
  fs.rmSync(stepFile(dir, 'code'));
  assert.deepEqual(stepFindings(dir, 'code').errors, ["manifest says 'stale' but 09-code/code.json is missing — re-run ddd-code or mark it pending"]);
});

test('validate: a pending step without its artifact is fine', (t) => {
  const dir = withManifest(t, setStatus('code', 'pending'));
  fs.rmSync(stepFile(dir, 'code'));
  assert.deepEqual(stepFindings(dir, 'code'), CLEAN);
});

test('validate: a named step without its artifact is an error', (t) => {
  const r = quiet(workspaceCopy(t), { step: 'balance' });
  assert.deepEqual([r.errors, r.warnings, r.step], [[['balance', 'artifact 07-balance/balance.json not found']], [], 'balance']);
});

test('validate: a named step checks only that step', (t) => {
  const dir = workspaceWith(t, [['code', setKey('step', 'coding')]]);
  assert.deepEqual(quiet(dir, { step: 'define' }).errors, []);
});

test('validate: a wrong envelope step is an error', (t) => {
  const found = stepFindings(workspaceWith(t, [['code', setKey('step', 'coding')]]), 'code');
  assert.deepEqual(found.errors, ["code.step: 'coding' not in ['understand', 'discover', 'decompose', 'strategize', 'connect', 'organise', 'define', 'code']", "envelope.step is 'coding', expected 'code'"]);
});

test('validate: a schema problem skips the cross-step checks', (t) => {
  const found = stepFindings(workspaceWith(t, [['discover', breakSchemaAndRefs]]), 'discover');
  assert.deepEqual(found, { ...CLEAN, errors: ["discover: missing required key 'events'"] });
});

test('validate: a missing Markdown artifact is a warning', (t) => {
  const dir = workspaceCopy(t);
  fs.rmSync(path.join(dir, '09-code', 'implementation-plan.md'));
  assert.deepEqual(stepFindings(dir, 'code').warnings, [
    'human artifact 09-code/implementation-plan.md is missing (the JSON is the chain, but people review the Markdown)',
    "handoff.plan_path 'ddd/09-code/implementation-plan.md' not found on disk",
  ]);
});

test('validate: an artifact without plain words is a warning', (t) => {
  const found = stepFindings(workspaceWith(t, [['code', removeKey('plain_words')]]), 'code');
  assert.deepEqual(found.warnings, ["no plain_words — the artifact has no 'In plain words' section, so the only reviewers who can catch its mistakes are the ones who can read it (modes.md §4)"]);
});

test('validate: empty or TODO plain words are a warning', (t) => {
  const dir = workspaceWith(t, [['code', setPlainWord('what', '  ')], ['code', setPlainWord('riskiest', 'TODO later')]]);
  assert.deepEqual(stepFindings(dir, 'code').warnings, ['plain_words is unfinished: what, riskiest']);
});

test('validate: a blocking question on a done step is an error', (t) => {
  const found = stepFindings(workspaceWith(t, [['code', blockFirstQuestion]]), 'code');
  assert.deepEqual(found.errors, ["marked 'done' while blocking open question Q1 is unanswered (Illustrative open question) — set the step to 'draft' (ddd mark) or clear the blocking flag"]);
});

test('validate: a blocking question on a draft step is a warning', (t) => {
  const dir = workspaceWith(t, [['code', blockFirstQuestion]]);
  editFile(manifestFile(dir), setStatus('code', 'draft'));
  assert.deepEqual(stepFindings(dir, 'code'), { ...CLEAN, warnings: ['blocking open question Q1: Illustrative open question'] });
});

test('validate: a supersedes reference to a known decision is fine', (t) => {
  assert.deepEqual(stepFindings(workspaceWith(t, [['decompose', supersede('organise:D1')]]), 'decompose'), CLEAN);
});

test('validate: a supersedes reference to an unknown decision is an error', (t) => {
  const found = stepFindings(workspaceWith(t, [['decompose', supersede('organise:D9')]]), 'decompose');
  assert.deepEqual(found.errors, ["decisions[D1].supersedes: unknown reference 'organise:D9'"]);
});

test('validate: a supersedes reference without a step is an error', (t) => {
  const found = stepFindings(workspaceWith(t, [['decompose', supersede('D1')]]), 'decompose');
  assert.deepEqual(found.errors, ["decisions[D1].supersedes: unknown reference 'D1'"]);
});

test('validate: a supersedes reference to an unknown step is an error', (t) => {
  const found = stepFindings(workspaceWith(t, [['decompose', supersede('shipping:D1')]]), 'decompose');
  assert.deepEqual(found.errors, ["decisions[D1].supersedes: unknown reference 'shipping:D1'"]);
});

test('validate: a supersedes reference to a step without an artifact is an error', (t) => {
  const found = stepFindings(workspaceWith(t, [['decompose', supersede('balance:D1')]]), 'decompose');
  assert.deepEqual(found.errors, ["decisions[D1].supersedes: unknown reference 'balance:D1'"]);
});

test('validate: an older step after a newer one is stale', (t) => {
  const r = quiet(staleDecompose(t));
  assert.deepEqual(messagesOf(r.warnings, 'decompose'), ["stale: produced 2026-08-01T00:00:00+00:00 but 'understand' was re-produced 2026-08-29T10:00:00+00:00 — re-run ddd-decompose (hand edits: bump produced_at with ddd stamp)"]);
  assert.deepEqual(r.stale, ['decompose']);
});

test('validate: a timestamp offset counts toward staleness', (t) => {
  const dir = workspaceWith(t, [['decompose', setKey('produced_at', '2026-08-29T12:00:00+05:00')]]);
  assert.deepEqual(quiet(dir).stale, ['decompose']);
});

test('validate: a later timestamp with an offset is not stale', (t) => {
  const dir = workspaceWith(t, [['decompose', setKey('produced_at', '2026-08-29T12:00:00+01:30')]]);
  const r = quiet(dir);
  assert.deepEqual(r.stale, ['strategize', 'connect', 'organise', 'define', 'code', 'contracts']);
});

test('validate: an unreadable timestamp never makes a step stale', (t) => {
  const dir = workspaceWith(t, [['decompose', setKey('produced_at', 'last week')]]);
  assert.deepEqual(quiet(dir).stale, []);
});

test('validate: a stale step is written to the manifest when persist is on', (t) => {
  const dir = staleDecompose(t);
  const r = validate(dir, {});
  const written = readJson(manifestFile(dir));
  assert.deepEqual([r.staleWritten, written.steps.decompose.status, r.manifest.steps.decompose.status], [true, 'stale', 'stale']);
  assert.notEqual(written.updated, '2026-08-29T10:00:00Z');
});

test('validate: a stale step is not written when persist is off', (t) => {
  const dir = staleDecompose(t);
  const before = fs.readFileSync(manifestFile(dir), 'utf8');
  const r = quiet(dir);
  assert.deepEqual([r.staleWritten, r.manifest.steps.decompose.status], [false, 'stale']);
  assert.equal(fs.readFileSync(manifestFile(dir), 'utf8'), before);
});

test('validate: a stale step marked pending keeps its status', (t) => {
  const dir = staleDecompose(t);
  editFile(manifestFile(dir), setStatus('decompose', 'pending'));
  const r = validate(dir, {});
  assert.deepEqual([r.stale, r.staleWritten, readJson(manifestFile(dir)).steps.decompose.status], [['decompose'], false, 'pending']);
});

test('validate: a stale draft step becomes stale', (t) => {
  const dir = staleDecompose(t);
  editFile(manifestFile(dir), setStatus('decompose', 'draft'));
  validate(dir, {});
  assert.equal(readJson(manifestFile(dir)).steps.decompose.status, 'stale');
});

test('validate: a glossary section coined by a step without coined terms is a warning', (t) => {
  const dir = workspaceCopy(t);
  fs.appendFileSync(path.join(dir, 'glossary.md'), '\n## Coined by ddd-discover\n\n- Term\n## Coined by ddd-balance\n');
  assert.deepEqual(stepFindings(dir, 'discover').warnings, ["glossary.md has a 'Coined by ddd-discover' section but discover.json has no coined_terms[] — define cannot fold them in on re-run"]);
});

test('validate: a glossary section coined by a step with coined terms is fine', (t) => {
  const dir = workspaceWith(t, [['discover', setKey('coined_terms', [{ term: 'Week', meaning: 'a delivery week' }])]]);
  fs.appendFileSync(path.join(dir, 'glossary.md'), '\n## Coined by ddd-discover\n');
  assert.deepEqual(stepFindings(dir, 'discover').warnings, []);
});

test('validate: notes for the next steps are collected', (t) => {
  const r = quiet(workspaceWith(t, [['code', addNote]]));
  assert.deepEqual(r.notes, [{ step: 'balance', notes: [['code', NOTE]] }]);
});

test('validate: notes are not collected when notes are off', (t) => {
  const r = quiet(workspaceWith(t, [['code', addNote]]), { notes: false });
  assert.deepEqual([r.next, r.notes], ['balance', []]);
});

test('validate: a done step without an artifact is the next step', (t) => {
  const dir = withManifest(t, setStatus('balance', 'done'));
  fs.rmSync(stepFile(dir, 'understand'));
  assert.equal(quiet(dir).next, 'understand');
});

test('validate: no step to run gives no next step', (t) => {
  const r = quiet(withManifest(t, setStatus('balance', 'skipped')));
  assert.deepEqual([r.next, r.notes], [null, []]);
});

test('validate: a manifest without a scale target skips the scale check', (t) => {
  assert.deepEqual(stepFindings(withManifest(t, removeScaleTarget), 'organise'), CLEAN);
});
