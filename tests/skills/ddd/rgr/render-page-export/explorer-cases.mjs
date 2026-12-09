import path from 'node:path';
import { LIB } from '../../paths.mjs';
import { asJson, bare, mealkit, redact, stepsOnly, variant } from './workspaces.mjs';

const explorers = await import(path.join(LIB, 'render', 'explorers', 'index.mjs'));
const domain = await import(path.join(LIB, 'render', 'explorers', 'domain.mjs'));
const contracts = await import(path.join(LIB, 'render', 'explorers', 'contracts.mjs'));
const artifacts = await import(path.join(LIB, 'render', 'explorers', 'artifacts.mjs'));
const everything = await import(path.join(LIB, 'render', 'explorers', 'everything.mjs'));

const MODULES = { domain, contracts, artifacts, everything };

function sectionText(name, ws) {
  const out = MODULES[name].section(ws, {}, { ids: new explorers.IdRegistry() });
  return redact(asJson(out));
}

const contextsText = (ws) => redact(asJson(domain.contexts(ws)));

const EXTRA_CODE = {
  context: 'loose',
  implementation_pattern: 'transaction-script',
  domain_services: [{ name: 'Pricer', command: 'price-box', description: 'Prices a box' }, 'not a record'],
  application_services: [{ name: 'Checkout' }],
  ports: [{ name: 'Clock', kind: 'driving' }, { name: 'Mailer', kind: 'driven', description: 'Sends mail' }],
  adapters: [{ port: 'Clock', implementation: 'SystemClock' }, { port: 'Clock', implementation: 'FakeClock' }],
  read_models: [{ name: 'Menu', source_events: ['menu-published'] }],
  tests: [{ invariant: 'one box a week', test: 'test_one_box' }],
  design_path: 'ddd/09-code/loose/design.md',
};

const EXTRA_CANVAS = {
  context: 'loose',
  name: 'Loose Ends',
  purpose: 'Holds what fits nowhere',
  domain_roles: ['draft'],
  business_decisions: ['Keep it small'],
  verification_metrics: ['Nobody calls it'],
  inbound: [{ collaborator: 'subscriber', messages: [{ id: 'poke' }] }, 'not a record'],
  outbound: [{ collaborator: 'billing', relationship: 'conformist', messages: [{ id: 'bill', kind: 'event' }] }],
  ubiquitous_language: [{ term: 'End', definition: 'A thing left over' }, { term: 'Bare' }],
  canvas_path: 'elsewhere/loose.md',
};

const CONTRACT_EXTRA = {
  id: 'poke',
  kind: 'event',
  inherited: true,
  direction: 'inbound',
  client: 'subscriber',
  channels: [{ via: 'queue', sync: false }, { via: 'http', sync: true, delivery: 'at-least-once', note: 'retry' }, { via: 'mail' }, 'not a record'],
  provenance: { connect: 'poke', relationship: 'r1', flows: ['F1'] },
  termsOfUse: 'Free for all',
  glossary: 'ddd/glossary.md',
  schema: 'ddd/10-contracts/schemas/poke.schema.json',
};

const POKE_SCHEMA = {
  title: 'Poke request',
  type: 'object',
  additionalProperties: false,
  required: ['who'],
  properties: {
    who: { type: 'string', pattern: '^[a-z]+$', description: 'Who pokes' },
    when: { type: ['string', 'null'], format: 'date-time' },
    tags: { type: 'array', items: { type: 'string' }, minItems: 1, uniqueItems: true },
    parts: { type: 'array', items: { type: 'object', properties: { n: { const: 1 } } } },
    mode: { enum: ['soft', 'hard'] },
    shape: { oneOf: [{ title: 'Round', type: 'object', properties: { r: { type: 'number', minimum: 0 } } }, { type: 'object', properties: { w: { type: 'number' } } }] },
    extra: { allOf: [{ properties: { a: { type: 'integer', maximum: 9 } } }] },
    ref: { $ref: '#/$defs/thing' },
  },
  $defs: { thing: { type: 'object', description: 'A shared thing', properties: { id: { type: 'string', maxLength: 4 } } } },
};

