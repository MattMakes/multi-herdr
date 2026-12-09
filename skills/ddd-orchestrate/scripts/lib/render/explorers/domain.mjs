import { contextColor } from "../core/palette.mjs";
import {
  esc, slug, chip, ctxChip, fold, row, dl, ul, h, table, emptyNote, section, toolbar,
  idLink, usedIn, home, entryFor, isDict, asList,
} from "./html.mjs";

function remember(map, key, value) {
  map.set(key, value);
  return value;
}

const addContext = (byId, id) => byId.get(id) || remember(byId, id, { id, name: id });
const hasKey = (key) => (x) => isDict(x) && x[key];
const recordsWith = (list, key) => asList(list).filter(hasKey(key));
const decomposeContext = (byId) => (bc) => Object.assign(addContext(byId, String(bc.id)), { name: bc.name || bc.id, decompose: bc });
const codeContext = (byId) => (c) => { addContext(byId, String(c.context)).code = c; };

function defineContext(byId, c) {
  const e = addContext(byId, String(c.context));
  e.define = c;
  e.name = c.name || e.name;
}

const defineContextIn = (byId) => (c) => defineContext(byId, c);

function collectContexts(steps) {
  const byId = new Map();
  recordsWith((steps.decompose || {}).bounded_contexts, "id").forEach(decomposeContext(byId));
  recordsWith((steps.define || {}).canvases, "context").forEach(defineContextIn(byId));
  recordsWith((steps.code || {}).contexts, "context").forEach(codeContext(byId));
  return [...byId.values()];
}

const ownsContext = (id) => (t) => isDict(t) && asList(t.owns_contexts).includes(id);
const shipsContext = (id) => (d) => isDict(d) && asList(d.contexts).includes(id);
const strategicOf = (ctx) => (ctx.define && isDict(ctx.define.strategic_classification) ? ctx.define.strategic_classification : null);
const classOf = (classBySub) => (s) => classBySub.get(String(s));
const subdomainOf = (ctx, classBySub) => (ctx.decompose ? asList(ctx.decompose.subdomains).map(classOf(classBySub)).find(Boolean) : null);
const typeOf = (sub) => (sub ? sub.type : null);
const classificationOf = (sc, sub) => (sc ? sc.domain : typeOf(sub));
const patternOf = (ctx, sub) => (ctx.code && ctx.code.implementation_pattern) || (sub && sub.implementation_pattern) || null;
const entryOf = (index, id) => entryFor(index, "decompose", "bounded_contexts", id) || entryFor(index, "define", "canvases", id) || entryFor(index, "code", "contexts", id);

function enrichContext(ctx, env) {
  const sub = subdomainOf(ctx, env.classBySub);
  ctx.team = asList(env.org.teams).find(ownsContext(ctx.id)) || null;
  ctx.deployables = asList(env.org.deployables).filter(shipsContext(ctx.id));
  ctx.classification = classificationOf(strategicOf(ctx), sub);
  ctx.pattern = patternOf(ctx, sub);
  ctx.color = contextColor(ctx.id);
  ctx.entry = entryOf(env.index, ctx.id);
}

const subdomainEntry = (c) => [String(c.subdomain), c];
const enrichWith = (env) => (ctx) => enrichContext(ctx, env);

export function contexts(workspace) {
  const { steps, index } = workspace;
  const classBySub = new Map(asList((steps.strategize || {}).classifications).filter(isDict).map(subdomainEntry));
  const list = collectContexts(steps);
  list.forEach(enrichWith({ org: steps.organise || {}, index, classBySub }));
  return list;
}

export function section_(workspace, gates, opts = {}) {
  const { steps, index } = workspace;
  const ids = opts.ids;
  const claim = (want) => (ids ? ids.claim(want) : slug(want));
  const has = steps.decompose || steps.define || steps.code;
  if (!has) {
    return section({
      id: "domain", title: "The domain, as a tree", empty: true, count: 0,
      lede: "Every context, what it owns and how it is built.",
      body: emptyNote("decompose", "draws the bounded contexts this tree starts from"),
    });
  }
  const list = contexts(workspace);
  const body = list.map((ctx) => contextNode(ctx, workspace, claim)).join("");
  const deep = steps.code ? "" : ` ${emptyNote("code", "adds the aggregates, invariants, ports and adapters below each context")}`;
  return section({
    id: "domain",
    title: "The domain, as a tree",
    lede: `${list.length} context${list.length === 1 ? "" : "s"}. Open a context for what it promises; open an aggregate for the rules it protects. Every name links to where it is used.`,
    body: body + deep,
    count: list.length,
    toolbar: toolbar("domain"),
  });
}
export { section_ as section };

