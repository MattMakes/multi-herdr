import { resolveRef } from "../../jsonschema.mjs";
import {
  esc, slug, chip, fold, dl, ul, h, table, emptyNote, section, toolbar,
  idLink, usedIn, home, inlineJson, isDict, asList,
} from "./html.mjs";
import { relHref } from "./domain.mjs";

export function fieldRows(schema, example, root = schema) {
  const rows = [];
  const seen = new Map();
  const walk = (node, value, prefix, depth, requiredHere, branch) => {
    node = resolveRef(node, root);
    if (!isDict(node)) return;
    const key = `${prefix}|${branch || ""}`;
    if (!seen.has(node)) seen.set(node, new Set());
    if (seen.get(node).has(key)) return;
    seen.get(node).add(key);
    const props = isDict(node.properties) ? node.properties : {};
    const req = new Set(asList(node.required).map(String));
    for (const [name, sub0] of Object.entries(props)) {
      const sub = resolveRef(sub0, root);
      const path = prefix ? `${prefix}.${name}` : name;
      const ex = isDict(value) ? value[name] : undefined;
      rows.push({ path, name, depth, type: typeOf(sub), required: req.has(name), description: isDict(sub) ? sub.description || "" : "", example: ex, branch, constraints: constraintsOf(sub), hasExample: ex !== undefined });
      descend(sub, ex, path, depth + 1);
    }
    for (const kw of ["oneOf", "anyOf"]) {
      asList(node[kw]).forEach((alt, i) => {
        const a = resolveRef(alt, root);
        const label = `${kw === "oneOf" ? "one of" : "any of"} ${i + 1}${isDict(a) && a.title ? `: ${a.title}` : ""}`;
        rows.push({ path: `${prefix || ""}${prefix ? "." : ""}(${kw} ${i + 1})`, name: label, depth, type: typeOf(a), required: false, description: isDict(a) ? a.description || "" : "", example: undefined, branch: label, isBranch: true, constraints: constraintsOf(a), hasExample: false });
        walk(a, value, prefix, depth + 1, false, label);
      });
    }
    for (const part of asList(node.allOf)) walk(part, value, prefix, depth, false, branch);
  };
  const descend = (sub, ex, path, depth) => {
    if (!isDict(sub)) return;
    if (isDict(sub.properties) || sub.oneOf || sub.anyOf || sub.allOf) walk(sub, ex, path, depth);
    const items = resolveRef(sub.items, root);
    if (isDict(items) && (isDict(items.properties) || items.oneOf || items.anyOf || items.allOf)) {
      walk(items, Array.isArray(ex) ? ex[0] : undefined, `${path}[]`, depth);
    }
  };
  walk(schema, example, "", 0, false, "");
  return rows;
}

function typeOf(s) {
  if (!isDict(s)) return "any";
  if (s.const !== undefined) return `const ${inlineJson(s.const, 40)}`;
  if (Array.isArray(s.enum)) return `one of ${s.enum.map((e) => inlineJson(e, 24)).join(", ")}`;
  let t = Array.isArray(s.type) ? s.type.join(" | ") : s.type || (s.properties ? "object" : s.items ? "array" : s.oneOf ? "one of" : s.anyOf ? "any of" : "any");
  if (t === "array" && isDict(s.items)) {
    const inner = resolveRef(s.items, s);
    const it = isDict(inner) ? (Array.isArray(inner.type) ? inner.type.join("|") : inner.type) : null;
    if (it) t = `${it}[]`;
  }
  if (s.format) t += ` (${s.format})`;
  return t;
}

function constraintsOf(s) {
  if (!isDict(s)) return [];
  const out = [];
  for (const k of ["pattern", "minItems", "maxItems", "minimum", "maximum", "minLength", "maxLength", "multipleOf", "uniqueItems"]) {
    if (s[k] !== undefined) out.push(`${k} ${inlineJson(s[k], 40)}`);
  }
  if (s.additionalProperties === false) out.push("no extra fields");
  return out;
}

