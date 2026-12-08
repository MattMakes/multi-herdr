import { esc, chip, fold, table, section, STEPS, home, entryFor, confidenceKind, isDict, asList } from "./html.mjs";

function idCell(index, step, collection, id) {
  const e = entryFor(index, step, collection, id);
  return e ? `<a class="x-id" href="#${esc(home.artifact(e))}">${esc(id)}</a>` : `<code class="x-id">${esc(id)}</code>`;
}

function searchAttrs(step, r) {
  const text = `${step} ${r.id} ${r.text || ""}`;
  return { "data-search-row": text, "data-search-text": text };
}

const assumptionRow = (index, s) => (a) => ({
  attrs: searchAttrs(s, a),
  cells: [esc(s), idCell(index, s, "assumptions", a.id), chip(a.confidence || "?", confidenceKind(a.confidence)), esc(a.text || "")],
});

const urgencyChip = (q) => (q.blocking ? chip("stops work", "hot") : chip("can wait"));

const questionRow = (index, s) => (q) => ({
  attrs: { ...searchAttrs(s, q), "data-blocking": q.blocking ? "true" : "false" },
  cells: [esc(s), idCell(index, s, "open_questions", q.id), urgencyChip(q), esc(q.owner || ""), esc(q.text || "")],
});

const stepRows = (steps, index, key, toRow) => (s) => (isDict(steps[s]) ? asList(steps[s][key]).filter(isDict).map(toRow(index, s)) : []);
const rowsOf = (workspace, key, toRow) => STEPS.flatMap(stepRows(workspace.steps, workspace.index, key, toRow));
const isBlockingRow = (r) => r.attrs["data-blocking"] === "true";
const blockingFirst = (x, y) => isBlockingRow(y) - isBlockingRow(x);
const listOrNone = (rows, header, none) => (rows.length ? table(header, rows) : `<p class="x-muted">${none}</p>`);

function everythingBody(rowsA, rowsQ) {
  const guesses = fold({ title: "Every guess", count: rowsA.length, kind: "all-assumptions", open: false, body: listOrNone(rowsA, ["Step", "id", "Sure?", "The guess"], "No assumptions recorded.") });
  const questions = fold({ title: "Every open question", count: rowsQ.length, kind: "all-questions", open: rowsQ.length > 0, body: listOrNone(rowsQ, ["Step", "id", "Urgency", "Answer", "The question"], "No open questions recorded.") });
  return guesses + questions;
}

const NOTHING_YET = `<p class="x-empty">Nothing here yet: step 1 (understand) writes the first assumptions and open questions.</p>`;
const pick = (n, one, many) => (n === 1 ? one : many);
const everythingLede = (nA, nQ, nSteps) => `${nA} guess${pick(nA, "", "es")} and ${nQ} open question${pick(nQ, "", "s")} across ${nSteps} step${pick(nSteps, "", "s")}.`;

export function section_(workspace, gates, opts = {}) {
  const rowsA = rowsOf(workspace, "assumptions", assumptionRow);
  const rowsQ = rowsOf(workspace, "open_questions", questionRow).sort(blockingFirst);
  const nSteps = Object.keys(workspace.steps).length;
  return section({
    id: "everything",
    title: "Everything the run guessed or asked",
    lede: everythingLede(rowsA.length, rowsQ.length, nSteps),
    body: nSteps > 0 ? everythingBody(rowsA, rowsQ) : NOTHING_YET, count: rowsA.length + rowsQ.length, empty: !(nSteps > 0),
  });
}
export { section_ as section };
