import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { test } from 'node:test';
import { editJson, runMain, workspace } from './fixtures.mjs';
import { prefill } from './scenarios.mjs';

const CONNECT = '05-connect/connect.json';
const DECOMPOSE = '03-decompose/decompose.json';
const DISCOVER = '02-discover/discover.json';
const UNDERSTAND = '01-understand/understand.json';
const ORGANISE = '06-organise/organise.json';

function factsAfter(t, rel, change) {
  const dir = workspace(t);
  editJson(dir, rel, change);
  const [facts, system] = prefill.buildFacts(prefill.loadWorkspace(dir));
  return { facts, system };
}

const hasCollaborator = (collaborator, entry) => entry.collaborator === collaborator;
const hasId = (id, item) => item.id === id;
const hasTerm = (term, entry) => entry.term === term;
const notId = (id, item) => item.id !== id;
const noteText = (note) => `${note.kind}: ${note.text}`;
const entryOf = (entries, collaborator) => entries.find(hasCollaborator.bind(undefined, collaborator));
const contextOf = (decompose, id) => decompose.bounded_contexts.find(hasId.bind(undefined, id));
const termOf = (fact, term) => fact.terms.find(hasTerm.bind(undefined, term));
const noteTexts = (fact) => fact.relationship_notes.map(noteText);
const viaOf = (message) => [message.via, message.sync, message.via_source];
const guess = (i) => ({ id: `A${i + 1}`, text: `billing guess ${i + 1}`, confidence: 'low' });

function pushFlow(flow, connect) {
  connect.flows.push(flow);
}

const addFlow = (id, ...steps) => pushFlow.bind(undefined, { id, steps });
const step = (seq, from, to, message, kind) => ({ seq, from, to, message, kind });

const withStripeResponse = addFlow('F9', { ...step(1, 'billing', 'stripe', 'charge-card', 'command'), via: 'http', sync: true }, step(2, 'stripe', 'billing', 'card-charged', 'response'));
const withLoneResponse = addFlow('F8', step(1, 'stripe', 'billing', 'card-charged', 'response'));
const withCourierQuery = addFlow('F7', step(1, 'courier', 'fulfilment', 'track', 'query'), step(2, 'fulfilment', 'courier', 'tracked', 'response'));
const withReversedCommand = addFlow('F6', step(4, 'subscriptions', 'subscriber', 'start-subscription', 'command'));
const withUnrelatedEvent = addFlow('F4', step(1, 'fulfilment', 'subscriptions', 'box-shipped', 'event'));
const withGhost = addFlow('F5', step(1, 'ghost', 'billing', 'boo', 'event'));

const withoutR2 = (d) => { d.relationships = d.relationships.filter(notId.bind(undefined, 'R2')); };
const withReversedR1 = (d) => { d.relationships[0] = { ...d.relationships[0], upstream: 'billing', downstream: 'subscriptions' }; };
const withoutStripeContract = (c) => { delete c.messages.find(hasId.bind(undefined, 'charge-card')).contract; };
const withoutFlows = (c) => { c.flows = []; };
const withoutStripe = (c) => { c.messages = c.messages.filter(notId.bind(undefined, 'charge-card')); c.flows = []; };
const withFulfilmentAggregate = (d) => { contextOf(d, 'fulfilment').owns_aggregates = ['subscription']; };
const withLowerCaseBox = (d) => { contextOf(d, 'billing').terms = [{ term: 'box', meaning_here: 'A crate.' }]; };
const with17Assumptions = (d) => { d.assumptions = Array.from({ length: 17 }, (_, i) => guess(i)); };
const withQuestion = (d) => { d.open_questions = [{ id: 'Q1', text: 'who pays?', blocking: true }]; };
const withoutFulfilmentWork = (d) => { Object.assign(contextOf(d, 'fulfilment'), { owns_commands: [], owns_aggregates: [] }); };
const withSystemSubscriber = (u) => { u.actors.find(hasId.bind(undefined, 'subscriber')).kind = 'system'; };
const withParties = (c) => { c.parties = [{ id: 'bank', name: 'Bank', kind: 'external-system' }, { id: 'auditor', kind: 'person' }]; };
const withBillingInFulfilment = (d) => { contextOf(d, 'billing').subdomains = ['billing', 'fulfilment']; };
const withHostedFulfilment = (o) => { o.deployables[0].hosts_runtime_of = ['fulfilment']; };