export function section_(workspace, gates, opts = {}) {
  const { steps, index, schemas } = workspace;
  const ids = opts.ids;
  const claim = (want) => (ids ? ids.claim(want) : slug(want));
  const ct = steps.contracts;
  if (!ct && !Object.keys(schemas || {}).length) {
    return section({
      id: "contracts", title: "Every message, field by field", empty: true, count: 0,
      lede: "The exact shape of everything that crosses a line.",
      body: emptyNote("contracts", "writes a JSON Schema and one checked example for every message that crosses a party boundary"),
    });
  }
  const entries = asList(ct && ct.entries).filter((e) => isDict(e) && e.id);
  const used = new Set();
  const blocks = entries.map((e) => {
    used.add(String(e.id));
    const rec = schemas[e.id] || null;
    const resp = schemas[`${e.id}.response`] || null;
    if (resp) used.add(`${e.id}.response`);
    return entryNode(e, rec, resp, workspace, claim);
  });
  const orphans = Object.values(schemas || {}).filter((r) => !used.has(r.id) && !r.entry);
  for (const r of orphans) {
    used.add(r.id);
    blocks.push(entryNode({ id: r.id, name: (r.schema && r.schema.title) || r.id, description: (r.schema && r.schema.description) || "", _orphan: true }, r, null, workspace, claim));
  }
  const deprecated = new Map(asList(ct && ct.deprecated).filter(isDict).map((d) => [String(d.id), d]));
  const cn = asList(steps.connect && steps.connect.messages).filter((m) => isDict(m) && m.id && !used.has(String(m.id)));
  if (cn.length) {
    const rows = cn.map((m) => {
      const d = deprecated.get(String(m.id));
      return {
        attrs: { id: claim(home.message(m.id)), "data-kind": "message", "data-id": m.id, "data-search-row": `${m.id} ${m.kind || ""}`, "data-search-text": `${m.id} ${m.kind || ""}` },
        cells: [
          `<b>${esc(m.id)}</b> ${chip(m.kind)}`,
          `${esc(m.producer || "?")} → ${asList(m.consumers).map(esc).join(", ")}`,
          asList(m.payload).map((p) => `<code>${esc(p)}</code>`).join(" "),
          d ? `<span class="x-muted">${esc(d.reason || "deprecated")}${d.since ? ` (since ${esc(d.since)})` : ""}</span>` : `<span class="x-muted">${ct ? "no contract written" : "waiting for step 9"}</span>`,
        ],
      };
    });
    blocks.push(fold({ title: "Messages without a written contract", count: cn.length, kind: "no-contract", body: `<p class="x-muted">Listed by step 5 (connect); either inside one deployable, or still to be written.</p>${table(["Message", "From → to", "Payload", "Why no contract"], rows)}` }));
  }
  const n = entries.length + orphans.length;
  return section({
    id: "contracts",
    title: "Every message, field by field",
    lede: `${n} written contract${n === 1 ? "" : "s"}. Each field shows its type, whether it must be there, and the value from the checked example beside it.`,
    body: blocks.join(""),
    count: n,
    toolbar: toolbar("contracts"),
  });
}
export { section_ as section };

const plural = (n) => (n === 1 ? "" : "s");
const chipIf = (cond, text, kind) => (cond ? chip(text, kind) : "");

function entryChips(e) {
  return [
    chip(e.kind), chip(e.delivery), chipIf(e.via, `via ${e.via}`), chip(e.pattern), chipIf(e.version, `v${e.version}`, "mono"), chip(e.entityStatus),
    chipIf(e.inherited, "someone else owns this format", "hot"), chipIf(e.direction, e.direction),
  ].filter(Boolean).join("");
}

const linkIn = (index, step) => (id) => idLink(index, String(id), step);
const clientCell = (e) => (e.client ? esc(e.client) : "");
const fromCell = (e, index) => (e.domain ? idLink(index, String(e.domain), "contracts") : clientCell(e));

const descriptionPart = ({ e }) => (e.description ? [`<p class="x-purpose">${esc(e.description)}</p>`] : []);
const entryChipsPart = ({ e }) => [`<p class="x-chips">${entryChips(e)}</p>`];

function partiesPart({ e, index }) {
  return [dl([
    ["From", fromCell(e, index)],
    ["To", asList(e.consumers).map(linkIn(index, "contracts")).join(", ")],
    ["Owner", asList(e.owners).map(esc).join(", ")],
    ["Reviewers", asList(e.reviewers).map(esc).join(", ")],
  ], "x-dl-inline")];
}

