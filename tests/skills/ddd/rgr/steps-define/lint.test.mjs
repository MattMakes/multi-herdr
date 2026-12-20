import assert from 'node:assert/strict';
import { test } from 'node:test';
import { editJson, lines, runMain, workspace } from './fixtures.mjs';
import { render } from './scenarios.mjs';

const DEFINE_JSON = '08-define/define.json';
const BILLING = 1;
const FULFILMENT = 2;

function lintOf(t, mutate, args = ['--check-only']) {
  const dir = workspace(t);
  editJson(dir, DEFINE_JSON, mutate);
  const run = runMain(t, render.main, [dir, ...args]);
  return { code: run.code, lines: lines(run.stdout) };
}

const canvas = (define, index) => define.canvases[index];
const billingInbound = (define) => canvas(define, BILLING).inbound[0];
const billingMessage = (define) => billingInbound(define).messages[0];
const longText = (size) => 'x'.repeat(size);

const ERRORS = [
  ['a missing envelope key', (d) => { delete d.schema_version; }, "envelope: missing 'schema_version'"],
  ['a wrong step name', (d) => { d.step = 'code'; }, "envelope: step must be 'define'"],
  ['a C4 block that does not start with C4Context', (d) => { d.system_context_c4_mermaid = 'graph TD'; }, "system_context_c4_mermaid must start with 'C4Context'"],
  ['a C4 lint error', (d) => { d.system_context_c4_mermaid += '\n  Rel(nobody, app, "x")'; }, "system_context_c4_mermaid: line 5: Rel endpoint 'nobody' is not a declared element"],
  ['a quality attribute without a requirement', (d) => { delete d.quality_attributes[0].requirement; }, "quality_attributes[subscriptions/consistency]: missing 'requirement'"],
  ['a quality attribute with a wrong priority', (d) => { d.quality_attributes[0].priority = 'urgent'; }, 'quality_attributes[subscriptions/consistency]: priority must be high|medium|low'],
  ['a duplicate canvas', (d) => { d.canvases.push(structuredClone(canvas(d, BILLING))); }, 'canvas[billing]: duplicate canvas'],
  ['a canvas of an unknown context', (d) => { canvas(d, BILLING).context = 'ghost'; }, "canvas[ghost]: not a bounded context in decompose.json (known: ['subscriptions', 'billing', 'fulfilment'])"],
  ['a missing canvas', (d) => { d.canvases.pop(); }, "no canvas for bounded context 'fulfilment' — one canvas per context is required"],
  ['a canvas without inbound', (d) => { delete canvas(d, BILLING).inbound; }, "canvas[billing]: missing required key 'inbound'"],
  ['a TODO purpose', (d) => { canvas(d, BILLING).purpose = 'TODO: later'; }, 'canvas[billing]: purpose still a TODO/draft'],
  ['a short purpose', (d) => { canvas(d, BILLING).purpose = 'Takes money.'; }, 'canvas[billing]: purpose is too short (12 chars) — 2–4 sentences in business language'],
  ['a wrong domain', (d) => { canvas(d, BILLING).strategic_classification.domain = 'odd'; }, 'canvas[billing]: strategic_classification.domain must be core|supporting|generic'],
  ['a wrong business model', (d) => { canvas(d, BILLING).strategic_classification.business_model = 'odd'; }, "canvas[billing]: strategic_classification.business_model must be one of ['compliance-enforcer', 'cost-reducer', 'engagement-creator', 'revenue-generator']"],
  ['a wrong evolution', (d) => { canvas(d, BILLING).strategic_classification.evolution = 'odd'; }, 'canvas[billing]: strategic_classification.evolution must be genesis|custom|product|commodity'],
  ['no domain role', (d) => { canvas(d, BILLING).domain_roles = []; }, 'canvas[billing]: domain_roles is empty — pick 1–2 from references/domain-roles.md'],
  ['an unknown domain role', (d) => { canvas(d, BILLING).domain_roles = ['wizard']; }, "canvas[billing]: domain role 'wizard' is not in the contract enum ['analysis-context', 'approver', 'audit-model', 'autonomous-bubble', 'brain', 'bubble-context', 'enforcer', 'engagement-context', 'execution-context', 'funnel', 'gateway', 'interchange-context', 'octopus', 'other', 'specification-model']"],
  ['a TODO role rationale', (d) => { canvas(d, BILLING).domain_roles_rationale = 'TODO'; }, 'canvas[billing]: domain_roles_rationale missing or TODO — say why the role fits (one or two sentences)'],
  ['no business decision', (d) => { canvas(d, BILLING).business_decisions = []; }, 'canvas[billing]: business_decisions is empty — every context decides something; write the rules/invariants'],
  ['a draft business decision', (d) => { canvas(d, BILLING).business_decisions = ['[draft from policy P1] x']; }, 'canvas[billing]: business decision still a TODO/draft: [draft from policy P1] x'],
  ['no verification metric', (d) => { canvas(d, BILLING).verification_metrics = []; }, 'canvas[billing]: verification_metrics is empty — how would you know this context is healthy and its boundary right?'],
  ['a TODO verification metric', (d) => { canvas(d, BILLING).verification_metrics = ['TODO metric']; }, 'canvas[billing]: verification metric still a TODO: TODO metric'],
  ['a term without a definition', (d) => { canvas(d, BILLING).ubiquitous_language = [{ term: 'Charge', definition: '' }]; }, "canvas[billing]: term 'Charge' has no definition"],
  ['a term described as an aggregate candidate', (d) => { canvas(d, BILLING).ubiquitous_language = [{ term: 'Charge', definition: 'An Aggregate Candidate.' }]; }, "canvas[billing]: term 'Charge' is described as an aggregate candidate, not defined — say what it IS in this context"],
  ['2 terms with the same key', (d) => { canvas(d, BILLING).ubiquitous_language.push({ term: 'box (kit)', definition: 'A kit.' }); }, "canvas[billing]: terms 'Box' and 'box (kit)' are the same word — one meaning per term per context: merge or rename"],
  ['a read model without a name', (d) => { canvas(d, BILLING).read_models = ['plain']; }, "canvas[billing]: read_models entries are objects {name, informs, note} — 'plain' has no name"],
  ['a TODO assumption', (d) => { canvas(d, BILLING).assumptions = ['TODO a']; }, 'canvas[billing]: assumption still a TODO: TODO a'],
  ['a TODO open question', (d) => { canvas(d, BILLING).open_questions = ['TODO q']; }, 'canvas[billing]: open question still a TODO: TODO q'],
  ['a collaborator without an id', (d) => { delete billingInbound(d).collaborator; }, 'canvas[billing].inbound: collaborator missing'],
  ['a response message row', (d) => { billingMessage(d).kind = 'response'; }, "canvas[billing].inbound[subscriptions]: 'meals-chosen' has kind 'response' — a response is not a row; put it on its request message as `response: {id, payload}`"],
  ['a message of a wrong kind', (d) => { billingMessage(d).kind = 'blob'; }, "canvas[billing].inbound[subscriptions]: message 'meals-chosen' kind must be command|event|query"],
  ['an unknown message id', (d) => { billingMessage(d).id = 'nope'; }, "canvas[billing].inbound[subscriptions]: message id 'nope' is not in connect.json or discover.json"],
  ['a wrong canvas path', (d) => { canvas(d, BILLING).canvas_path = 'x.md'; }, "canvas[billing]: canvas_path must be exactly 'ddd/08-define/billing/bounded-context-canvas.md' (got 'x.md')"],
  ['a core context without a quality attribute', (d) => { d.quality_attributes = []; }, 'canvas[subscriptions]: core context has no quality attribute — run the light quality storming (references/quality-storming.md)'],
];

