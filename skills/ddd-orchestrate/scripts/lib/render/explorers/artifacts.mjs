import { resolveId } from "../../workspace.mjs";
import {
  esc, slug, chip, fold, row, dl, ul, h, table, section, toolbar, STEPS, STEP_NO, FOLDER,
  idLink, homeOf, home, containerOf, stepStatus, confidenceKind, isDict, asList,
} from "./html.mjs";
import { relHref } from "./domain.mjs";

export const KNOWN_ENVELOPE = ["schema_version", "step", "produced_by", "produced_at", "mode", "depth", "inputs",
  "assumptions", "open_questions", "notes_for_downstream", "deprecated", "plain_words", "coined_terms"];

const FILE_KEYS = /(_path|^schema$|^example$|^glossary$|^diagram$)$/;

const STEP_BLURB = {
  understand: "why the system exists, for whom, and how big it should be",
  discover: "the event storm: what happens, in order",
  decompose: "where the lines go: subdomains, contexts, the context map",
  strategize: "where the effort goes: core, supporting, generic; build or buy",
  connect: "how the contexts talk: flows, messages, integration patterns",
  organise: "who owns what and how many things get deployed",
  define: "one canvas per context: purpose, rules, collaborators, words",
  code: "aggregates, ports and adapters; the build order",
  contracts: "the exact shape of every message that crosses a line",
};

export function section_(workspace, gates, opts = {}) {
  const { steps, index } = workspace;
  const ids = opts.ids;
  const claim = (want) => (ids ? ids.claim(want) : slug(want));
  const byPath = new Map();
  for (const [key, entry] of index) if (key === entry.key) byPath.set(`${entry.step}|${entry.path}`, entry);
  const ctx = { workspace, index, byPath, claim };
  const present = STEPS.filter((s) => steps[s]);
  const body = STEPS.map((s) => stepNode(s, ctx)).join("");
  return section({
    id: "artifacts",
    title: "Every artifact, key by key",
    lede: `${present.length} of ${STEPS.length} steps have written their JSON. Each is shown whole: the envelope first, then everything the step recorded. Any id is a link; under it, every place that names it.`,
    body,
    count: present.length,
    toolbar: toolbar("artifacts"),
    empty: present.length === 0,
  });
}
export { section_ as section };

const STATUS_KIND = { done: "ok", stale: "hot" };
const statusKind = (status) => STATUS_KIND[status] || "warn";
const stepHead = (step, status) => `<span class="x-sn">${STEP_NO[step]}</span><b>${esc(step)}</b>${chip(status, statusKind(status))}<span class="x-sub">${esc(STEP_BLURB[step] || "")}</span>`;
const stepFile = (step) => `${FOLDER[step]}/${step}.json`;
const forStep = (step) => (p) => p.step === step;

function missingWhy(workspace, step) {
  const problem = workspace.problems.find(forStep(step));
  return problem ? `${stepFile(step)} does not parse: ${problem.error}` : `${stepFile(step)} has not been written`;
}

function missingStep(s) {
  const html = `${s.head}<p class="x-empty">${esc(missingWhy(s.workspace, s.step))}.</p>`;
  return row({ id: s.id, kind: "step", dataId: s.step, cls: "x-step x-step-missing", search: `${s.step} ${s.status}`, html });
}

const mutedIf = (v) => (v ? ` <span class="x-muted">${esc(v)}</span>` : "");
const modeChip = (doc) => (doc.mode ? ` ${chip(doc.mode)}` : "");
const depthChip = (doc) => (doc.depth ? chip(doc.depth) : "");
const versionChip = (doc) => (doc.schema_version !== undefined ? chip(`schema v${doc.schema_version}`, "mono") : "");
const producedCell = (doc) => `${esc(doc.produced_by || "")}${mutedIf(doc.produced_at)}${modeChip(doc)}${depthChip(doc)}${versionChip(doc)}`;
const inputLink = (workspace) => (p) => fileLink(p, workspace);
const producedPart = (s) => [dl([["Produced", producedCell(s.doc)], ["Read", asList(s.doc.inputs).map(inputLink(s.workspace)).join(", ")]], "x-dl-inline")];

const PW_KEYS = ["what", "decided", "assumed", "riskiest"];
const pwCell = (k, html) => `<div class="x-pw"><span class="x-pwk">${esc(k)}</span><span class="x-pwv">${html}</span></div>`;
const hasWord = (pw) => (k) => pw[k];
const wordCell = (pw) => (k) => pwCell(k, esc(pw[k]));
const isPwExtra = (k) => !PW_KEYS.includes(k);
const pwExtra = (s, pw) => (k) => pwCell(k, renderValue(pw[k], s.step, `${s.step}.plain_words.${k}`, s.ctx, 1));

