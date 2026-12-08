import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { test } from 'node:test';
import { pathToFileURL } from 'node:url';
import { BIN, MEALKIT_DDD } from './paths.mjs';

const CONTEXTS = ['billing', 'fulfilment', 'subscriptions'];
const FOLDERS = { define: '08-define', code: '09-code', contracts: '10-contracts' };
const LEAD = 'subscriptions';

const readJson = (file) => JSON.parse(fs.readFileSync(file, 'utf8'));
const writeJson = (file, value) => fs.writeFileSync(file, JSON.stringify(value, null, 2) + '\n');
const byId = (a, b) => (a.id < b.id ? -1 : a.id > b.id ? 1 : 0);
const byContext = (a, b) => (a.context < b.context ? -1 : a.context > b.context ? 1 : 0);
const sortedById = (items) => [...(items ?? [])].sort(byId);

function workspaceCopy(t) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'ddd-fanout-'));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  const dir = path.join(root, 'ddd');
  fs.cpSync(MEALKIT_DDD, dir, { recursive: true });
  return dir;
}

function ddd(...args) {
  const run = spawnSync(process.execPath, [BIN, ...args], { encoding: 'utf8', env: { ...process.env, DDD_NO_RENDER: '1' } });
  return { status: run.status, output: run.stdout + run.stderr };
}

const envelopeFor = (canonical, ctx) => ({
  schema_version: 1,
  context: ctx,
  produced_at: canonical.produced_at,
  assumptions: ctx === LEAD ? canonical.assumptions : [],
  open_questions: ctx === LEAD ? canonical.open_questions : [],
  decisions: ctx === LEAD ? canonical.decisions ?? [] : [],
  notes_for_downstream: ctx === LEAD ? canonical.notes_for_downstream ?? [] : [],
});

const SLICES = {
  define: (canonical, ctx) => ({
    ...envelopeFor(canonical, ctx),
    canvas: canonical.canvases.find((c) => c.context === ctx),
    quality_attributes: canonical.quality_attributes.filter((q) => q.context === ctx),
  }),
  code: (canonical, ctx) => ({
    ...envelopeFor(canonical, ctx),
    context_spec: canonical.contexts.find((c) => c.context === ctx),
    language: canonical.language,
    framework: canonical.framework,
    architecture_style: canonical.architecture_style,
  }),
  contracts: (canonical, ctx) => ({
    ...envelopeFor(canonical, ctx),
    entries: canonical.entries.filter((e) => e.domain === ctx),
    deprecated: ctx === LEAD ? canonical.deprecated : [],
  }),
};

const canonicalPath = (dir, step) => path.join(dir, FOLDERS[step], `${step}.json`);
const contextsDir = (dir, step) => path.join(dir, FOLDERS[step], 'contexts');
const partialPath = (dir, step, ctx) => path.join(contextsDir(dir, step), `${ctx}.json`);

function splitStep(dir, step) {
  const canonical = readJson(canonicalPath(dir, step));
  fs.mkdirSync(contextsDir(dir, step), { recursive: true });
  for (const ctx of CONTEXTS) writeJson(partialPath(dir, step, ctx), SLICES[step](canonical, ctx));
  fs.rmSync(canonicalPath(dir, step));
  return canonical;
}

function editPartial(dir, step, ctx, change) {
  const file = partialPath(dir, step, ctx);
  const partial = readJson(file);
  change(partial);
  writeJson(file, partial);
}

const CONTEXT_ARRAYS = {
  define: (doc) => [...doc.canvases].sort(byContext),
  code: (doc) => [...doc.contexts].sort(byContext),
  contracts: (doc) => sortedById(doc.entries),
};

const failedChecks = (dir, step) => CONTEXTS.map((ctx) => ddd(step, 'check-context', dir, '--context', ctx)).filter((run) => run.status !== 0);

const assertEveryContextChecks = (dir, step) => assert.deepEqual(failedChecks(dir, step), []);