const WARNINGS = [
  ['auto mode without envelope assumptions', (d) => { d.assumptions = []; }, 'warning: auto mode with zero envelope assumptions — every guess must be logged (modes.md §3)'],
  ['a quality attribute of an unknown context', (d) => { d.quality_attributes.push({ ...d.quality_attributes[0], context: 'nowhere' }); }, "warning: quality_attributes: unknown context 'nowhere'"],
  ['a quality attribute of the system', (d) => { d.quality_attributes.push({ ...d.quality_attributes[0], context: 'system', scenario: '' }); }, 'warning: quality_attributes[system/consistency]: no scenario — a quality attribute without a concrete scenario is a wish, not a requirement'],
  ['a long purpose', (d) => { canvas(d, BILLING).purpose = longText(1201); }, 'warning: canvas[billing]: purpose is long (1201 chars) — a purpose is not a feature list'],
  ['a domain that differs from strategize', (d) => { canvas(d, BILLING).strategic_classification.domain = 'core'; }, "warning: canvas[billing]: domain 'core' differs from strategize (generic) — ddd validate will warn"],
  ['4 domain roles', (d) => { canvas(d, BILLING).domain_roles = ['gateway', 'brain', 'funnel', 'octopus']; }, 'warning: canvas[billing]: 4 domain roles — more than two usually means the context has several responsibilities'],
  ['a read model that informs an unknown command', (d) => { canvas(d, BILLING).read_models = [{ name: 'Ledger', informs: 'nope' }]; }, "warning: canvas[billing]: read model 'Ledger' informs 'nope', which is not a discover command id"],
  ['an unspecified relationship', (d) => { billingInbound(d).relationship = 'unspecified'; }, 'warning: canvas[billing].inbound[subscriptions]: relationship unspecified — name the context-map pattern'],
  ['a relationship that is not a pattern', (d) => { billingInbound(d).relationship = 'friends'; }, "warning: canvas[billing].inbound[subscriptions]: relationship 'friends' is not a context-mapping pattern"],
  ['a deep depth without quality attributes', (d) => { d.depth = 'deep'; }, 'warning: canvas[billing]: depth=deep but no quality attributes for this context'],
  ['an unknown collaborator', (d) => { billingInbound(d).collaborator = 'mystery'; }, "warning: canvas[billing].inbound: collaborator 'mystery' is not a known context, actor or external system"],
  ['an actor missing from the C4 block', (d) => { canvas(d, FULFILMENT).inbound.push({ collaborator: 'packer', relationship: 'user-interaction', messages: [] }); }, "warning: canvas[fulfilment].inbound: collaborator 'packer' is not in system_context_c4_mermaid — add a Person/System_Ext + Rel line"],
];

