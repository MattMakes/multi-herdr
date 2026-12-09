import { STEPS, FOLDER, STEP_NO } from "../../workspace.mjs";
import { decisionRows, slug } from "../explorers/index.mjs";

export const ORDER = [
  ["decision", "Not yet decided", "A call the chain argued but did not make. Every step after it is built on one of the options."],
  ["blocking", "Stops the work", "Somebody has to answer this before the work downstream can be trusted."],
  ["error", "A gate says this is broken", "An automatic check failed. This is not an opinion."],
  ["guess", "A guess nobody checked", "The chain made this up because nothing upstream said. Low confidence."],
  ["stale", "Written before something upstream changed", "This step may describe a design that has since moved."],
  ["note", "Check this was heard", "One step left a note for another. The other never names it."],
  ["warning", "A gate is uneasy", "Not broken, but worth a look."],
];
export const SEVERITY = Object.fromEntries(ORDER.map(([k], i) => [k, i]));
export const KIND_LABEL = Object.fromEntries(ORDER.map(([k, l]) => [k, l]));
export const KIND_WHY = Object.fromEntries(ORDER.map(([k, , w]) => [k, w]));

export const COSTLY = /\b(money|currency|price|pay|payment|charge|billing|invoice|refund|identity|identit|auth|permission|access|tenant|owner|legal|regulat|complian|retention|audit|privacy|gdpr|pii|language|framework|runtime|datastore|database)\w*/i;

const isDict = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
const asList = (v) => (Array.isArray(v) ? v : []);
const escapeRe = (s) => String(s).replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

export function noteTrace(sourceStep, noteId, targetDoc) {
  if (!targetDoc) return true;
  const pat = new RegExp(`\\b${escapeRe(sourceStep)}(?:'s)?\\s+${escapeRe(noteId)}\\b`, "i");
  return pat.test(JSON.stringify(targetDoc));
}

function artifactAnchor(index, step, collection, id) {
  if (!index || id === undefined || id === null) return null;
  const entry = index.get(`${step}:${collection}:${id}`);
  return entry ? slug(entry.key) : null;
}

const BALANCE_GATES = [["balance", "ddd balance check"], ["balanceFinal", "ddd balance final"]];
const GATE_SEVERITIES = [["errors", "error"], ["warnings", "warning"]];

function balanceMessages(gates) {
  return new Set(BALANCE_GATES.flatMap(([key]) => GATE_SEVERITIES.flatMap(([sev]) => asList((gates[key] || {})[sev]).map(String))));
}

function balanceGateItems(gates) {
  return BALANCE_GATES.flatMap(([key, source]) => GATE_SEVERITIES.flatMap(([sev, kind]) =>
    asList((gates[key] || {})[sev]).map((msg) => [kind, "balance", String(msg), "", source, { anchor: "balance" }])));
}

function makeItem(kind, step, title, detail, source, extra = {}) {
  return { kind, step, title: String(title || "").trim(), detail: String(detail || "").trim(), source, extra };
}

const artifactSource = (step, collection, id) => `${FOLDER[step]}/${step}.json  ${collection}[${id}]`;
const optionLabel = (o) => `${o.id}: ${o.summary}`;
const plural = (n) => (n === 1 ? "" : "s");

function optionsDetail(options) {
  const labels = options.map(optionLabel).filter(Boolean);
  return labels.length ? `${options.length} option${plural(options.length)} on the table: ${labels.join(" / ")}` : "No options recorded.";
}

function decisionItem(row) {
  const extra = { anchor: row.anchor, id: row.id, blocking: row.blocking, kind: row.kind, madeBy: row.madeBy };
  return makeItem("decision", row.step, row.question || `Decision ${row.id}`, optionsDetail(row.options), artifactSource(row.step, "decisions", row.id), extra);
}

const isOpen = (row) => row.open;

function decisionItems(workspace) {
  return decisionRows(workspace).filter(isOpen).map(decisionItem);
}

const stepRecords = (steps, key) => (step) => (isDict(steps[step]) ? asList(steps[step][key]).map((record) => [step, record]) : []);

function recordsOf(steps, key) {
  return STEPS.flatMap(stepRecords(steps, key));
}

const isBlocking = ([, q]) => isDict(q) && q.blocking;

