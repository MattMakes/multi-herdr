import path from 'node:path';
import { LIB } from '../../paths.mjs';
import { asJson, bare, mealkit, stepsOnly, variant } from './workspaces.mjs';

const { buildWorklist } = await import(path.join(LIB, 'render', 'page', 'worklist.mjs'));
const { secVerdict } = await import(path.join(LIB, 'render', 'page', 'sections.mjs'));

const FAILING_GATES = {
  validate: {
    ok: false,
    errors: [['decompose', 'context billing has no owner'], 'a loose chain error', ['balance', 'balance repeats this'], ['nowhere', 'odd step']],
    warnings: [['understand', 'stale: discover changed after understand'], ['connect', 'a soft warning'], ['define', 'stale: not a stale kind for errors']],
  },
  contracts: { ok: false, errors: ['contract choose-meals has no example'], warnings: ['contract week-charged is old'] },
  balance: { errors: ['balance repeats this'], warnings: ['balance is uneasy'] },
  balanceFinal: { errors: ['run 2 is worse'], warnings: [7] },
  errors: [],
};

const PASSING_GATES = { validate: { ok: true, errors: [], warnings: [] }, contracts: { ok: true, errors: [], warnings: [] }, errors: [] };

const ASSUMPTIONS = [
  { id: 'A7', text: 'Refunds are rare', confidence: 'low' },
  { id: 'A8', text: 'Households cook twice a week', confidence: 'low' },
  { id: 'A9', text: 'Couriers are reliable', confidence: 'medium' },
  'not a record',
  { id: 'A10', confidence: 'low' },
];

const QUESTIONS = [
  { id: 'Q7', text: 'Who signs off on refunds?', blocking: true, owner: 'finance' },
  { id: 'Q8', text: 'Can we wait on this?', blocking: false },
  'not a record',
];

const NOTES = [
  { id: 'N7', text: 'Carry the cutoff rule forward', for: ['define', 'code', 'organise'] },
  { id: 'N8', text: 'Nobody reads this', for: ['contracts'] },
  { text: 'A note without an id', for: ['understand'] },
  'not a record',
  { id: 'N9', for: 'connect' },
];

const DECISIONS = [
  { id: 'D5', question: 'One option only?', kind: 'scope', options: [{ id: 'A', summary: 'Only this' }] },
  { id: 'D6', options: [] },
];

function addGuessesAndNotes(steps) {
  steps.understand.assumptions = ASSUMPTIONS;
  steps.understand.notes_for_downstream = NOTES;
}

function addQuestionsAndDecisions(steps) {
  steps.discover.open_questions = QUESTIONS;
  steps.connect.decisions = DECISIONS;
}

function enrich(steps) {
  addGuessesAndNotes(steps);
  addQuestionsAndDecisions(steps);
  steps.define.notes_for_downstream = [{ id: 'N1', text: 'Traced by name', for: ['code'] }];
  steps.code.notes = 'define N1 is handled here';
  steps.strategize = 'not a record';
}

export const richWorkspace = () => variant(enrich);

const worklistText = (ws, gates) => asJson(buildWorklist(ws, gates));

const STATUS_ALL = { done: 10 };

function verdictText(ws, gates, items, status) {
  return asJson(secVerdict(ws, gates, items, status));
}

const item = (kind, step) => ({ kind, step, title: `${kind} item`, detail: '', source: 'test', extra: {} });

const singleSteps = {
  decompose: { bounded_contexts: [{ id: 'one' }] },
  organise: { deployables: [{ id: 'app' }] },
  connect: { messages: [{ id: 'm' }] },
};

function failingVerdict() {
  const ws = richWorkspace();
  const gates = { ...FAILING_GATES, errors: ['contracts gate could not be run: <boom>', 'second problem'] };
  return verdictText(ws, gates, buildWorklist(ws, gates), { done: 7 });
}

const quietGates = (extra) => ({ validate: { ok: true, errors: [], warnings: [] }, contracts: { ok: true, errors: [], warnings: [] }, errors: [], ...extra });

export function verdictBody(extra) {
  const gates = quietGates(extra);
  return secVerdict(mealkit(), gates, buildWorklist(mealkit(), gates), STATUS_ALL).body;
}

const oneEach = [item('decision', 'decompose'), item('stale', 'understand'), item('warning', null)];
const pluralKinds = [item('decision', 'connect'), item('decision', 'define'), item('blocking', 'code'), item('blocking', 'code'), item('error', 'code'), item('error', null), item('stale', 'code'), item('stale', 'define'), item('note', 'code'), item('guess', 'code')];
const oneKindTwoItems = [item('blocking', 'code'), item('blocking', 'define')];

export const PAGE_CASES = {
  'worklist-mealkit-passing': () => worklistText(mealkit(), PASSING_GATES),
  'worklist-mealkit-failing': () => worklistText(mealkit(), FAILING_GATES),
  'worklist-rich': () => worklistText(richWorkspace(), FAILING_GATES),
  'worklist-empty': () => worklistText(bare(), {}),
  'verdict-not-run': () => verdictText(bare(), { validate: null, contracts: null, errors: [] }, [], { done: 0 }),
  'verdict-passing': () => verdictText(mealkit(), PASSING_GATES, buildWorklist(mealkit(), PASSING_GATES), STATUS_ALL),
  'verdict-failing': failingVerdict,
  'verdict-one-each': () => verdictText(stepsOnly(singleSteps), { validate: { ok: true, warnings: [['x', 'w']] }, contracts: null }, oneEach, { done: 1 }),
  'verdict-plural': () => verdictText(mealkit(), { validate: { errors: ['e1'], warnings: ['w1', 'w2'] }, contracts: { ok: false, errors: ['e2'] } }, pluralKinds, { done: 9 }),
  'verdict-one-kind': () => verdictText(mealkit(), { validate: { ok: false, errors: ['only'] } }, oneKindTwoItems, { done: 10 }),
  'verdict-contracts-fail': () => verdictText(mealkit(), { validate: { ok: true }, contracts: { ok: false, warnings: ['w'] } }, [item('note', 'code')], { done: 10 }),
};
