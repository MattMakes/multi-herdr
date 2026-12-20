import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { test } from 'node:test';
import { editJson, lines, readText, runMain, workspace, writeText } from './fixtures.mjs';
import { render } from './scenarios.mjs';

const DEFINE_JSON = '08-define/define.json';
const BILLING_CANVAS = '08-define/billing/bounded-context-canvas.md';
const PREFILL_SYSTEM = '08-define/.prefill/system.md';
const GLOSSARY = 'glossary.md';
const TRAITS = '## Model traits and design notes';
const USAGE = 'usage: ddd define render [ddd_dir] [--context [ID ...]] [--check-only] [--force] [--no-glossary]';
const SPLIT = '_(meaning differs by context - see below)_';
const SHARED_BOX = "**Box** — one week's physical delivery for one subscription. _Avoid_: order, shipment";
const CANVAS_HEAD = /^# Bounded Context Canvas — Billing\n/;

function renderedAfter(t, change) {
  const dir = workspace(t);
  editJson(dir, DEFINE_JSON, change);
  assert.equal(runMain(t, render.main, [dir]).code, 0);
  return dir;
}

const isBilling = (canvas) => canvas.context === 'billing';
const billing = (define) => define.canvases.find(isBilling);
const isQualityRow = (line) => /^\| (cost|uptime|speed) /.test(line);
const lineAfter = (out, heading, offset = 1) => out[out.indexOf(heading) + offset];
const qa = (attribute, priority) => ({ context: 'billing', attribute, requirement: 'r', priority, scenario: 's' });

function changeBilling(change, define) {
  change(billing(define));
}

const billingLines = (t, change) => lines(readText(renderedAfter(t, changeBilling.bind(undefined, change)), BILLING_CANVAS));
const canvasLines = (t, change) => lines(readText(renderedAfter(t, change), BILLING_CANVAS));
const glossaryLines = (t, change) => lines(readText(renderedAfter(t, change), GLOSSARY));

function setBoxTerms(definitions, define) {
  define.canvases.forEach(setBoxTerm.bind(undefined, definitions));
}

function setBoxTerm(definitions, canvas, index) {
  canvas.ubiquitous_language = [{ term: 'Box', definition: definitions[index] }];
}

const splitTerms = setBoxTerms.bind(undefined, ['A kit.', 'A crate.', 'A crate.']);
const sameTerms = setBoxTerms.bind(undefined, ['A kit.', 'A kit.', 'A kit.']);
const sharedTerms = setBoxTerms.bind(undefined, ["One week's physical delivery for one subscription", 'A crate.', 'A crate.']);

const traitText = (c) => { c.model_traits = 'Append-only ledger'; };
const traitList = (c) => { c.model_traits = ['a', 'b']; };
const noInbound = (c) => { c.inbound = []; };
const noTerms = (c) => { c.ubiquitous_language = []; };
const noAssumptions = (c) => { c.assumptions = []; };
const fullMessage = (c) => { Object.assign(c.inbound[0].messages[0], { via: 'bus', sync: false, delivery: 'at-least-once', payload: ['week'], response: { id: 'ok', payload: ['a', 'b'] } }); };
const textResponse = (c) => { Object.assign(c.inbound[0].messages[0], { sync: true, response: 'a receipt' }); };
const pipeTerm = (c) => { c.ubiquitous_language = [{ term: 'A|B', definition: 'one\ntwo', avoid: ['x', 'y'] }]; };
const readModels = (c) => { c.read_models = [{ name: 'Ledger', id: 'ledger', informs: 'charge-week', used_by: 'billing', note: 'daily' }, { name: 'Plain' }]; };
const chargeTerm = (c) => { c.ubiquitous_language = [{ term: 'Charge', definition: 'A card payment.', avoid: ['fee'] }]; };
const subscriptionTerm = (c) => { c.ubiquitous_language = [{ term: 'Subscription', definition: "a customer's standing weekly order" }]; };
const threeQualities = (d) => { d.quality_attributes.push(qa('cost', 'low'), qa('uptime', 'high'), qa('speed', 'medium')); };