function pwGrid(s, pw) {
  const rows = PW_KEYS.filter(hasWord(pw)).map(wordCell(pw));
  return `<div class="x-pwgrid">${rows.join("")}${Object.keys(pw).filter(isPwExtra).map(pwExtra(s, pw)).join("")}</div>`;
}

const plainWordsPart = (s) => (isDict(s.doc.plain_words) ? [pwGrid(s, s.doc.plain_words)] : []);

const ENVELOPE = [
  ["assumptions", "Assumptions"],
  ["open_questions", "Open questions"],
  ["notes_for_downstream", "Notes for later steps"],
  ["deprecated", "Deprecated"],
  ["coined_terms", "Coined terms"],
];

const isBlockingQuestion = (q) => isDict(q) && q.blocking;
const envelopeBody = (s, key, list) => (list.length ? renderValue(s.doc[key], s.step, `${s.step}.${key}`, s.ctx, 0) : `<p class="x-muted">none</p>`);

function envelopeFold(s, key, label) {
  const list = asList(s.doc[key]);
  const open = key === "open_questions" && list.some(isBlockingQuestion);
  return fold({ title: esc(label), count: list.length, kind: `envelope-${key}`, open, body: envelopeBody(s, key, list) });
}

const isPresent = (doc) => ([key]) => doc[key] !== undefined;
const envelopeFor = (s) => ([key, label]) => envelopeFold(s, key, label);
const envelopePart = (s) => ENVELOPE.filter(isPresent(s.doc)).map(envelopeFor(s));

const isOwnKey = (k) => !KNOWN_ENVELOPE.includes(k);
const ownKeys = (doc) => Object.keys(doc).filter(isOwnKey);
const dictSize = (v) => (isDict(v) ? Object.keys(v).length : undefined);
const sizeOf = (v) => (Array.isArray(v) ? v.length : dictSize(v));
const listOfRecords = (v) => Array.isArray(v) && v.length && isDict(v[0]);
const collectionSub = (v) => (listOfRecords(v) ? "" : typeLabel(v));

const ownKeyFold = (s) => (k) => fold({
  title: `<code class="x-key">${esc(k)}</code>`, count: sizeOf(s.doc[k]), kind: "collection", dataId: k, open: false,
  sub: collectionSub(s.doc[k]),
  body: renderValue(s.doc[k], s.step, `${s.step}.${k}`, s.ctx, 0),
});

const ownKeysPart = (s) => ownKeys(s.doc).map(ownKeyFold(s));

function stepCounts(doc) {
  const counts = [`${asList(doc.assumptions).length} guesses`, `${asList(doc.open_questions).length} open questions`];
  return [...counts, `${asList(doc.notes_for_downstream).length} notes forward`, `${ownKeys(doc).length} own keys`].join(" · ");
}

const countsLine = (step, doc) => `<p class="x-counts">${esc(stepCounts(doc))} · <a class="x-file" href="${esc(stepFile(step))}">${esc(stepFile(step))}</a></p>`;
const STEP_PARTS = [producedPart, plainWordsPart, envelopePart, ownKeysPart];
const partOf = (s) => (part) => part(s);

function writtenStep(s) {
  const body = STEP_PARTS.flatMap(partOf(s)).join("");
  return fold({ id: s.id, kind: "step", dataId: s.step, open: true, cls: "x-step", title: s.head, search: `${s.step} ${s.status}`, body: `${countsLine(s.step, s.doc)}${body}` });
}

function stepNode(step, ctx) {
  const { workspace } = ctx;
  const status = stepStatus(workspace, step);
  const s = { step, ctx, workspace, status, doc: workspace.steps[step], id: ctx.claim(`art-${step}`), head: stepHead(step, status) };
  return s.doc ? writtenStep(s) : missingStep(s);
}

function typeLabel(v) {
  if (v === null) return "null";
  if (Array.isArray(v)) return v.length ? (typeof v[0] === "string" ? "list of ids or words" : "list") : "empty list";
  if (isDict(v)) return "record";
  return typeof v;
}

