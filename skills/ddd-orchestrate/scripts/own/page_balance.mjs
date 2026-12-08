import { esc } from "../lib/render/explorers/index.mjs";
import { section, table, chip, ul } from "../lib/render/explorers/html.mjs";
import { balanceDelta } from "./balance.mjs";

const HEADERS = ["Integration", "Strength", "Distance", "Volatility", "Verdict", "Score", "Evidence", "Remedy/Owner"];
const DELTA_HEADERS = ["Integration", "Change", "Run 1", "Run 2"];
const VERDICT_CHIP = { balanced: "ok", "low-cohesion": "warn", unbalanced: "hot" };

const isDict = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
const asList = (v) => (Array.isArray(v) ? v : []);
const byScore = (a, b) => (b.score ?? 0) - (a.score ?? 0);

const remedyHtml = (r) => `${esc(r.action)} &rarr; ${esc(r.owner_step)}<br><small>note ${esc(r.note_id)} &middot; decision ${esc(r.decision_id)}</small><br>${esc(r.summary)}`;
const noteHtml = (i) => (i.note_id ? `warning note ${esc(i.note_id)}` : "&mdash;");
const remedyCell = (i) => (isDict(i.remedy) ? remedyHtml(i.remedy) : noteHtml(i));
const partiesCell = (i) => `<b>${esc(i.id)}</b><br>${esc(i.upstream)} &rarr; ${esc(i.downstream)}<br><small>${esc(i.pattern)} &middot; ${esc(i.mechanism)}</small>`;
const strengthCell = (i) => `${esc(i.strength)} (${esc(i.strength_score)})${i.strength_confirmed ? "" : ` ${chip("unconfirmed", "warn")}`}`;
const distanceCell = (i) => `${esc(i.distance)} (${esc(i.distance_score)}) &middot; ${i.distance_high ? "high" : "low"}`;
const evidenceCell = (i) => ul([i.strength_evidence, i.distance_evidence, i.volatility_evidence].map(esc));

function integrationCells(i) {
  return [
    partiesCell(i),
    strengthCell(i),
    distanceCell(i),
    `${esc(i.volatility)} (${esc(i.volatility_score)})`,
    chip(i.verdict, VERDICT_CHIP[i.verdict] ?? ""),
    `<b>${esc(i.score)}</b>`,
    evidenceCell(i),
    remedyCell(i),
  ];
}

function integrationRow(i) {
  const attrs = { "data-balance-row": i.id, "data-search-row": `${i.id} ${i.upstream} ${i.downstream} ${i.verdict}` };
  return { attrs, cells: integrationCells(i) };
}

const rating = (i) => (i ? `${esc(i.verdict)} &middot; ${esc(i.score)}` : "&mdash;");

function deltaRow(d) {
  return { attrs: { "data-delta-row": d.id, "data-change": d.change }, cells: [esc(d.id), esc(d.change), rating(d.before), rating(d.after)] };
}

function run2Badge(final) {
  const status = final.errors.length ? "fail" : "pass";
  const counts = `${final.errors.length} error(s), ${final.warnings.length} warning(s)`;
  return `<p class="x-lede" data-run2-status="${status}">Run 2 verification ${chip(status.toUpperCase(), status === "pass" ? "ok" : "hot")} ${counts}</p>`;
}

const deltaTable = (run1, final) => (final.doc ? table(DELTA_HEADERS, balanceDelta(run1, final.doc).map(deltaRow), "balance-delta") : "");

function run2Report(run1, final) {
  const problems = ul([...final.errors, ...final.warnings].map(esc));
  return `<h3>Run 2 verification</h3>${run2Badge(final)}${problems}${deltaTable(run1, final)}`;
}

const run2Html = (run1, final) => (final ? run2Report(run1, final) : "");
const EMPTY_BODY = `<p class="x-empty">Nothing here yet: step 7 (balance) rates every integration once it runs.</p>`;
const emptySection = () => section({ id: "balance", title: "Coupling Balance", body: EMPTY_BODY, count: 0, empty: true });

function balanceLede(doc) {
  return `Every integration rated by strength, distance and volatility, highest score first. ` +
    `Distance is high from ${esc(doc.distance_threshold)} with ${esc(doc.deployable_count)} deployable(s).`;
}

function balanceSection(doc, balanceFinal) {
  const rows = [...asList(doc.integrations)].filter(isDict).sort(byScore).map(integrationRow);
  const body = table(HEADERS, rows, "balance-table") + run2Html(doc, balanceFinal);
  return section({ id: "balance", title: "Coupling Balance", lede: balanceLede(doc), body, count: rows.length });
}

export function secBalance(ws, gates) {
  const doc = ws.steps.balance;
  return isDict(doc) ? balanceSection(doc, gates.balanceFinal) : emptySection();
}