test('renderCanvas lists model traits given as 1 string', (t) => {
  assert.equal(lineAfter(billingLines(t, traitText), TRAITS), '- Append-only ledger');
});

test('renderCanvas lists model traits given as a list', (t) => {
  const out = billingLines(t, traitList);
  assert.deepEqual([lineAfter(out, TRAITS), lineAfter(out, TRAITS, 2)], ['- a', '- b']);
});

test('renderCanvas writes a placeholder row when nothing comes in', (t) => {
  assert.ok(billingLines(t, noInbound).includes('| — | | | _nothing comes in (internally triggered?)_ | | | |'));
});

test('renderCanvas writes a placeholder row when there is no term', (t) => {
  assert.ok(billingLines(t, noTerms).includes('| — | _no context-specific terms recorded_ | |'));
});

test('renderCanvas writes a placeholder when there is no assumption', (t) => {
  assert.equal(lineAfter(billingLines(t, noAssumptions), '## Assumptions'), '- _None recorded._');
});

test('renderCanvas shows via, sync, delivery and a response object of a message', (t) => {
  assert.ok(billingLines(t, fullMessage).includes('| Subscriptions (`subscriptions`) | bounded context | customer-supplier | `meals-chosen` Meals Chosen | event | bus, async, at-least-once | week; response: `ok` (a, b) |'));
});

test('renderCanvas shows a response given as text', (t) => {
  assert.ok(billingLines(t, textResponse).includes('| Subscriptions (`subscriptions`) | bounded context | customer-supplier | `meals-chosen` Meals Chosen | event | sync | —; response: a receipt |'));
});

test('renderCanvas escapes a pipe and a line break in a cell', (t) => {
  assert.ok(billingLines(t, pipeTerm).includes('| **A\\|B** | one two | x, y |'));
});

test('renderCanvas names the read models of the canvas', (t) => {
  assert.ok(billingLines(t, readModels).includes('_Read models that inform its commands_: **Ledger** (`ledger`, informs `charge-week`, used by billing, daily); **Plain**'));
});

test('renderCanvas sorts the quality attributes by priority', (t) => {
  assert.deepEqual(canvasLines(t, threeQualities).filter(isQualityRow), ['| uptime | high | r | s |', '| speed | medium | r | s |', '| cost | low | r | s |']);
});

test('renderGlossary marks a shared term whose meaning differs between contexts', (t) => {
  assert.ok(glossaryLines(t, splitTerms).includes(`${SHARED_BOX} ${SPLIT}`));
});

test('renderGlossary does not mark a shared term again', (t) => {
  const dir = renderedAfter(t, splitTerms);
  runMain(t, render.main, [dir]);
  assert.equal(readText(dir, GLOSSARY).split(SPLIT).length, 2);
});

test('renderGlossary does not mark a shared term that all contexts use alike', (t) => {
  assert.ok(glossaryLines(t, sameTerms).includes(SHARED_BOX));
});

test('renderGlossary lists a term with the shared meaning by name', (t) => {
  assert.equal(lineAfter(glossaryLines(t, sharedTerms), '## Subscriptions context'), '_Uses the shared meaning of_: **Box**');
});

test('renderGlossary writes a context-only term with its avoid list', (t) => {
  assert.equal(lineAfter(glossaryLines(t, changeBilling.bind(undefined, chargeTerm)), '## Billing context'), '**Charge** — A card payment. _Avoid_: fee');
});

test('renderGlossary writes a placeholder for a context without terms', (t) => {
  assert.equal(lineAfter(glossaryLines(t, changeBilling.bind(undefined, noTerms)), '## Billing context'), '_No context-specific terms recorded yet._');
});

