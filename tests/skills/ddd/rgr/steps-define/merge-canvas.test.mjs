import assert from 'node:assert/strict';
import { test } from 'node:test';
import { editJson, readJson, runMain, workspace } from './fixtures.mjs';
import { prefill } from './scenarios.mjs';

const DEFINE_JSON = '08-define/define.json';
const CONNECT = '05-connect/connect.json';
const PURPOSE = 'Billing takes the money once per week and reports failures.';
const STRIPE_OLD = { collaborator: 'stripe', relationship: 'open-host-service', messages: [{ id: 'refund-card', kind: 'command' }, { id: 'card-charged', kind: 'response' }] };
const REVERSED_TEXT = "flow F9 step 1 draws 'start-subscription' subscriptions→subscriber, but discover says subscriber issues that command — recorded as inbound (producer → consumer)";
const GHOST_TEXT = "collaborator 'ghost' is not a known context, actor, external system or connect party";

const isContext = (id, canvas) => canvas.context === id;
const hasCollaborator = (collaborator, entry) => entry.collaborator === collaborator;
const billingOf = (define) => define.canvases.find(isContext.bind(undefined, 'billing'));
const idOf = (item) => item.id;
const termOf = (term) => term.term;
const deprecation = (canvas) => [canvas.context, typeof canvas.deprecated_at];
const outboundOf = (canvas, collaborator) => canvas.outbound.find(hasCollaborator.bind(undefined, collaborator));

function changeBilling(change, define) {
  change(billingOf(define));
}

function writtenAfter(t, rel, change) {
  const dir = workspace(t);
  editJson(dir, rel, change);
  runMain(t, prefill.main, [dir, '--write']);
  return readJson(dir, DEFINE_JSON);
}

const mergedBilling = (t, change) => billingOf(writtenAfter(t, DEFINE_JSON, changeBilling.bind(undefined, change)));

function pushFlowStep(step, connect) {
  connect.flows.push({ id: 'F9', steps: [step] });
}

const draftWithFlow = (t, step) => writtenAfter(t, CONNECT, pushFlowStep.bind(undefined, step));

const handPurpose = (c) => { c.purpose = PURPOSE; };
const todoPurpose = (c) => { c.purpose = 'TODO: old'; };
const noDecisions = (c) => { c.business_decisions = []; };
const taggedAssumptions = (c) => { c.assumptions = ['[define A1] kept wording', 'free text']; };
const ownBusinessModel = (c) => { c.strategic_classification.business_model = 'engagement-creator'; };
const ownEvolution = (c) => { c.strategic_classification.evolution = 'genesis'; };
const ownTerms = (c) => { c.ubiquitous_language = [{ term: 'Ledger', definition: 'The record.' }, { term: 'Box', definition: 'A kit.' }]; };
const todoTerm = (c) => { c.ubiquitous_language = [{ term: 'Box', definition: 'TODO' }]; };
const oldStripe = (c) => { c.outbound.push(structuredClone(STRIPE_OLD)); };
const partnership = (c) => { c.outbound[0].relationship = 'partnership'; };
const oldBank = (c) => { c.outbound.push({ ...structuredClone(STRIPE_OLD), collaborator: 'bank' }); };
const responseOnlyBank = (c) => { c.outbound.push({ collaborator: 'bank', messages: [{ id: 'x', kind: 'response' }] }); };
const reviewerNote = (c) => { c.reviewer_note = 'checked'; };
const legacyCanvas = (define) => { define.canvases.push({ context: 'legacy', purpose: 'Old.' }); };
const handC4Line = (define) => { define.system_context_c4_mermaid += '\n  Person(cook, "Cook")'; };

test('prefill --write keeps a hand-written purpose', (t) => {
  assert.equal(mergedBilling(t, handPurpose).purpose, PURPOSE);
});

test('prefill --write replaces a TODO purpose with the new draft', (t) => {
  assert.match(mergedBilling(t, todoPurpose).purpose, /^TODO: write 2–4 sentences in business language/);
});

test('prefill --write replaces an empty business decision list with the new draft', (t) => {
  assert.deepEqual(mergedBilling(t, noDecisions).business_decisions, ["[draft from policy charge-on-choice] Whenever 'Meals Chosen' (event from subscriptions) → 'Charge Week' (automatic)"]);
});