function assertMergedMatches(merged, original, step) {
  assert.deepEqual(CONTEXT_ARRAYS[step](merged), CONTEXT_ARRAYS[step](original));
  assert.deepEqual(sortedById(merged.assumptions), sortedById(original.assumptions));
  assert.deepEqual(sortedById(merged.open_questions), sortedById(original.open_questions));
  assert.deepEqual([merged.step, merged.mode, merged.depth], [step, original.mode, original.depth]);
}

function assertExitsZero(...args) {
  const run = ddd(...args);
  assert.equal(run.status, 0, run.output);
}

function roundTrip(t, step) {
  const dir = workspaceCopy(t);
  const original = splitStep(dir, step);
  assertEveryContextChecks(dir, step);
  assertExitsZero(step, 'merge', dir);
  assertMergedMatches(readJson(canonicalPath(dir, step)), original, step);
  assertExitsZero('validate', dir, '--step', step);
}

test('define: 3 partials pass check-context, merge, and the merged step passes validate', (t) => roundTrip(t, 'define'));

test('code: 3 partials pass check-context, merge, and the merged step passes validate', (t) => roundTrip(t, 'code'));

test('contracts: 3 partials pass check-context, merge, and the merged step passes validate', (t) => roundTrip(t, 'contracts'));

test('code merge keeps the language, framework and architecture style that every partial states', (t) => {
  const dir = workspaceCopy(t);
  const original = splitStep(dir, 'code');
  assert.equal(ddd('code', 'merge', dir).status, 0);
  const merged = readJson(canonicalPath(dir, 'code'));
  assert.deepEqual([merged.language, merged.framework, merged.architecture_style], [original.language, original.framework, original.architecture_style]);
});

test('merge preserves the top-level metadata of an existing canonical step file', (t) => {
  const dir = workspaceCopy(t);
  const original = readJson(canonicalPath(dir, 'define'));
  splitStep(dir, 'define');
  writeJson(canonicalPath(dir, 'define'), { ...original, canvases: [] });
  assert.equal(ddd('define', 'merge', dir).status, 0);
  const merged = readJson(canonicalPath(dir, 'define'));
  assert.deepEqual(merged.plain_words, original.plain_words);
  assert.equal(merged.system_context_c4_mermaid, original.system_context_c4_mermaid);
  assert.deepEqual(merged.inputs, original.inputs);
});

test('merge collapses an identical envelope entry that 2 contexts both carry', (t) => {
  const dir = workspaceCopy(t);
  const original = splitStep(dir, 'define');
  editPartial(dir, 'define', 'billing', (p) => { p.assumptions = original.assumptions; });
  assert.equal(ddd('define', 'merge', dir).status, 0);
  assert.deepEqual(readJson(canonicalPath(dir, 'define')).assumptions, sortedById(original.assumptions));
});

test('merge refuses 2 contexts that give the same envelope id different content', (t) => {
  const dir = workspaceCopy(t);
  splitStep(dir, 'define');
  editPartial(dir, 'define', 'billing', (p) => { p.assumptions = [{ id: 'A1', text: 'a different claim', confidence: 'low' }]; });
  const merge = ddd('define', 'merge', dir);
  assert.equal(merge.status, 1);
  assert.match(merge.output, /assumptions.*A1/);
  assert.equal(fs.existsSync(canonicalPath(dir, 'define')), false);
});

test('check-context refuses a context that decompose does not list', (t) => {
  const dir = workspaceCopy(t);
  splitStep(dir, 'define');
  const run = ddd('define', 'check-context', dir, '--context', 'marketing');
  assert.equal(run.status, 1);
  assert.match(run.output, /marketing/);
  assert.match(run.output, /03-decompose\/decompose\.json/);
});

test('check-context refuses a partial whose context field names another context', (t) => {
  const dir = workspaceCopy(t);
  splitStep(dir, 'define');
  editPartial(dir, 'define', 'billing', (p) => { p.context = 'fulfilment'; });
  const run = ddd('define', 'check-context', dir, '--context', 'billing');
  assert.equal(run.status, 1);
  assert.match(run.output, /contexts\/billing\.json/);
  assert.match(run.output, /context/);
});