const blockingItem = (index) => ([step, q]) => makeItem("blocking", step, q.text, "", artifactSource(step, "open_questions", q.id),
  { owner: q.owner, anchor: artifactAnchor(index, step, "open_questions", q.id), id: q.id });

function blockingItems(steps, index) {
  return recordsOf(steps, "open_questions").filter(isBlocking).map(blockingItem(index));
}

function gateEntry(row) {
  return Array.isArray(row) && row.length === 2 ? row : ["chain", String(row)];
}

function validateKind(kind, msg) {
  return kind === "warning" && String(msg).startsWith("stale:") ? "stale" : kind;
}

function validateItem(kind, [step, msg]) {
  const known = STEPS.includes(step);
  return makeItem(validateKind(kind, msg), known ? step : null, String(msg), "", "ddd validate", { gateStep: step, anchor: known ? `step-${step}` : null });
}

const notBalanceRepeat = (seen) => ([step, msg]) => !(step === "balance" && seen.has(String(msg)));

const validateItemsOf = (validate, seen) => ([sev, kind]) =>
  asList(validate[sev]).map(gateEntry).filter(notBalanceRepeat(seen)).map(validateItem.bind(null, kind));

function validateItems(gates) {
  return GATE_SEVERITIES.flatMap(validateItemsOf(gates.validate || {}, balanceMessages(gates)));
}

const contractItem = (kind) => (msg) => makeItem(kind, "contracts", String(msg), "", "ddd contracts check", { anchor: "contracts" });
const contractItemsOf = (contracts) => ([sev, kind]) => asList(contracts[sev]).map(contractItem(kind));

function contractItems(gates) {
  return GATE_SEVERITIES.flatMap(contractItemsOf(gates.contracts || {}));
}

const spreadItem = (args) => makeItem(...args);

const isLowGuess = ([, a]) => isDict(a) && a.confidence === "low";

const UNCHECKED_GUESS = "Overturn it here if it is wrong; every later step assumed it.";
const guessDetail = (hit) => (hit ? `This one touches ${hit[0].toLowerCase()}, which is the expensive kind to get wrong.` : UNCHECKED_GUESS);

function guessFields(index, step, a, hit) {
  return makeItem("guess", step, a.text, guessDetail(hit), artifactSource(step, "assumptions", a.id),
    { costly: !!hit, anchor: artifactAnchor(index, step, "assumptions", a.id), id: a.id });
}

const guessItem = (index) => ([step, a]) => guessFields(index, step, a, COSTLY.exec(String(a.text || "")));

function guessItems(steps, index) {
  return recordsOf(steps, "assumptions").filter(isLowGuess).map(guessItem(index));
}

const isNote = ([, n]) => isDict(n);
const noteTargets = ([step, n]) => asList(n.for).map((target) => [step, n, target]);
const isUntraced = (steps) => ([step, n, target]) => steps[target] && !noteTrace(step, String(n.id || ""), steps[target]);

const noteItem = (index) => ([step, n, target]) => makeItem("note", target,
  `Step ${STEP_NO[step]} (${step}) left a note for step ${STEP_NO[target]} (${target}), which never names it.`,
  n.text, artifactSource(step, "notes_for_downstream", n.id),
  { from: step, to: target, anchor: artifactAnchor(index, step, "notes_for_downstream", n.id), id: n.id });

function noteItems(steps, index) {
  return recordsOf(steps, "notes_for_downstream").filter(isNote).flatMap(noteTargets).filter(isUntraced(steps)).map(noteItem(index));
}

const severityRank = (item) => SEVERITY[item.kind] ?? 9;
const costRank = (item) => (item.extra.costly ? 0 : 1);
const stepRank = (item) => STEP_NO[item.step] || 0;

function compareItems(x, y) {
  return severityRank(x) - severityRank(y) || costRank(x) - costRank(y) || stepRank(x) - stepRank(y);
}

export function buildWorklist(workspace, gates) {
  const { steps, index } = workspace;
  const items = [
    ...decisionItems(workspace),
    ...blockingItems(steps, index),
    ...validateItems(gates),
    ...contractItems(gates),
    ...balanceGateItems(gates).map(spreadItem),
    ...guessItems(steps, index),
    ...noteItems(steps, index),
  ];
  return items.sort(compareItems);
}