test('buildFacts attaches a flow response to its request message', (t) => {
  const { facts } = factsAfter(t, CONNECT, withStripeResponse);
  assert.deepEqual(entryOf(facts.get('billing').outbound, 'stripe').messages[0].response, { id: 'card-charged', name: 'card-charged', payload: [] });
});

test('buildFacts records a question for a response without a request', (t) => {
  const { facts } = factsAfter(t, CONNECT, withLoneResponse);
  assert.ok(noteTexts(facts.get('billing')).includes("question: flow F8 step 1: response 'card-charged' has no request step billing→stripe before it — not recorded; fix the flow in ddd-connect"));
});

test('buildFacts adds a response request that only the flow names', (t) => {
  const { facts } = factsAfter(t, CONNECT, withCourierQuery);
  assert.deepEqual(entryOf(facts.get('fulfilment').inbound, 'courier').messages.at(-1).response, { id: 'tracked', name: 'tracked', payload: [] });
});

test('buildFacts reverses a command that discover says the actor issues', (t) => {
  const { facts } = factsAfter(t, CONNECT, withReversedCommand);
  assert.ok(noteTexts(facts.get('subscriptions')).includes("assumption: flow F6 step 4 draws 'start-subscription' subscriptions→subscriber, but discover says subscriber issues that command — recorded as inbound (producer → consumer)"));
});

test('buildFacts takes a context relationship from the message contract when decompose has none', (t) => {
  const { facts } = factsAfter(t, DECOMPOSE, withoutR2);
  assert.equal(entryOf(facts.get('billing').outbound, 'fulfilment').relationship, 'published-language');
  assert.ok(noteTexts(facts.get('billing')).includes("assumption: relationship with fulfilment taken from the connect message contract ('published-language'); decompose has no relationship billing→fulfilment"));
});

test('buildFacts marks a context relationship unspecified when neither decompose nor a contract names it', (t) => {
  const { facts } = factsAfter(t, CONNECT, withUnrelatedEvent);
  assert.equal(entryOf(facts.get('subscriptions').inbound, 'fulfilment').relationship, 'unspecified');
  assert.ok(noteTexts(facts.get('subscriptions')).includes("note: messages flow between fulfilment and subscriptions but decompose.json has no relationship between them — the canvas relationship is define's choice; ddd-decompose should adopt it"));
});

test('buildFacts notes a decompose relationship that points the other way', (t) => {
  const { facts } = factsAfter(t, DECOMPOSE, withReversedR1);
  assert.equal(entryOf(facts.get('billing').inbound, 'subscriptions').relationship_note, 'decompose R1 lists subscriptions as downstream of billing; message direction is the other way — check');
});

test('buildFacts guesses conformist for an external system of a non-core context without a contract', (t) => {
  const { facts } = factsAfter(t, CONNECT, withoutStripeContract);
  assert.equal(entryOf(facts.get('billing').outbound, 'stripe').relationship, 'conformist');
  assert.ok(noteTexts(facts.get('billing')).includes("assumption: 'conformist' guessed for external system stripe (core contexts protect their model; others conform) — confirm"));
});

test('buildFacts asks about a collaborator that no step knows', (t) => {
  const { facts } = factsAfter(t, CONNECT, withGhost);
  assert.equal(entryOf(facts.get('billing').inbound, 'ghost').relationship, 'unspecified');
  assert.ok(noteTexts(facts.get('billing')).includes("question: collaborator 'ghost' is not a known context, actor, external system or connect party"));
});

