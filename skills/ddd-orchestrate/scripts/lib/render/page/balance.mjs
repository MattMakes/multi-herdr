import { esc } from "../explorers/index.mjs";
import { section, table, chip, ul } from "../explorers/html.mjs";
import { balanceDelta } from "../../balance.mjs";

const HEADERS = ["Integration", "Strength", "Distance", "Volatility", "Verdict", "Score", "Evidence", "Remedy/Owner"];
const DELTA_HEADERS = ["Integration", "Change", "Run 1", "Run 2"];
const VERDICT_CHIP = { balanced: "ok", "low-cohesion": "warn", unbalanced: "hot" };

const isDict = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
const asList = (v) => (Array.isArray(v) ? v : []);
const byScore = (a, b) => (b.score ?? 0) - (a.score ?? 0);

function remedyCell(i) {
  if (isDict(i.remedy)) {
    const r = i.remedy;
    return `${esc(r.action)} &rarr; ${esc(r.owner_step)}<br><small>note ${esc(r.note_id)} &middot; decision ${esc(r.decision_id)}</small><br>${esc(r.summary)}`;
  }
  return i.note_id ? `warning note ${esc(i.note_id)}` : "&mdash;";
}

function integrationRow(i) {
  return {
    attrs: { "data-balance-row": i.id, "data-search-row": `${i.id} ${i.upstream} ${i.downstream} ${i.verdict}` },
    cells: [
      `<b>${esc(i.id)}</b><br>${esc(i.upstream)} &rarr; ${esc(i.downstream)}<br><small>${esc(i.pattern)} &middot; ${esc(i.mechanism)}</small>`,
      `${esc(i.strength)} (${esc(i.strength_score)})${i.strength_confirmed ? "" : ` ${chip("unconfirmed", "warn")}`}`,
      `${esc(i.distance)} (${esc(i.distance_score)}) &middot; ${i.distance_high ? "high" : "low"}`,
      `${esc(i.volatility)} (${esc(i.volatility_score)})`,
      chip(i.verdict, VERDICT_CHIP[i.verdict] ?? ""),
      `<b>${esc(i.score)}</b>`,
      ul([i.strength_evidence, i.distance_evidence, i.volatility_evidence].map(esc)),
      remedyCell(i),
    ],
  };
}

const rating = (i) => (i ? `${esc(i.verdict)} &middot; ${esc(i.score)}` : "&mdash;");

function deltaRow(d) {
  return { attrs: { "data-delta-row": d.id, "data-change": d.change }, cells: [esc(d.id), esc(d.change), rating(d.before), rating(d.after)] };
}

function run2Html(run1, final) {
  if (!final) return "";
  const status = final.errors.length ? "fail" : "pass";
  const badge = `<p class="x-lede" data-run2-status="${status}">Run 2 verification ${chip(status.toUpperCase(), status === "pass" ? "ok" : "hot")} ` +
    `${final.errors.length} error(s), ${final.warnings.length} warning(s)</p>`;
  const problems = ul([...final.errors, ...final.warnings].map(esc));
  const delta = final.doc ? table(DELTA_HEADERS, balanceDelta(run1, final.doc).map(deltaRow), "balance-delta") : "";
  return `<h3>Run 2 verification</h3>${badge}${problems}${delta}`;
}

export function secBalance(ws, gates) {
  const doc = ws.steps.balance;
  if (!isDict(doc)) {
    return section({ id: "balance", title: "Coupling Balance", body: `<p class="x-empty">Nothing here yet: step 7 (balance) rates every integration once it runs.</p>`, count: 0, empty: true });
  }
  const rows = [...asList(doc.integrations)].filter(isDict).sort(byScore).map(integrationRow);
  const lede = `Every integration rated by strength, distance and volatility, highest score first. ` +
    `Distance is high from ${esc(doc.distance_threshold)} with ${esc(doc.deployable_count)} deployable(s).`;
  return section({
    id: "balance",
    title: "Coupling Balance",
    lede,
    body: table(HEADERS, rows, "balance-table") + run2Html(doc, gates.balanceFinal),
    count: rows.length,
  });
}