const POKE_RESPONSE = { title: 'Something else', description: 'What comes back', type: 'string', minLength: 1 };

const LOOSE_SCHEMAS = {
  poke: { id: 'poke', path: 'ddd/10-contracts/schemas/poke.schema.json', schema: POKE_SCHEMA, example: { who: 'ann', tags: ['a'], parts: [{ n: 1 }], ref: { id: 'x' } }, invalid: [{ why: 'no who', payload: {} }, 'not a record'], entry: CONTRACT_EXTRA },
  'poke.response': { id: 'poke.response', schema: POKE_RESPONSE, example: null, examplePath: 'ddd/10-contracts/examples/poke.response.json', entry: null },
  nothing: { id: 'nothing', path: 'ddd/10-contracts/schemas/nothing.schema.json', schema: null, example: null, entry: {} },
  stray: { id: 'stray', schema: { title: 'Stray', description: 'No entry', type: 'object' }, example: 'x'.repeat(8500), entry: null },
};

function addLooseContracts(steps) {
  steps.contracts.entries.push(CONTRACT_EXTRA, { id: 'nothing', schema: 'ddd/10-contracts/schemas/nothing.schema.json' }, 'not a record', { name: 'no id' });
}

function addLooseSteps(steps) {
  steps.code.contexts.push(EXTRA_CODE);
  steps.define.canvases.push(EXTRA_CANVAS, 'not a record');
  addLooseContracts(steps);
  steps.organise.teams.push({ id: 'loners', owns_contexts: ['loose'] });
  steps.decompose.bounded_contexts.push({ id: 'drift', subdomains: ['nothing', steps.strategize.classifications[1].subdomain] });
}

function addLooseContext(steps, ws) {
  addLooseSteps(steps);
  ws.manifest.ddd_dir = '/ddd/';
  Object.assign(ws.schemas, structuredClone(LOOSE_SCHEMAS));
}

const richWorkspace = () => variant(addLooseContext);

function brokenWorkspace() {
  const ws = stepsOnly({ understand: { produced_by: 'me', plain_words: { what: 'w', extra: ['a', 'b'] }, assumptions: [], open_questions: [{ id: 'Q1', text: 'q' }], deprecated: [] } });
  ws.problems = [{ step: 'discover', error: 'Unexpected token' }];
  return ws;
}

export const EXPLORER_CASES = {
  'domain-mealkit': () => sectionText('domain', mealkit()),
  'domain-rich': () => sectionText('domain', richWorkspace()),
  'domain-define-only': () => sectionText('domain', stepsOnly({ define: { canvases: [{ context: 'solo' }] } })),
  'domain-empty': () => sectionText('domain', bare()),
  'contexts-rich': () => contextsText(richWorkspace()),
  'contracts-mealkit': () => sectionText('contracts', mealkit()),
  'contracts-rich': () => sectionText('contracts', richWorkspace()),
  'contracts-empty': () => sectionText('contracts', bare()),
  'artifacts-mealkit': () => sectionText('artifacts', mealkit()),
  'artifacts-broken': () => sectionText('artifacts', brokenWorkspace()),
  'everything-mealkit': () => sectionText('everything', variant((steps) => { steps.discover.open_questions.push({ id: 'Q9', text: 'Stop?', blocking: true, owner: 'ops' }, { id: 'Q10' }); steps.discover.assumptions.push({ id: 'A9' }); })),
  'everything-one': () => sectionText('everything', stepsOnly({ understand: { assumptions: [{ id: 'A1', text: 'one', confidence: 'low' }], open_questions: [{ id: 'Q1', text: 'one' }] } })),
  'everything-none': () => sectionText('everything', stepsOnly({ understand: {}, discover: [] })),
  'everything-empty': () => sectionText('everything', bare()),
};