const noSchemaNote = (e) => `<p class="x-empty">No schema file readable for this message${e.schema ? ` (expected ${esc(e.schema)})` : ""}.</p>`;
const responseHalf = ({ e, resp, workspace }) => (resp ? [half("response", resp, e, workspace)] : []);
const halfPair = (n) => [half(n.resp ? "request" : "payload", n.rec, n.e, n.workspace), ...responseHalf(n)];
const halvesOf = (n) => (n.rec || n.resp ? halfPair(n) : [noSchemaNote(n.e)]);
const halvesPart = (n) => [`<div class="x-halves${n.resp ? " x-halves-2" : ""}">${halvesOf(n).join("")}</div>`];

const semanticsPart = ({ e }) => (asList(e.semantics).length ? [h("Rules you can rely on") + ul(asList(e.semantics).map(esc))] : []);
const termsPart = ({ e }) => (e.termsOfUse ? [h("Terms of use") + `<p>${esc(e.termsOfUse)}</p>`] : []);
const yesNo = (sync) => (sync ? "yes" : "no");
const syncText = (sync) => (sync === undefined ? "" : yesNo(sync));
const channelRow = (c) => [esc(c.via), syncText(c.sync), esc(c.delivery || ""), esc(c.note || "")];

function channelsPart({ e }) {
  const ch = asList(e.channels).filter(isDict);
  return ch.length ? [h("Also travels by") + table(["Via", "Sync", "Delivery", "Note"], ch.map(channelRow))] : [];
}

const PROV_LINKS = [["connect", "connect message", "connect"], ["relationship", "relationship", "decompose"]];
const provLink = (prov, index) => ([key, label, step]) => (prov[key] ? [`${label} ${idLink(index, String(prov[key]), step)}`] : []);
const flowBits = (flows, index) => (flows.length ? [`flow${plural(flows.length)} ${flows.map(linkIn(index, "connect")).join(", ")}`] : []);
const provenanceBits = (prov, index) => [...PROV_LINKS.flatMap(provLink(prov, index)), ...flowBits(asList(prov.flows), index)];
const provSpan = (bits) => (bits.length ? `<span class="x-prov">from ${bits.join(" · ")}</span> ` : "");

const fileIf = (cond, p, workspace, text) => (cond ? `<a class="x-file" href="${esc(relHref(p, workspace))}">${text}</a>` : "");

function entryFiles({ e, rec, workspace }) {
  return [fileIf(rec && e.schema, e.schema, workspace, "schema"), fileIf(rec && e.example, e.example, workspace, "example"), fileIf(e.glossary, e.glossary, workspace, "glossary")].filter(Boolean).join(" ");
}

function footPart(n) {
  const prov = isDict(n.e.provenance) ? provenanceBits(n.e.provenance, n.index) : [];
  return [`<p class="x-foot">${provSpan(prov)}${entryFiles(n)}${usedIn(n.index, String(n.e.id))}</p>`];
}

const ENTRY_PARTS = [descriptionPart, entryChipsPart, partiesPart, halvesPart, semanticsPart, termsPart, channelsPart, footPart];
const partOf = (n) => (part) => part(n);
const fieldCount = (r) => (r && r.schema ? fieldRows(r.schema, r.example).length : 0);

function entrySub(e, nFields, resp) {
  const fields = nFields ? `${nFields} field${plural(nFields)}` : "";
  return [e.kind ? esc(e.kind) : "", fields, resp ? "request + response" : ""].filter(Boolean).join(" · ");
}

const entryTitle = (e) => `<b>${esc(e.name || e.id)}</b> <code class="x-id">${esc(e.id)}</code>`;
const entrySearch = (e) => `${e.id} ${e.name || ""} ${e.kind || ""} ${e.domain || ""}`;

function entryNode(e, rec, resp, workspace, claim) {
  const body = ENTRY_PARTS.flatMap(partOf({ e, rec, resp, workspace, index: workspace.index })).join("");
  const nFields = fieldCount(rec) + fieldCount(resp);
  return fold({
    id: claim(home.message(e.id)), kind: "message", dataId: e.id, open: true, cls: "x-msg-node",
    title: entryTitle(e), sub: entrySub(e, nFields, resp), search: entrySearch(e), body,
  });
}

const HALF_TITLE = { payload: "Fields", request: "Request" };
const halfTitle = (label) => HALF_TITLE[label] || "Response";
const normTitle = (s) => String(s || "").toLowerCase().replace(/\s*\(response\)\s*$/, "").replace(/[^a-z0-9]+/g, "");

function showsSchemaTitle(label, schema, e) {
  const t = normTitle(schema.title);
  return label !== "payload" && t !== normTitle(e.name) && t !== normTitle(e.id);
}