export function renderValue(v, step, p, ctx, depth) {
  if (v === null || v === undefined) return `<span class="x-muted">null</span>`;
  if (Array.isArray(v)) {
    if (!v.length) return `<span class="x-muted">empty</span>`;
    if (v.every((x) => typeof x === "string" || typeof x === "number" || typeof x === "boolean")) {
      return `<span class="x-inline-list">${v.map((x, i) => scalar(x, step, `${p}[${i}]`, ctx, "")).join(" ")}</span>`;
    }
    return v.map((item, i) => (isDict(item) ? itemNode(item, step, `${p}[${i}]`, ctx, depth) : `<div class="x-row">${renderValue(item, step, `${p}[${i}]`, ctx, depth + 1)}</div>`)).join("");
  }
  if (isDict(v)) {
    const keys = Object.keys(v);
    if (!keys.length) return `<span class="x-muted">empty</span>`;
    return dl(keys.map((k) => [k, renderValue(v[k], step, `${p}.${k}`, ctx, depth + 1)]), "x-dl-generic");
  }
  return scalar(v, step, p, ctx, p.split(/[.[]/).pop());
}

function scalar(v, step, p, ctx, key) {
  if (typeof v === "string") {
    if (FILE_KEYS.test(String(key)) && /[\/.]/.test(v)) return fileLink(v, ctx.workspace);
    if (v.includes("\n")) return `<pre class="x-pre">${esc(v)}</pre>`;
    const entry = resolveId(ctx.index, v, step);
    if (entry) return `<a class="x-id" href="#${esc(homeOf(entry, ctx.index))}">${esc(v)}</a>`;
    if (v.length > 140) return `<span class="x-text">${esc(v)}</span>`;
    return esc(v);
  }
  if (typeof v === "boolean") return chip(v ? "yes" : "no", v ? "ok" : "");
  return `<code>${esc(String(v))}</code>`;
}

function itemNode(item, step, p, ctx, depth) {
  const { index, byPath, claim } = ctx;
  const entry = byPath.get(`${step}|${p}`) || null;
  const idKey = entry ? entry.idKey : isDict(item) && typeof item.id === "string" ? "id" : null;
  const idVal = idKey ? String(item[idKey]) : null;
  const titleKey = ["name", "question", "text", "statement", "summary", "description", "term", "reason", "attribute", "invariant"].find((k) => typeof item[k] === "string" && item[k]);
  const titleText = titleKey ? String(item[titleKey]) : "";
  const short = titleText.length > 110 ? `${titleText.slice(0, 109)}…` : titleText;
  const chips = [
    item.confidence ? chip(item.confidence, confidenceKind(item.confidence)) : "",
    item.blocking === true ? chip("blocks the work", "hot") : item.blocking === false ? chip("can wait") : "",
    item.owner ? chip(`answer: ${item.owner}`) : "",
    Array.isArray(item.for) ? item.for.map((f) => chip(`for ${f}`, "note")).join("") : "",
    typeof item.kind === "string" ? chip(item.kind) : "",
    item.pivotal === true ? chip("pivotal", "core") : "",
    item.severity ? chip(item.severity, item.severity === "high" ? "hot" : "warn") : "",
  ].filter(Boolean).join("");
  const skip = new Set([idKey, titleKey].filter(Boolean));
  const body = [];
  if (titleText && titleText !== short) body.push(`<p class="x-text">${esc(titleText)}</p>`);
  const restKeys = Object.keys(item).filter((k) => !skip.has(k));
  if (restKeys.length) body.push(dl(restKeys.map((k) => [k, renderValue(item[k], step, `${p}.${k}`, ctx, depth + 1)]), "x-dl-generic"));
  if (entry) body.push(referencedBy(entry, ctx));
  const id = entry ? claim(home.artifact(entry)) : undefined;
  const title = `${idVal ? `<code class="x-id x-id-strong">${esc(idVal)}</code> ` : ""}${short ? `<span class="x-item-title">${esc(short)}</span>` : ""}${chips}`;
  return fold({
    id, kind: "item", dataId: idVal, cls: "x-item", open: false,
    title, search: `${idVal || ""} ${titleText}`,
    body: body.join("") || `<span class="x-muted">empty</span>`,
  });
}

export function referencedBy(entry, ctx) {
  const { index } = ctx;
  const refs = entry.referencedBy || [];
  const also = (entry.also || []).map((k) => index.get(k)).filter(Boolean);
  if (!refs.length && !also.length) return `<p class="x-refs x-muted" data-refs="0">Referenced nowhere else.</p>`;
  const links = [];
  const seen = new Set();
  for (const r of refs) {
    const owner = containerOf(index, r.step, r.path);
    const anchor = owner ? home.artifact(owner) : `art-${r.step}`;
    const label = owner ? `${r.step} › ${owner.collection} ${owner.id}` : `${r.step} › ${r.path.slice(r.step.length + 1)}`;
    const k = `${anchor}|${label}`;
    if (seen.has(k)) continue;
    seen.add(k);
    links.push(`<a href="#${esc(anchor)}" title="${esc(r.path)}" data-ref-path="${esc(r.path)}">${esc(label)}</a>`);
  }
  const alsoHtml = also.length ? `<span class="x-also">same id in ${also.map((e) => `<a href="#${esc(home.artifact(e))}">${esc(e.step)} ${esc(e.collection)}</a>`).join(", ")}</span>` : "";
  return `<p class="x-refs" data-refs="${refs.length}"><span class="x-used-k">referenced by</span> ${links.join(", ") || `<span class="x-muted">nothing</span>`}${alsoHtml ? ` · ${alsoHtml}` : ""}</p>`;
}

function fileLink(p, workspace) {
  return `<a class="x-file" href="${esc(relHref(p, workspace))}">${esc(p)}</a>`;
}