test('check-context refuses a partial file that is missing', (t) => {
  const dir = workspaceCopy(t);
  splitStep(dir, 'define');
  fs.rmSync(partialPath(dir, 'define', 'billing'));
  const run = ddd('define', 'check-context', dir, '--context', 'billing');
  assert.equal(run.status, 1);
  assert.match(run.output, /contexts\/billing\.json/);
});

test('check-context refuses a partial that breaks the context-slice schema', (t) => {
  const dir = workspaceCopy(t);
  splitStep(dir, 'define');
  editPartial(dir, 'define', 'billing', (p) => { delete p.canvas.purpose; });
  const run = ddd('define', 'check-context', dir, '--context', 'billing');
  assert.equal(run.status, 1);
  assert.match(run.output, /canvas.*purpose/);
});

test('define check-context refuses a message that connect and discover do not know', (t) => {
  const dir = workspaceCopy(t);
  splitStep(dir, 'define');
  editPartial(dir, 'define', 'billing', (p) => { p.canvas.outbound[0].messages[0].id = 'no-such-message'; });
  const run = ddd('define', 'check-context', dir, '--context', 'billing');
  assert.equal(run.status, 1);
  assert.match(run.output, /no-such-message/);
});

test('define check-context refuses a collaborator that no upstream step declares', (t) => {
  const dir = workspaceCopy(t);
  splitStep(dir, 'define');
  editPartial(dir, 'define', 'billing', (p) => { p.canvas.outbound[0].collaborator = 'nobody'; });
  const run = ddd('define', 'check-context', dir, '--context', 'billing');
  assert.equal(run.status, 1);
  assert.match(run.output, /collaborator.*nobody/);
});

test('code check-context refuses a deployable that organise does not list', (t) => {
  const dir = workspaceCopy(t);
  splitStep(dir, 'code');
  editPartial(dir, 'code', 'billing', (p) => { p.context_spec.deployable = 'mainframe'; });
  const run = ddd('code', 'check-context', dir, '--context', 'billing');
  assert.equal(run.status, 1);
  assert.match(run.output, /deployable.*mainframe/);
});

test('code check-context refuses an aggregate command that discover does not list', (t) => {
  const dir = workspaceCopy(t);
  splitStep(dir, 'code');
  editPartial(dir, 'code', 'subscriptions', (p) => { p.context_spec.aggregates[0].commands.push('teleport-box'); });
  const run = ddd('code', 'check-context', dir, '--context', 'subscriptions');
  assert.equal(run.status, 1);
  assert.match(run.output, /teleport-box/);
});

test('merge lists the context whose partial is missing', (t) => {
  const dir = workspaceCopy(t);
  splitStep(dir, 'define');
  fs.rmSync(partialPath(dir, 'define', 'fulfilment'));
  const merge = ddd('define', 'merge', dir);
  assert.equal(merge.status, 1);
  assert.match(merge.output, /fulfilment/);
  assert.doesNotMatch(merge.output, /billing/);
  assert.equal(fs.existsSync(canonicalPath(dir, 'define')), false);
});

test('code merge refuses 2 contexts that claim the same module_path', (t) => {
  const dir = workspaceCopy(t);
  splitStep(dir, 'code');
  editPartial(dir, 'code', 'billing', (p) => { p.context_spec.module_path = 'src/subscriptions'; });
  const merge = ddd('code', 'merge', dir);
  assert.equal(merge.status, 1);
  assert.match(merge.output, /module_path.*src\/subscriptions/);
  assert.equal(fs.existsSync(canonicalPath(dir, 'code')), false);
});

test('code merge refuses partials that state different languages', (t) => {
  const dir = workspaceCopy(t);
  splitStep(dir, 'code');
  editPartial(dir, 'code', 'billing', (p) => { p.language = 'go'; });
  const merge = ddd('code', 'merge', dir);
  assert.equal(merge.status, 1);
  assert.match(merge.output, /language/);
});