const hasTitle = (schema) => Boolean(schema && schema.title);
const schemaTitleNote = (label, schema, e) => (hasTitle(schema) && showsSchemaTitle(label, schema, e) ? ` <span class="x-muted">${esc(schema.title)}</span>` : "");
const halfHeading = (label, schema, e) => `<h4 class="x-h">${esc(halfTitle(label))}${schemaTitleNote(label, schema, e)}</h4>`;

const pathNote = (p, workspace) => (p ? ` (${esc(relHref(p, workspace))})` : "");
const missingSchema = (rec, workspace, heading) => [heading + `<p class="x-empty">Schema file missing${pathNote(rec && rec.path, workspace)}.</p>`];

const hasValue = (v) => v !== null && v !== undefined;
const responseDescription = (label, schema) => (label === "response" && schema.description ? [`<p class="x-muted">${esc(schema.description)}</p>`] : []);
const noProperties = (schema) => `<p class="x-empty">The schema declares no properties (type ${esc(typeOf(schema))}).</p>`;

function fieldsBlock(rec, heading) {
  const rows = fieldRows(rec.schema, rec.example);
  return heading + (rows.length ? fieldTable(rows, hasValue(rec.example)) : noProperties(rec.schema));
}

function constraintNote(schema) {
  const top = constraintsOf(schema);
  return top.length ? [`<p class="x-muted x-constraints">${top.map(esc).join(" · ")}</p>`] : [];
}

function prettyJson(v) { try { return JSON.stringify(v, null, 2); } catch { return String(v); } }

const clip = (text) => (text.length > 8000 ? `${text.slice(0, 8000)}\n…` : text);
const exampleFold = (example) => fold({ title: "The whole example", kind: "example", body: `<pre class="x-pre x-json">${esc(clip(prettyJson(example)))}</pre>` });
const noExample = (rec, workspace) => `<p class="x-empty">No example file${pathNote(rec.examplePath, workspace)}.</p>`;
const examplePart = (rec, workspace) => (hasValue(rec.example) ? exampleFold(rec.example) : noExample(rec, workspace));

function schemaParts(label, rec, heading, workspace) {
  return [...responseDescription(label, rec.schema), fieldsBlock(rec, heading), ...constraintNote(rec.schema), examplePart(rec, workspace)];
}

const rejectedRow = (b) => [esc(b.why || ""), `<code class="x-json">${esc(inlineJson(b.payload, 160))}</code>`];
const REJECTED = ["Why it is wrong", "Payload"];

function rejectedPart(rec) {
  const bad = asList(rec && rec.invalid).filter(isDict);
  return bad.length ? [fold({ title: "Must be rejected", count: bad.length, kind: "negative-examples", body: table(REJECTED, bad.map(rejectedRow)) })] : [];
}

function half(label, rec, e, workspace) {
  const schema = rec && rec.schema;
  const heading = halfHeading(label, schema, e);
  const main = schema ? schemaParts(label, rec, heading, workspace) : missingSchema(rec, workspace, heading);
  return `<div class="x-half" data-half="${esc(label)}">${[...main, ...rejectedPart(rec)].join("")}</div>`;
}

function fieldTable(rows, hasExample) {
  const head = hasExample ? ["Field", "Type", "Example", "Means"] : ["Field", "Type", "Means"];
  return table(head, rows.map((r) => {
    const name = r.isBranch
      ? `<span class="x-branch">${esc(r.name)}</span>`
      : `<code class="x-field">${esc(r.name)}</code>${r.required ? `<abbr class="x-req" title="required">*</abbr>` : `<span class="x-opt-mark" title="optional">?</span>`}`;
    const cells = [
      `<span class="x-indent" style="--d:${r.depth}">${name}</span>`,
      `<span class="x-type">${esc(r.type)}</span>${r.constraints.length ? `<br><span class="x-muted x-small">${r.constraints.map(esc).join(" · ")}</span>` : ""}`,
    ];
    if (hasExample) cells.push(r.isBranch ? "" : r.hasExample ? `<code class="x-json">${esc(inlineJson(r.example, 60))}</code>` : `<span class="x-muted">–</span>`);
    cells.push(esc(r.description));
    return { attrs: { "data-field": r.path, "data-required": r.required ? "true" : "false", "data-type": r.type, "data-search-row": `${r.path} ${r.type}`, "data-search-text": `${r.path} ${r.type}` }, cells };
  }), "x-fields");
}