test('buildFacts fills via from the integration decision for a message without one', (t) => {
  const { facts } = factsAfter(t, CONNECT, withoutFlows);
  assert.deepEqual(viaOf(entryOf(facts.get('billing').inbound, 'subscriptions').messages[0]), ['in-process', false, 'integration decision R1 (in-process-call, same deployable)']);
});

test('buildFacts keeps the message bus for async events between 2 deployables', (t) => {
  const { facts } = factsAfter(t, CONNECT, withoutFlows);
  assert.deepEqual(viaOf(entryOf(facts.get('fulfilment').inbound, 'billing').messages[0]), ['message-bus', false, 'integration decision R2 (async-events)']);
});

test('buildFacts adds a TODO term for an owned aggregate that no term names', (t) => {
  const { facts } = factsAfter(t, DECOMPOSE, withFulfilmentAggregate);
  assert.equal(termOf(facts.get('fulfilment'), 'Subscription').definition, "TODO: define 'Subscription' as a concept (it is aggregate candidate subscription: handles start-subscription, choose-meals; emits subscription-started, meals-chosen) — say what it IS here");
});

test('buildFacts marks the second spelling of a term as a duplicate', (t) => {
  const { facts } = factsAfter(t, DECOMPOSE, withLowerCaseBox);
  assert.deepEqual(termOf(facts.get('billing'), 'Box'), { term: 'Box', definition: "TODO: duplicate of 'box' (case or wording differs) — keep one term per concept: merge or rename", avoid: [], sources: ['glossary.md context section', 'duplicate'] });
});

test('buildFacts caps the carried assumptions at 15 and counts the rest', (t) => {
  const carried = factsAfter(t, DISCOVER, with17Assumptions).facts.get('billing').carried_assumptions;
  assert.deepEqual([carried.length, carried[0], carried[15]], [16, '[discover A1] billing guess 1 (confidence low)', '[upstream] … 2 more upstream assumptions name this context — see the step JSON files']);
});

test('buildFacts counts every upstream question that does not name the context', (t) => {
  assert.equal(factsAfter(t, DISCOVER, withQuestion).facts.get('billing').uncarried.open_questions, 6);
});

test('buildFacts never suggests analysis-context for a context without commands', (t) => {
  assert.deepEqual(factsAfter(t, DECOMPOSE, withoutFulfilmentWork).facts.get('fulfilment').suggested_roles, ['other']);
});

test('buildFacts suggests gateway from the external-system heuristic when no external endpoint is recorded', (t) => {
  assert.equal(factsAfter(t, CONNECT, withoutStripe).facts.get('billing').suggested_roles_why[0], 'decompose applied the external-system heuristic, but no external message endpoint is recorded — check connect');
});

test('buildFacts classifies an understand system actor as system-actor', (t) => {
  const { facts } = factsAfter(t, UNDERSTAND, withSystemSubscriber);
  assert.equal(entryOf(facts.get('subscriptions').inbound, 'subscriber').collaborator_kind, 'system-actor');
});

test('buildFacts lists a connect party that discover does not know', (t) => {
  assert.deepEqual(factsAfter(t, CONNECT, withParties).system.external_systems.at(-1), { id: 'bank', name: 'Bank', kind: 'external', description: '', source: 'connect.parties' });
});

test('buildFacts keeps the most demanding domain and the earliest evolution of the subdomains', (t) => {
  const { domain, evolution } = factsAfter(t, DECOMPOSE, withBillingInFulfilment).facts.get('billing').classification;
  assert.deepEqual([domain, evolution], ['supporting', 'product']);
});

test('buildFacts names the deployables that host the runtime of a context', (t) => {
  assert.deepEqual(factsAfter(t, ORGANISE, withHostedFulfilment).facts.get('fulfilment').hosted_by, ['app']);
});

test('prefill exits 1 without decompose.json', (t) => {
  const dir = workspace(t);
  fs.rmSync(path.join(dir, DECOMPOSE));
  const run = runMain(t, prefill.main, [dir]);
  assert.deepEqual([run.code, run.stderr], [1, 'error: 03-decompose/decompose.json missing — run ddd-decompose first (modes.md §0)\n']);
});