test('contracts check-context refuses an entry whose domain is another context', (t) => {
  const dir = workspaceCopy(t);
  splitStep(dir, 'contracts');
  const billing = readJson(partialPath(dir, 'contracts', 'billing'));
  editPartial(dir, 'contracts', 'subscriptions', (p) => { p.entries.push(billing.entries[0]); });
  const run = ddd('contracts', 'check-context', dir, '--context', 'subscriptions');
  assert.equal(run.status, 1);
  assert.match(run.output, /domain.*billing/);
});

test('contracts check-context refuses an entry whose connect provenance is unknown', (t) => {
  const dir = workspaceCopy(t);
  splitStep(dir, 'contracts');
  editPartial(dir, 'contracts', 'billing', (p) => { p.entries[0].provenance.connect = 'ghost-message'; });
  const run = ddd('contracts', 'check-context', dir, '--context', 'billing');
  assert.equal(run.status, 1);
  assert.match(run.output, /ghost-message/);
});

test('contracts merge accepts a context with no entries', (t) => {
  const dir = workspaceCopy(t);
  splitStep(dir, 'contracts');
  assert.deepEqual(readJson(partialPath(dir, 'contracts', 'fulfilment')).entries, []);
  assert.equal(ddd('contracts', 'merge', dir).status, 0);
});

const MODULE = path.join(path.dirname(BIN), '..', 'lib', 'context_fanout.mjs');

function editJson(file, change) {
  const doc = readJson(file);
  change(doc);
  writeJson(file, doc);
}

const editUpstream = (dir, rel, change) => editJson(path.join(dir, rel), change);

const childOf = (node, key) => node[key];

function setAt(doc, keys, value) {
  const parent = keys.slice(0, -1).reduce(childOf, doc);
  parent[keys.at(-1)] = value;
}

const setting = (keys, value) => (doc) => setAt(doc, keys, value);

function assertRefused(run, pattern) {
  assert.equal(run.status, 1, run.output);
  assert.match(run.output, pattern);
}

function assertUsageError(run, pattern) {
  assert.equal(run.status, 2, run.output);
  assert.match(run.output, pattern);
}

function splitWorkspace(t, step) {
  const dir = workspaceCopy(t);
  splitStep(dir, step);
  return dir;
}

const checkContext = (dir, step, ctx) => ddd(step, 'check-context', dir, '--context', ctx);

function forgetMessages(doc) {
  doc.messages = [];
  doc.events = [];
  doc.commands = [];
}

test('define check-context accepts any message id when connect and discover list no messages', (t) => {
  const dir = splitWorkspace(t, 'define');
  editUpstream(dir, '05-connect/connect.json', forgetMessages);
  editUpstream(dir, '02-discover/discover.json', forgetMessages);
  editPartial(dir, 'define', 'billing', (p) => { p.canvas.outbound[0].messages[0].id = 'no-such-message'; });
  assertExitsZero('define', 'check-context', dir, '--context', 'billing');
});

test('define check-context refuses a quality attribute that names another context', (t) => {
  const dir = splitWorkspace(t, 'define');
  const lead = readJson(partialPath(dir, 'define', LEAD));
  editPartial(dir, 'define', 'billing', (p) => { p.quality_attributes = [{ ...lead.quality_attributes[0], context: 'fulfilment' }]; });
  assertRefused(checkContext(dir, 'define', 'billing'), /quality_attributes\[0\]\.context: 'fulfilment' is not 'billing' or 'system'/);
});

test('define check-context accepts a quality attribute for the whole system', (t) => {
  const dir = splitWorkspace(t, 'define');
  const lead = readJson(partialPath(dir, 'define', LEAD));
  editPartial(dir, 'define', 'billing', (p) => { p.quality_attributes = [{ ...lead.quality_attributes[0], context: 'system' }]; });
  assertExitsZero('define', 'check-context', dir, '--context', 'billing');
});

test('define check-context refuses a canvas that names another context', (t) => {
  const dir = splitWorkspace(t, 'define');
  editPartial(dir, 'define', 'billing', setting(['canvas', 'context'], 'fulfilment'));
  assertRefused(checkContext(dir, 'define', 'billing'), /canvas\.context: 'fulfilment' is not 'billing'/);
});

