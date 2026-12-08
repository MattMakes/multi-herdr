import { STEPS, STEP_NO, FOLDER, resolveId, usesOf } from "../../workspace.mjs";

export { STEPS, STEP_NO, FOLDER };

const ESC = { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" };

export function esc(value) {
  if (value === null || value === undefined) return "";
  return String(value).replace(/[&<>"']/g, (c) => ESC[c]);
}

export function attrs(map) {
  let out = "";
  for (const [k, v] of Object.entries(map || {})) {
    if (v === null || v === undefined || v === false) continue;
    out += v === true ? ` ${k}` : ` ${k}="${esc(v)}"`;
  }
  return out;
}

export function slug(value) {
  const s = String(value ?? "").replace(/[^A-Za-z0-9_.-]+/g, "-").replace(/^-+|-+$/g, "").replace(/-{2,}/g, "-");
  return s || "x";
}

export class IdRegistry {
  constructor() { this.used = new Set(); }
  claim(wanted) {
    let id = slug(wanted);
    if (/^[0-9]/.test(id)) id = `x-${id}`;
    let n = 2;
    let out = id;
    while (this.used.has(out)) out = `${id}-${n++}`;
    this.used.add(out);
    return out;
  }
  has(id) { return this.used.has(id); }
}

export const home = {
  context: (id) => `ctx-${slug(id)}`,
  aggregate: (id) => `agg-${slug(id)}`,
  message: (id) => `msg-${slug(id)}`,
  deployable: (id) => `dep-${slug(id)}`,
  team: (id) => `team-${slug(id)}`,
  artifact: (entry) => slug(entry.key),
  decision: (entry, index) => (index && index.get(entry.id) === entry ? slug(entry.id) : `${entry.step}-${slug(entry.id)}`),
};

export function homeOf(entry, index) {
  if (!entry) return null;
  const c = `${entry.step}.${entry.collection}`;
  if (c === "decompose.bounded_contexts" || c === "define.canvases" || c === "code.contexts") return home.context(entry.id);
  if (c === "code.contexts.aggregates") return home.aggregate(entry.id);
  if (c === "connect.messages" || c === "contracts.entries") return home.message(entry.id);
  if (c === "organise.deployables") return home.deployable(entry.id);
  if (c === "organise.teams") return home.team(entry.id);
  if (entry.collection === "decisions") return home.decision(entry, index);
  return home.artifact(entry);
}

export function idLink(index, value, step, { cls = "x-id", text } = {}) {
  const entry = index && typeof value === "string" ? resolveId(index, value, step) : null;
  if (!entry) return `<code class="${cls}">${esc(text ?? value)}</code>`;
  return `<a class="${cls}" href="#${esc(homeOf(entry, index))}">${esc(text ?? value)}</a>`;
}

export function usedIn(index, id, { limit = 12 } = {}) {
  const refs = index ? usesOf(index, id) : [];
  if (!refs.length) return "";
  const links = [];
  const seen = new Set();
  for (const r of refs) {
    const owner = containerOf(index, r.step, r.path);
    const anchor = owner ? home.artifact(owner) : slug(r.step);
    const label = owner ? `${r.step} ${owner.collection.split(".").pop()} ${owner.id}` : r.step;
    const key = `${anchor}|${label}`;
    if (seen.has(key)) continue;
    seen.add(key);
    links.push(`<a href="#${esc(anchor)}" title="${esc(r.path)}">${esc(label)}</a>`);
  }
  const shown = links.slice(0, limit);
  const more = links.length > limit ? ` <span class="x-more">+${links.length - limit} more</span>` : "";
  return `<span class="x-used"><span class="x-used-k">used in</span> ${shown.join(", ")}${more}</span>`;
}

export function containerOf(index, step, p) {
  let best = null;
  for (const [key, entry] of index) {
    if (key !== entry.key || entry.step !== step) continue;
    if (p === entry.path || p.startsWith(entry.path + ".") || p.startsWith(entry.path + "[")) {
      if (!best || entry.path.length > best.path.length) best = entry;
    }
  }
  return best;
}

export function chip(text, kind = "") {
  if (text === null || text === undefined || text === "") return "";
  return `<span class="x-chip${kind ? ` x-chip-${kind}` : ""}">${esc(text)}</span>`;
}

export function ctxChip(id, name, slot, href = true) {
  const inner = `<i class="x-swatch"></i>${esc(name || id)}`;
  return href
    ? `<a class="x-ctx ctx-${slot}" href="#${esc(home.context(id))}">${inner}</a>`
    : `<span class="x-ctx ctx-${slot}">${inner}</span>`;
}

export function fold({ id, title, sub, count, open = false, body, kind, dataId, search, cls = "" }) {
  const n = count !== undefined && count !== null ? `<span class="x-n">${esc(count)}</span>` : "";
  const s = sub ? `<span class="x-sub">${sub}</span>` : "";
  const searchAttrs = search ? { "data-search-row": search, "data-search-text": search } : {};
  return `<details class="x-fold${cls ? ` ${cls}` : ""}"${attrs({ id, open, "data-kind": kind, "data-id": dataId, ...searchAttrs })}>` +
    `<summary><span class="x-title">${title}</span>${n}${s}</summary><div class="x-body">${body}</div></details>`;
}

export function row({ id, kind, dataId, search, html, cls = "" }) {
  const searchAttrs = search ? { "data-search-row": search, "data-search-text": search } : {};
  return `<div class="x-row${cls ? ` ${cls}` : ""}"${attrs({ id, "data-kind": kind, "data-id": dataId, ...searchAttrs })}>${html}</div>`;
}

export function dl(pairs, cls = "") {
  const items = pairs.filter(([, v]) => v !== null && v !== undefined && v !== "");
  if (!items.length) return "";
  return `<dl class="x-dl${cls ? ` ${cls}` : ""}">${items.map(([k, v]) => `<dt>${esc(k)}</dt><dd>${v}</dd>`).join("")}</dl>`;
}

export function ul(items, cls = "") {
  const list = (items || []).filter((x) => x !== null && x !== undefined && x !== "");
  if (!list.length) return "";
  return `<ul class="x-list${cls ? ` ${cls}` : ""}">${list.map((x) => `<li>${x}</li>`).join("")}</ul>`;
}

export function h(label, count) {
  const n = count !== undefined ? ` <span class="x-n">${esc(count)}</span>` : "";
  return `<h4 class="x-h">${esc(label)}${n}</h4>`;
}

export function table(headers, rows, cls = "") {
  if (!rows.length) return "";
  const head = headers.map((x) => `<th>${esc(x)}</th>`).join("");
  const body = rows.map((r) => `<tr${r.attrs ? attrs(r.attrs) : ""}>${(r.cells || r).map((c) => `<td>${c}</td>`).join("")}</tr>`).join("");
  return `<table class="x-table${cls ? ` ${cls}` : ""}"><thead><tr>${head}</tr></thead><tbody>${body}</tbody></table>`;
}

export function emptyNote(step, whatItWouldAdd) {
  return `<p class="x-empty">Nothing here yet: step ${STEP_NO[step]} (${esc(step)}) ${esc(whatItWouldAdd)}.</p>`;
}

export function section({ id, title, lede, body, count, empty = false, toolbar = "" }) {
  const html = `<section id="${esc(id)}" class="ddd-x x-${esc(id)}"${attrs({ "data-count": count, "data-empty": empty || null })}>` +
    `<header class="x-head"><h2>${esc(title)}</h2>${lede ? `<p class="x-lede">${lede}</p>` : ""}${toolbar}</header>${body}</section>`;
  return { id, title, lede, body, html, count, empty };
}

export function toolbar(sectionId) {
  return `<div class="x-tools"><button type="button" data-ddd-toggle="expand" data-ddd-scope="#${esc(sectionId)}">expand all</button>` +
    `<button type="button" data-ddd-toggle="collapse" data-ddd-scope="#${esc(sectionId)}">collapse all</button></div>`;
}

export function inlineJson(value, max = 80) {
  if (value === undefined) return "";
  let s;
  try { s = JSON.stringify(value); } catch { s = String(value); }
  if (s === undefined) return "";
  return s.length > max ? `${s.slice(0, max - 1)}…` : s;
}

export const isDict = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
export const asList = (v) => (Array.isArray(v) ? v : []);

export function stepStatus(workspace, step) {
  const m = workspace.manifest && workspace.manifest.steps && workspace.manifest.steps[step];
  return (m && m.status) || "pending";
}

export function entryFor(index, step, collection, id) {
  return index ? index.get(`${step}:${collection}:${id}`) || null : null;
}

export function confidenceKind(c) {
  return c === "low" ? "hot" : c === "high" ? "ok" : "warn";
}