const plural = (n) => (n === 1 ? "" : "s");
const escOne = (x) => esc(x);
const chipOf = (r) => chip(r);
const leafFor = (kind, index, step) => (id) => leaf(kind, id, index, step);

const teamChip = (team) => (team ? `<a class="x-chip" href="#${esc(home.team(team.id))}">team ${esc(team.name || team.id)}</a>` : "");
const shipsChip = (d) => `<a class="x-chip" href="#${esc(home.deployable(d.id))}">ships in ${esc(d.name || d.id)}</a>`;
const moduleChip = (code) => (code.module_path ? chip(code.module_path, "mono") : "");

function contextChips(ctx, code) {
  const kind = ctx.classification === "core" ? "core" : "";
  return [chip(ctx.classification, kind), chip(ctx.pattern), teamChip(ctx.team), ...ctx.deployables.map(shipsChip), moduleChip(code)].filter(Boolean).join("");
}

const purposePart = ({ def }) => (def.purpose ? [`<p class="x-purpose">${esc(def.purpose)}</p>`] : []);
const chipsPart = (n) => [`<p class="x-chips">${contextChips(n.ctx, n.code)}</p>`];
const rationale = (def) => (def.domain_roles_rationale ? ` <span class="x-muted">${esc(def.domain_roles_rationale)}</span>` : "");
const rolesDl = (def) => dl([["Kind of context", `${asList(def.domain_roles).map(chipOf).join("")}${rationale(def)}`]]);
const rolesPart = ({ def }) => (def.domain_roles_rationale || asList(def.domain_roles).length ? [rolesDl(def)] : []);

const codeOf = (a) => `<code>${esc(a)}</code>`;
const patternNote = (pattern) => (pattern ? ` (${esc(pattern)})` : "");
const ownedNote = (owned) => (owned.length ? `; decompose named ${owned.map(codeOf).join(", ")}` : "");
const noAggregatesNote = (n) => `<p class="x-muted">No aggregates recorded${patternNote(n.ctx.pattern)}${ownedNote(asList(n.dec.owns_aggregates))}.</p>`;
const noAggregates = (n) => (n.ctx.code ? [noAggregatesNote(n)] : []);
const aggregateFor = (n) => (a) => aggregateNode(a, n.ctx, n.workspace, n.claim);
const aggregatesPart = (n) => (n.aggs.length ? [h("Aggregates", n.aggs.length), n.aggs.map(aggregateFor(n)).join("")] : noAggregates(n));

function ownsDl(ownsC, ownsE, index) {
  return dl([
    ["Owns commands", ownsC.map(leafFor("command", index, "decompose")).join("")],
    ["Owns events", ownsE.map(leafFor("event", index, "decompose")).join("")],
  ]);
}

function ownsPart({ dec, index }) {
  const ownsC = asList(dec.owns_commands);
  const ownsE = asList(dec.owns_events);
  return ownsC.length || ownsE.length ? [ownsDl(ownsC, ownsE, index)] : [];
}

const listPart = (title, items) => (asList(items).length ? [h(title) + ul(asList(items).map(escOne))] : []);
const decisionsPart = ({ def }) => listPart("Rules it decides", def.business_decisions);
const metricsPart = ({ def }) => listPart("How you know it is healthy", def.verification_metrics);

const SIDE_TITLE = { inbound: "Comes in from", outbound: "Goes out to" };
const messageLeaf = (index) => (m) => leaf(m.kind || "message", m.id, index, "define", m.kind);
const sideRow = (index) => (x) => [esc(x.collaborator), esc(x.relationship || ""), asList(x.messages).map(messageLeaf(index)).join("")];

function sideTable(n, side) {
  const rows = asList(n.def[side]).filter(isDict).map(sideRow(n.index));
  return rows.length ? [h(SIDE_TITLE[side]) + table(["Who", "Relationship", "Messages"], rows)] : [];
}