test('prefill --write keeps an old assumption whose tag the draft repeats', (t) => {
  assert.deepEqual(mergedBilling(t, taggedAssumptions).assumptions, ['[define A1] kept wording', 'free text']);
});

test('prefill --write keeps the old business model', (t) => {
  assert.equal(mergedBilling(t, ownBusinessModel).strategic_classification.business_model, 'engagement-creator');
});

test('prefill --write keeps the old evolution', (t) => {
  assert.equal(mergedBilling(t, ownEvolution).strategic_classification.evolution, 'genesis');
});

test('prefill --write keeps a defined old term and appends old-only terms', (t) => {
  assert.deepEqual(mergedBilling(t, ownTerms).ubiquitous_language, [{ term: 'Box', definition: 'A kit.' }, { term: 'Ledger', definition: 'The record.' }]);
});

test('prefill --write replaces an old TODO term with the new draft term', (t) => {
  const canvas = mergedBilling(t, todoTerm);
  assert.deepEqual(canvas.ubiquitous_language.map(termOf), ['Box']);
  assert.notEqual(canvas.ubiquitous_language[0].definition, 'TODO');
});

test('prefill --write keeps the old relationship over a guessed one', (t) => {
  assert.equal(outboundOf(mergedBilling(t, oldStripe), 'stripe').relationship, 'open-host-service');
});

test('prefill --write keeps a decompose relationship over the old one', (t) => {
  assert.equal(outboundOf(mergedBilling(t, partnership), 'fulfilment').relationship, 'published-language');
});

test('prefill --write appends old messages that are not responses', (t) => {
  assert.deepEqual(outboundOf(mergedBilling(t, oldStripe), 'stripe').messages.map(idOf), ['charge-card', 'refund-card']);
});

test('prefill --write keeps an old-only collaborator without its responses', (t) => {
  assert.deepEqual(outboundOf(mergedBilling(t, oldBank), 'bank'), { collaborator: 'bank', relationship: 'open-host-service', messages: [{ id: 'refund-card', kind: 'command' }] });
});

test('prefill --write drops an old-only collaborator that has only responses', (t) => {
  assert.equal(outboundOf(mergedBilling(t, responseOnlyBank), 'bank'), undefined);
});

test('prefill --write keeps an old key that the draft does not have', (t) => {
  assert.equal(mergedBilling(t, reviewerNote).reviewer_note, 'checked');
});

test('prefill --write moves a canvas of a removed context to deprecated', (t) => {
  assert.deepEqual(writtenAfter(t, DEFINE_JSON, legacyCanvas).deprecated.map(deprecation), [['legacy', 'string']]);
});

test('prefill --write logs a relationship assumption in the envelope', (t) => {
  const define = draftWithFlow(t, { seq: 1, from: 'subscriptions', to: 'subscriber', message: 'start-subscription', kind: 'command' });
  assert.deepEqual(define.assumptions.at(-1), { id: 'A2', text: `subscriptions: ${REVERSED_TEXT}`, confidence: 'low' });
});

test('prefill --write cites a relationship assumption on the canvas', (t) => {
  const define = draftWithFlow(t, { seq: 1, from: 'subscriptions', to: 'subscriber', message: 'start-subscription', kind: 'command' });
  assert.ok(define.canvases[0].assumptions.includes(`[define A2] ${REVERSED_TEXT}`));
});

test('prefill --write logs a relationship question in the envelope', (t) => {
  const define = draftWithFlow(t, { seq: 1, from: 'ghost', to: 'billing', message: 'boo', kind: 'event' });
  assert.deepEqual(define.open_questions.at(-1), { id: 'Q2', text: `billing: ${GHOST_TEXT}`, blocking: false, owner: 'ddd-connect' });
});

test('prefill --write cites a relationship question on the canvas', (t) => {
  const define = draftWithFlow(t, { seq: 1, from: 'ghost', to: 'billing', message: 'boo', kind: 'event' });
  assert.ok(billingOf(define).open_questions.includes(`[define Q2] ${GHOST_TEXT}`));
});

test('prefill --write keeps the hand-added lines of the C4 block', (t) => {
  assert.match(writtenAfter(t, DEFINE_JSON, handC4Line).system_context_c4_mermaid, /\n {2}Person\(cook, "Cook"\)\n/);
});