const CORE_QA_ERROR = '  - canvas[subscriptions]: core context has no quality attribute — run the light quality storming (references/quality-storming.md)';
const STANDARD_DEPTH_WARNING = "warning: canvas[billing]: generic context with external partner(s) ['stripe'] and no quality attribute — one row (availability/idempotency/timeout) when the partner is on the critical path";
const noChange = () => {};
const todoBillingPurpose = (d) => { canvas(d, BILLING).purpose = 'TODO'; };
const todoPurposes = (d) => { canvas(d, BILLING).purpose = 'TODO'; canvas(d, FULFILMENT).purpose = 'TODO'; };
const noQualityAttributes = (d) => { d.quality_attributes = []; };
const standardDepth = (d) => { d.depth = 'standard'; };

function checkError(mutate, line, t) {
  const result = lintOf(t, mutate);
  assert.equal(result.code, 1);
  assert.ok(result.lines.includes(`  - ${line}`), result.lines.join('\n'));
}

function checkWarning(mutate, line, t) {
  assert.ok(lintOf(t, mutate).lines.includes(line));
}

function registerError([name, mutate, line]) {
  test(`render lint rejects ${name}`, checkError.bind(undefined, mutate, line));
}

function registerWarning([name, mutate, line]) {
  test(`render lint warns on ${name}`, checkWarning.bind(undefined, mutate, line));
}

ERRORS.forEach(registerError);
WARNINGS.forEach(registerWarning);

test('render lint passes the mealkit define.json with no warning', (t) => {
  assert.deepEqual(lintOf(t, noChange), { code: 0, lines: ['lint: OK'] });
});

test('render lint counts the errors in its header line', (t) => {
  assert.equal(lintOf(t, todoPurposes).lines[0], '2 lint error(s) — nothing rendered:');
});

test('render lint with --context skips the canvases of other contexts', (t) => {
  assert.deepEqual(lintOf(t, todoBillingPurpose, ['--check-only', '--context', 'fulfilment']), { code: 0, lines: ['lint: OK'] });
});

test('render lint with --context still checks the core quality attribute rule of the named context', (t) => {
  assert.ok(lintOf(t, noQualityAttributes, ['--check-only', '--context', 'subscriptions']).lines.includes(CORE_QA_ERROR));
});

test('render lint warns at standard depth on a non-core context with an external partner and no quality attribute', (t) => {
  assert.ok(lintOf(t, standardDepth).lines.includes(STANDARD_DEPTH_WARNING));
});