const inboundPart = (n) => sideTable(n, "inbound");
const outboundPart = (n) => sideTable(n, "outbound");

const foldPart = ({ title, kind, header }, rows, toRow) => (rows.length ? [fold({ title, count: rows.length, kind, body: table(header, rows.map(toRow)) })] : []);
const searchOf = (name, extra) => `${name} ${extra || ""}`;
const rowAttrs = (kind, id, search) => ({ "data-kind": kind, "data-id": id, "data-search-row": search, "data-search-text": search });
const tagged = (kind) => (s) => ({ ...s, _k: kind });
const handlesCell = (s, index) => (s.command ? leaf("command", s.command, index, "code") : "");

const serviceRow = (index) => (s) => ({
  attrs: rowAttrs("service", s.name, searchOf(s.name, s.command)),
  cells: [`<b>${esc(s.name)}</b>`, esc(s._k), handlesCell(s, index), esc(s.description || "")],
});

const SERVICES = { title: "Services", kind: "services", header: ["Service", "Kind", "Handles", "Does"] };

function servicesPart({ code, index }) {
  const svc = [...asList(code.domain_services).map(tagged("domain")), ...asList(code.application_services).map(tagged("application"))].filter(isDict);
  return foldPart(SERVICES, svc, serviceRow(index));
}

const adapterCode = (a) => `<code>${esc(a.implementation)}</code>`;
const forPort = (p) => (a) => a.port === p.name;
const adaptersFor = (adapters, p) => adapters.filter(forPort(p)).map(adapterCode).join(", ") || `<span class="x-muted">none yet</span>`;
const sideChip = (p) => chip(p.kind, p.kind === "driving" ? "driving" : "driven");

const portRow = (adapters) => (p) => ({
  attrs: rowAttrs("port", p.name, searchOf(p.name, p.kind)),
  cells: [`<b>${esc(p.name)}</b>`, sideChip(p), adaptersFor(adapters, p), esc(p.description || "")],
});

const PORTS = { title: "Ports and adapters", kind: "ports", header: ["Port", "Side", "Adapter", "Purpose"] };
const portsPart = (n) => foldPart(PORTS, n.ports, portRow(asList(n.code.adapters).filter(isDict)));

const readModelRow = (index) => (r) => ({
  attrs: rowAttrs("read-model", r.name, r.name),
  cells: [`<b>${esc(r.name)}</b>`, asList(r.source_events).map(leafFor("event", index, "code")).join("")],
});

const READ_MODELS = { title: "Read models", kind: "read-models", header: ["Read model", "Built from"] };
const readModelsPart = ({ code, index }) => foldPart(READ_MODELS, asList(code.read_models).filter(isDict), readModelRow(index));

const TESTS = { title: "Tests that guard it", kind: "tests", header: ["Guards", "The test"] };
const testRow = (t) => [esc(t.invariant), esc(t.test)];
const testsPart = ({ code }) => foldPart(TESTS, asList(code.tests).filter(isDict), testRow);

const WORDS = { title: "Its words", kind: "words", header: ["Term", "Means here"] };
const termWord = (t) => ({ term: t.term, definition: t.meaning_here });
const wordRow = (w) => [`<b>${esc(w.term)}</b>`, esc(w.definition || "")];
const wordsOf = ({ def, dec }) => asList(def.ubiquitous_language).filter(isDict).concat(asList(dec.terms).filter(isDict).map(termWord));
const wordsPart = (n) => foldPart(WORDS, wordsOf(n), wordRow);

const fileLink = (p, workspace, text) => (p ? `<a class="x-file" href="${esc(relHref(p, workspace))}">${text}</a>` : "");

function footPart(n) {
  const links = [fileLink(n.def.canvas_path, n.workspace, "canvas"), fileLink(n.code.design_path, n.workspace, "design")].filter(Boolean).join(" ");
  return [`<p class="x-foot">${links}${n.ctx.entry ? usedIn(n.index, n.ctx.id) : ""}</p>`];
}

const CONTEXT_PARTS = [
  purposePart, chipsPart, rolesPart, aggregatesPart, ownsPart, decisionsPart, inboundPart, outboundPart, metricsPart,
  servicesPart, portsPart, readModelsPart, testsPart, wordsPart, footPart,
];