test('code check-context accepts any deployable when organise lists no deployables', (t) => {
  const dir = splitWorkspace(t, 'code');
  editUpstream(dir, '06-organise/organise.json', setting(['deployables'], []));
  editPartial(dir, 'code', 'billing', setting(['context_spec', 'deployable'], 'mainframe'));
  assertExitsZero('code', 'check-context', dir, '--context', 'billing');
});

test('code check-context refuses a deployable that does not place the context', (t) => {
  const dir = splitWorkspace(t, 'code');
  editPartial(dir, 'code', 'billing', setting(['context_spec', 'deployable'], 'warehouse'));
  assertRefused(checkContext(dir, 'code', 'billing'), /context_spec\.deployable: 'warehouse' does not place 'billing' in 06-organise\/organise\.json/);
});

test('code check-context refuses a context spec that names another context', (t) => {
  const dir = splitWorkspace(t, 'code');
  editPartial(dir, 'code', 'billing', setting(['context_spec', 'context'], 'fulfilment'));
  assertRefused(checkContext(dir, 'code', 'billing'), /context_spec\.context: 'fulfilment' is not 'billing'/);
});

test('check-context refuses a partial that is not valid JSON', (t) => {
  const dir = splitWorkspace(t, 'define');
  fs.writeFileSync(partialPath(dir, 'define', 'billing'), '{');
  assertRefused(checkContext(dir, 'define', 'billing'), /error: 08-define\/contexts\/billing\.json: invalid JSON: /);
});

test('contracts merge refuses 2 contexts that claim the same entry id', (t) => {
  const dir = splitWorkspace(t, 'contracts');
  const billing = readJson(partialPath(dir, 'contracts', 'billing'));
  editPartial(dir, 'contracts', LEAD, (p) => { p.entries.push({ ...billing.entries[0], domain: LEAD }); });
  const pattern = new RegExp(`entries\\[\\]\\.id: '${billing.entries[0].id}' is claimed by both 'billing' and 'subscriptions'`);
  assertRefused(ddd('contracts', 'merge', dir), pattern);
});

function dropSharedFields(p) {
  delete p.language;
  delete p.framework;
  delete p.architecture_style;
}

test('code merge keeps the language of the existing canonical file when no partial states one', (t) => {
  const dir = workspaceCopy(t);
  const original = splitStep(dir, 'code');
  for (const ctx of CONTEXTS) editPartial(dir, 'code', ctx, dropSharedFields);
  writeJson(canonicalPath(dir, 'code'), { ...original, contexts: [] });
  assertExitsZero('code', 'merge', dir);
  assert.equal(readJson(canonicalPath(dir, 'code')).language, original.language);
});

test('merge names the inputs under ddd/ when the manifest gives no ddd_dir', (t) => {
  const dir = splitWorkspace(t, 'define');
  editUpstream(dir, 'manifest.json', (doc) => { doc.ddd_dir = undefined; });
  assertExitsZero('define', 'merge', dir);
  assert.equal(readJson(canonicalPath(dir, 'define')).inputs[0], 'ddd/01-understand/understand.json');
});

test('merge names the inputs under the ddd_dir of the manifest', (t) => {
  const dir = splitWorkspace(t, 'define');
  editUpstream(dir, 'manifest.json', (doc) => { doc.ddd_dir = 'design'; });
  assertExitsZero('define', 'merge', dir);
  assert.equal(readJson(canonicalPath(dir, 'define')).inputs[0], 'design/01-understand/understand.json');
});

test('code merge without an existing canonical file adds the scaffold and handoff', (t) => {
  const dir = splitWorkspace(t, 'code');
  assertExitsZero('code', 'merge', dir);
  const merged = readJson(canonicalPath(dir, 'code'));
  assert.deepEqual([merged.scaffold, merged.handoff], [{ generated: false }, { plan_path: 'ddd/09-code/implementation-plan.md' }]);
});

test('merge lists every context when the contexts folder is missing', (t) => {
  const dir = workspaceCopy(t);
  assertRefused(ddd('define', 'merge', dir), /missing context partials: billing, fulfilment, subscriptions \(expected under 08-define\/contexts\/\)/);
});