test('renderGlossary keeps a hand-written section and drops a deprecated context section', (t) => {
  const dir = workspace(t);
  fs.appendFileSync(path.join(dir, GLOSSARY), '\n## Notes\nKeep me.\n\n## Legacy context (deprecated)\n**Old** — gone.\n');
  runMain(t, render.main, [dir]);
  const out = lines(readText(dir, GLOSSARY));
  assert.deepEqual([out.includes('Keep me.'), out.includes('## Legacy context (deprecated)')], [true, false]);
});

test('renderGlossary starts a new glossary from the system title', (t) => {
  const dir = workspace(t);
  fs.rmSync(path.join(dir, GLOSSARY));
  runMain(t, render.main, [dir]);
  assert.deepEqual(lines(readText(dir, GLOSSARY)).slice(0, 3), ['# Ubiquitous language: Meal-kit subscription', '## Shared', '<!-- per-context sections below are generated by ddd define render from ddd/08-define/define.json; edit define.json (canvases[].ubiquitous_language) and re-render -->']);
});

test('renderGlossary reads a shared term written with a hyphen', (t) => {
  const dir = workspace(t);
  writeText(dir, GLOSSARY, readText(dir, GLOSSARY).replace('**Subscription** — ', '**Subscription** - '));
  editJson(dir, DEFINE_JSON, changeBilling.bind(undefined, subscriptionTerm));
  runMain(t, render.main, [dir]);
  assert.equal(lineAfter(lines(readText(dir, GLOSSARY)), '## Billing context'), '_Uses the shared meaning of_: **Subscription**');
});

test('render skips a hand-edited canvas without a marker', (t) => {
  const dir = workspace(t);
  writeText(dir, BILLING_CANVAS, '# mine\n');
  const run = runMain(t, render.main, [dir]);
  assert.deepEqual([readText(dir, BILLING_CANVAS), lines(run.stdout).at(-1)], ['# mine\n', `skipped (hand-edited, no marker; use --force to overwrite): ${path.dirname(dir)}/ddd/${BILLING_CANVAS}`]);
});

test('render --force overwrites a hand-edited canvas', (t) => {
  const dir = workspace(t);
  writeText(dir, BILLING_CANVAS, '# mine\n');
  runMain(t, render.main, [dir, '--force']);
  assert.match(readText(dir, BILLING_CANVAS), CANVAS_HEAD);
});

test('render overwrites an empty canvas file', (t) => {
  const dir = workspace(t);
  writeText(dir, BILLING_CANVAS, '  \n');
  runMain(t, render.main, [dir]);
  assert.match(readText(dir, BILLING_CANVAS), CANVAS_HEAD);
});

test('render removes the pre-fill briefs after a full render', (t) => {
  const dir = workspace(t);
  writeText(dir, PREFILL_SYSTEM, 'x');
  const run = runMain(t, render.main, [dir]);
  assert.deepEqual([fs.existsSync(path.join(dir, '08-define/.prefill')), lines(run.stdout).at(-1)], [false, `removed ${dir}/08-define/.prefill (pre-fill briefs are scaffolding; re-run ddd define prefill to regenerate them)`]);
});

test('render --context keeps the pre-fill briefs', (t) => {
  const dir = workspace(t);
  writeText(dir, PREFILL_SYSTEM, 'x');
  runMain(t, render.main, [dir, '--context', 'billing']);
  assert.equal(readText(dir, PREFILL_SYSTEM), 'x');
});

test('render exits 1 without define.json', (t) => {
  const dir = workspace(t);
  fs.rmSync(path.join(dir, DEFINE_JSON));
  const run = runMain(t, render.main, [dir]);
  assert.deepEqual([run.code, run.stderr], [1, `error: ${dir}/08-define/define.json not found — run ddd define prefill --write first\n`]);
});

test('render exits 2 on an unknown option', (t) => {
  const run = runMain(t, render.main, ['--nope']);
  assert.deepEqual([run.code, run.stderr], [2, `${USAGE}\nddd define render: error: unrecognized arguments: --nope\n`]);
});

test('render --help prints the usage', (t) => {
  assert.deepEqual(runMain(t, render.main, ['--help']), { code: 0, stdout: `${USAGE}\n`, stderr: '' });
});