function nodeContext(ctx, workspace, claim) {
  const code = ctx.code || {};
  const ports = asList(code.ports).filter(isDict);
  return { ctx, workspace, claim, index: workspace.index, def: ctx.define || {}, code, dec: ctx.decompose || {}, aggs: asList(code.aggregates).filter(isDict), ports };
}

function contextSub(ctx, aggs, ports) {
  const aggregates = aggs.length ? `${aggs.length} aggregate${plural(aggs.length)}` : "";
  return [ctx.classification ? esc(ctx.classification) : "", aggregates, ports.length ? `${ports.length} ports` : ""].filter(Boolean).join(" · ");
}

const idSuffix = (ctx) => (ctx.name !== ctx.id ? ` <code class="x-id">${esc(ctx.id)}</code>` : "");
const partOf = (n) => (part) => part(n);

function contextNode(ctx, workspace, claim) {
  const n = nodeContext(ctx, workspace, claim);
  const body = CONTEXT_PARTS.flatMap(partOf(n)).join("");
  return fold({
    id: claim(home.context(ctx.id)), kind: "context", dataId: ctx.id, open: true, cls: `x-ctx-node ctx-${ctx.color.slot}`,
    title: ctxChip(ctx.id, ctx.name, ctx.color.slot, false) + idSuffix(ctx),
    sub: contextSub(ctx, n.aggs, n.ports), search: `${ctx.id} ${ctx.name} ${ctx.classification || ""}`,
    body,
  });
}

function aggregateNode(a, ctx, workspace, claim) {
  const { index } = workspace;
  const inv = asList(a.invariants);
  const cmds = asList(a.commands);
  const evs = asList(a.events);
  const parts = [];
  parts.push(dl([
    ["Root entity", `<b>${esc(a.root_entity || "")}</b>`],
    ["Entities", asList(a.entities).map((e) => chip(e)).join("")],
    ["Value objects", asList(a.value_objects).map((e) => chip(e)).join("")],
  ]));
  if (inv.length) parts.push(h("Invariants it protects", inv.length) + ul(inv.map((x) => `<span data-kind="invariant" data-id="${esc(x)}" data-search-row="${esc(x)}" data-search-text="${esc(x)}">${esc(x)}</span>`), "x-inv"));
  parts.push(dl([
    ["Handles", cmds.map((c) => leaf("command", c, index, "code")).join("")],
    ["Emits", evs.map((e) => leaf("event", e, index, "code")).join("")],
    ["State", asList(a.state_transitions).map((t) => `<code class="x-trans">${esc(t)}</code>`).join(" ")],
  ]));
  const links = a.canvas_path ? `<a class="x-file" href="${esc(relHref(a.canvas_path, workspace))}">aggregate canvas</a>` : "";
  parts.push(`<p class="x-foot">${links}${usedIn(index, a.id)}</p>`);
  return fold({
    id: claim(home.aggregate(a.id)), kind: "aggregate", dataId: a.id, open: false, cls: "x-agg-node",
    title: `<b>${esc(a.name || a.id)}</b> <code class="x-id">${esc(a.id)}</code>`,
    sub: [inv.length ? `${inv.length} invariant${inv.length === 1 ? "" : "s"}` : "", cmds.length ? `${cmds.length} commands` : "", evs.length ? `${evs.length} events` : ""].filter(Boolean).join(" · "),
    search: `${a.id} ${a.name || ""} ${a.root_entity || ""}`,
    body: parts.join(""),
  });
}

function leaf(kind, id, index, step, cls) {
  const k = cls || kind;
  return `<span class="x-leaf x-leaf-${esc(k)}"${` data-kind="${esc(kind)}" data-id="${esc(id)}" data-search-row="${esc(id)}" data-search-text="${esc(id)}"`}>${idLink(index, String(id), step, { cls: "x-leaf-a" })}</span>`;
}

export function relHref(p, workspace) {
  const rel = String((workspace.manifest && workspace.manifest.ddd_dir) || "ddd").replace(/^\/+|\/+$/g, "");
  const s = String(p);
  return s.startsWith(rel + "/") ? s.slice(rel.length + 1) : s;
}