test('merge refuses a partial for a context that decompose does not list', (t) => {
  const dir = splitWorkspace(t, 'define');
  fs.copyFileSync(partialPath(dir, 'define', 'billing'), partialPath(dir, 'define', 'marketing'));
  assertRefused(ddd('define', 'merge', dir), /08-define\/contexts\/: partials for contexts that 03-decompose\/decompose\.json does not list: marketing/);
});

test('check-context refuses a workspace with no decompose file', (t) => {
  const dir = splitWorkspace(t, 'define');
  fs.rmSync(path.join(dir, '03-decompose', 'decompose.json'));
  assertRefused(checkContext(dir, 'define', 'billing'), /error: 03-decompose\/decompose\.json: not found or not valid JSON under /);
});

test('merge refuses a workspace with no decompose file', (t) => {
  const dir = splitWorkspace(t, 'define');
  fs.rmSync(path.join(dir, '03-decompose', 'decompose.json'));
  assertRefused(ddd('define', 'merge', dir), /error: 03-decompose\/decompose\.json: not found or not valid JSON under /);
});

test('merge refuses a decompose file with no bounded contexts', (t) => {
  const dir = splitWorkspace(t, 'define');
  editUpstream(dir, '03-decompose/decompose.json', setting(['bounded_contexts'], []));
  assertRefused(ddd('define', 'merge', dir), /03-decompose\/decompose\.json: no bounded_contexts\[\] to merge/);
});

test('merge reports the check errors of a broken partial and writes nothing', (t) => {
  const dir = splitWorkspace(t, 'define');
  editPartial(dir, 'define', 'billing', (p) => { p.context = 'fulfilment'; });
  assertRefused(ddd('define', 'merge', dir), /error: 08-define\/contexts\/billing\.json: context: 'fulfilment' is not 'billing'/);
  assert.equal(fs.existsSync(canonicalPath(dir, 'define')), false);
});

test('check-context prints ok for a partial that passes', (t) => {
  const dir = splitWorkspace(t, 'define');
  const run = checkContext(dir, 'define', 'billing');
  assert.equal(run.status, 0, run.output);
  assert.equal(run.output, 'ok: 08-define/contexts/billing.json\n');
});

test('merge prints the number of merged contexts', (t) => {
  const dir = splitWorkspace(t, 'define');
  assert.equal(ddd('define', 'merge', dir).output, 'merged 3 contexts into 08-define/define.json\n');
});

test('check-context accepts the --context=<ctx> form', (t) => {
  const dir = splitWorkspace(t, 'define');
  assertExitsZero('define', 'check-context', dir, '--context=billing');
});

test('merge --help prints the usage and exits 0', () => {
  assert.deepEqual(ddd('define', 'merge', '--help'), { status: 0, output: 'usage: ddd <define|code|contracts> merge <ddd-dir>\n' });
});

test('merge refuses an unknown flag with exit 2', () => {
  assertUsageError(ddd('define', 'merge', 'x', '--bogus'), /^usage: ddd <define\|code\|contracts> merge <ddd-dir>\nerror: unrecognized argument: --bogus\n$/);
});

test('merge refuses a missing directory argument with exit 2', () => {
  assertUsageError(ddd('define', 'merge'), /error: expected exactly 1 <ddd-dir>\n$/);
});

test('check-context refuses a missing --context with exit 2', () => {
  assertUsageError(ddd('define', 'check-context', 'x'), /^usage: ddd <define\|code\|contracts> check-context <ddd-dir> --context <ctx>\nerror: --context <ctx> is required\n$/);
});

function callMain(argv) {
  const script = `import { main } from ${JSON.stringify(pathToFileURL(MODULE).href)}; process.exitCode = main(${JSON.stringify(argv)});`;
  const run = spawnSync(process.execPath, ['--input-type=module', '-e', script], { encoding: 'utf8' });
  return { status: run.status, output: run.stdout + run.stderr };
}

test('the fan-out main refuses an unknown command with exit 2', () => {
  assert.deepEqual(callMain(['define', 'render']), { status: 2, output: "error: unknown fan-out command 'define render'\n" });
});
