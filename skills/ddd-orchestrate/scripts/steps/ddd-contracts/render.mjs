import fs from "node:fs";
import path from "node:path";
import {
  IoError, asDict, asList, channelLines, channelNames, crossParty, entriesHash, exists, get, has,
  isDict, loadJson, loadJsonOrNull, loadWorkspace, or, partySets, plainWordsBlock, pyDumps, pyStr,
  relPrefix, resolvePath, runVerb, slug, sorted, sortedEntries, titlecase, truthy,
} from "./lib.mjs";

const USAGE = "[ddd_dir]";

const GROUPS = [
  { key: "publishes", heading: "Publishes" },
  { key: "calls", heading: "Calls out to external systems" },
  { key: "clients", heading: "Accepts from clients" },
  { key: "externals", heading: "Receives from external systems" },
];

function typeStr(sub) {
  if (!isDict(sub)) return "any";
  const t = get(sub, "type");
  let s = Array.isArray(t) ? t.map(pyStr).join(" | ") : or(t, "any");
  s = pyStr(s);
  if (s === "array" && isDict(get(sub, "items"))) {
    const it = sub.items;
    s = `array of ${pyStr(or(get(it, "type"), "any"))}`;
    if (truthy(get(it, "format"))) s += ` (${pyStr(it.format)})`;
  } else if (truthy(get(sub, "format"))) {
    s += ` (${pyStr(sub.format)})`;
  }
  if (has(sub, "enum")) s += " — one of " + asList(sub.enum).map((v) => `\`${pyStr(v)}\``).join(", ");
  return s;
}

function payloadRows(schema, prefix = "") {
  const rows = [];
  const props = asDict(get(asDict(schema), "properties"));
  const required = new Set(asList(get(asDict(schema), "required")));
  for (const [name, sub] of Object.entries(props)) {
    const label = `${prefix}${name}`;
    const desc = isDict(sub) ? pyStr(or(get(sub, "description"), "")).replace(/\|/g, "\\|").replace(/\n/g, " ") : "";
    rows.push([label, typeStr(sub), required.has(name) ? "yes" : "no", desc]);
    if (isDict(sub)) {
      if (get(sub, "type") === "object" && truthy(get(sub, "properties"))) rows.push(...payloadRows(sub, `${label}.`));
      const items = get(sub, "items");
      if (get(sub, "type") === "array" && isDict(items) && truthy(get(items, "properties"))) rows.push(...payloadRows(items, `${label}[].`));
    }
  }
  return rows;
}

const joinIds = (xs) => asList(xs).map(pyStr).join(", ");

function routeLine(e, producer) {
  const to = joinIds(get(e, "consumers"));
  let lead;
  if (get(e, "direction") === "outbound") lead = `called by ${pyStr(producer)} → ${to}`;
  else if (get(e, "direction") === "inbound") lead = `received by ${to} ← ${pyStr(producer)}`;
  else if (truthy(get(e, "client"))) lead = producer === get(e, "client") ? `sent by client ${pyStr(producer)} → ${to}` : `${pyStr(producer)} → client ${to}`;
  else lead = `${pyStr(producer)} → ${to}`;
  const also = truthy(get(e, "channels")) ? `, also via ${channelLines(e.channels)}` : "";
  return `- ${lead} · ${pyStr(get(e, "pattern"))} · ${pyStr(get(e, "delivery"))} via ${pyStr(get(e, "via"))}${also}`;
}

function entryBody(e, producer, dddDir, manifest) {
  const L = [];
  const status = get(e, "entityStatus", "Draft");
  L.push(`#### ${pyStr(get(e, "name"))} (\`${pyStr(get(e, "id"))}\`) — ${pyStr(get(e, "kind"))} v${pyStr(get(e, "version"))}, ${pyStr(status)}`);
  L.push("");
  L.push(pyStr(get(e, "description", "")));
  if (truthy(get(e, "inherited"))) {
    L.push("");
    L.push(`_Inherited contract: ${joinIds(get(e, "owners"))} owns the wire format ` +
      `(${pyStr(get(e, "pattern"))}); this schema is our view of the message at the ACL boundary` +
      (get(e, "direction") === "outbound" ? " — what we send." : ".") + "_");
  }
  L.push("");
  L.push(routeLine(e, producer));
  L.push(`- owners: ${joinIds(get(e, "owners"))} · reviewers: ${joinIds(get(e, "reviewers"))}` +
    (truthy(get(e, "client")) ? ` · client: ${pyStr(e.client)}` : "") +
    (truthy(get(e, "glossary")) ? ` · glossary: ${pyStr(e.glossary)}` : ""));
  L.push(`- schema: \`${pyStr(get(e, "schema"))}\` · example: \`${pyStr(get(e, "example"))}\``);
  const sp = resolvePath(get(e, "schema"), dddDir, manifest);
  let schema = null;
  if (sp && exists(sp)) schema = loadJsonOrNull(sp);
  if (isDict(schema)) {
    const closed = get(schema, "additionalProperties") === false ? ", closed (`additionalProperties: false`)" : "";
    L.push("");
    L.push(`Payload (JSON Schema 2020-12${closed}):`);
    L.push("");
    L.push("| Field | Type | Required | Description |");
    L.push("|---|---|---|---|");
    const rows = payloadRows(schema);
    if (rows.length) for (const r of rows) L.push("| " + r.join(" | ") + " |");
    else L.push("| _(no payload fields)_ | | | |");
  }
  const ep = resolvePath(get(e, "example"), dddDir, manifest);
  if (ep && exists(ep)) {
    let example;
    let ok = true;
    try { example = loadJson(ep); } catch { ok = false; }
    if (ok) {
      L.push("");
      L.push("Example:");
      L.push("");
      L.push("```json");
      L.push(pyDumps(example, { indent: 2, ensureAscii: false }));
      L.push("```");
    }
  }
  const sem = or(get(e, "semantics"), []);
  if (truthy(sem)) {
    L.push("");
    L.push("Semantics:");
    L.push("");
    for (const s of asList(sem)) L.push(`- ${pyStr(s)}`);
  }
  if (truthy(get(e, "termsOfUse"))) {
    L.push("");
    L.push(`Terms of use: ${pyStr(e.termsOfUse)}`);
  }
  L.push("");
  return L;
}

function loadRenderDocument(cpath) {
  if (!exists(cpath)) {
    throw new IoError(`error: ${cpath} not found — run ddd contracts prefill first`);
  }
  return parseRenderDocument(cpath);
}

function parseRenderDocument(file) {
  let doc;
  try {
    doc = loadJson(file);
  } catch (e) {
    throw new IoError(`error: invalid JSON in ${file}: ${e.message}`);
  }
  return doc;
}

function contractProducers(entries, xp) {
  return new Map(entries.map(contractProducer.bind(undefined, xp)));
}

function contractProducer(xp, entry) {
  const id = get(entry, "id");
  const source = or(get(get(entry, "provenance"), "connect"), id);
  return [id, or(get(xp.get(source), "producer"), get(entry, "domain"))];
}

function entryDomain(entry) {
  return get(entry, "domain");
}

function sectionOrder(entries, contexts) {
  const extra = new Set(entries.map(entryDomain));
  contexts.forEach(extra.delete.bind(extra));
  extra.delete(null);
  return [...contexts, ...sorted(extra)];
}

function contractPlacement(entries, producerOf, parties) {
  const contexts = new Set(parties.contexts);
  return new Map(entries.map(placeEntry.bind(undefined, producerOf, parties, contexts)));
}

function placeEntry(producerOf, parties, contexts, entry) {
  const id = get(entry, "id");
  const producer = producerOf.get(id) ?? null;
  return [id, sectionPlacement(parties, contexts, entry, producer)];
}

function sectionPlacement(parties, contexts, entry, producer) {
  const domain = get(entry, "domain");
  const home = contexts.has(domain) ? domain : null;
  if (contexts.has(producer)) {
    return [producer, get(entry, "direction") === "outbound" ? "calls" : "publishes"];
  }
  return [home, recipientGroup(parties, producer)];
}

function recipientGroup(parties, producer) {
  if (parties.actors.has(producer)) {
    return "clients";
  }
  return parties.externals.has(producer) ? "externals" : "publishes";
}

function sectionGroups(entries, ordered, place) {
  const byCtx = new Map(ordered.map(emptySection));
  entries.forEach(groupEntry.bind(undefined, byCtx, place));
  return byCtx;
}

function emptyGroup({ key }) {
  return [key, []];
}

function emptySection(ctx) {
  return [ctx, Object.fromEntries(GROUPS.map(emptyGroup))];
}

function groupEntry(byCtx, place, entry) {
  const [ctx, group] = place.get(get(entry, "id")) ?? [null, "publishes"];
  const section = byCtx.get(ctx);
  if (section) {
    section[group].push(entry);
  }
}

function contractHome(place, entry) {
  return (place.get(get(entry, "id")) ?? [null])[0];
}

function consumesElsewhere(ctx, place, entry) {
  return asList(get(entry, "consumers")).includes(ctx) && contractHome(place, entry) !== ctx;
}

function hasSection(byCtx, consumed, ctx) {
  return Object.values(byCtx.get(ctx)).some(hasEntries) || consumed.get(ctx).length;
}

function hasEntries(entries) {
  return entries.length > 0;
}

function layoutSections(entries, contexts, placement) {
  const ordered = sectionOrder(entries, contexts);
  const byCtx = sectionGroups(entries, ordered, placement.place);
  const consumed = new Map(ordered.map((ctx) => [ctx, entries.filter(consumesElsewhere.bind(undefined, ctx, placement.place))]));
  return { ...placement, ordered, byCtx, consumed,
    haveSection: new Set(ordered.filter(hasSection.bind(undefined, byCtx, consumed))) };
}

function pageOpening(doc, manifest, rel) {
  const title = or(get(manifest, "title"), or(get(manifest, "project"), "system"));
  return [`# Message contracts — ${pyStr(title)}`, "", ...plainWordsBlock(doc),
    renderMarker(doc, rel), "",
    "Every message that crosses a party boundary, with its payload schema, a validated example, an " +
    "owner and the business rules that hold for it. Per context: what it publishes, what it calls " +
    "out to, what it accepts from clients, what it receives from external systems (all in full), " +
    "and what it consumes (linked to the section that holds the contract).", "",
    "| Contract | Kind | Producer → consumers | Delivery | Version | Status |",
    "|---|---|---|---|---|---|"];
}

function renderMarker(doc, rel) {
  const hash = entriesHash(get(doc, "entries", []), get(doc, "plain_words"));
  return `<!-- generated by ddd contracts render from ${rel}/10-contracts/contracts.json ` +
    `entries-sha256: ${hash} — do not edit by hand; edit contracts.json and re-run render -->`;
}

function summaryRow(producerOf, e) {
  const producer = producerName(producerOf, e, "?");
  const route = `${pyStr(producer)} → ${joinIds(get(e, "consumers"))}`;
  return `| ${contractName(e)}${summaryTags(e)} | ${pyStr(get(e, "kind"))} | ${route} | ${summaryDelivery(e)} | ` +
    `${pyStr(get(e, "version"))} | ${pyStr(get(e, "entityStatus"))} |`;
}

function producerName(producerOf, entry, fallback) {
  return or(producerOf.get(get(entry, "id")) ?? null, fallback);
}

function contractName(e) {
  return `${pyStr(get(e, "name"))} (\`${pyStr(get(e, "id"))}\`)`;
}

function summaryTags(e) {
  const fields = [
    truthy(get(e, "inherited")) ? "inherited" : "",
    get(e, "direction") === "outbound" ? "outbound call" : "",
    truthy(get(e, "client")) ? `client: ${pyStr(e.client)}` : "",
  ];
  const tags = fields.filter(Boolean).join("; ");
  return tags ? ` (${tags})` : "";
}

function summaryDelivery(e) {
  const also = truthy(get(e, "channels")) ? ` (+ ${channelNames(e.channels)})` : "";
  return `${deliveryLabel(e)}${also}`;
}

function deliveryLabel(e) {
  return `${pyStr(get(e, "delivery"))} via ${pyStr(get(e, "via"))}`;
}

function contextName(names, ctx) {
  return names.has(ctx) ? pyStr(names.get(ctx)) : titlecase(ctx);
}

function contextSections(lines, layout, entries, paths) {
  layout.ordered.filter(layout.haveSection.has.bind(layout.haveSection))
    .forEach(appendContext.bind(undefined, lines, layout, paths));
  appendUnplaced(lines, entries, layout, paths);
}

function appendContext(lines, layout, paths, ctx) {
  lines.push(`## ${contextName(layout.names, ctx)} context`, "");
  GROUPS.forEach(appendGroup.bind(undefined, lines, layout, paths, ctx));
  appendConsumed(lines, layout, ctx);
}

function appendGroup(lines, layout, paths, ctx, group) {
  const entries = layout.byCtx.get(ctx)[group.key];
  if (!entries.length) {
    return;
  }
  lines.push(`### ${group.heading}`, "");
  entries.forEach(appendContract.bind(undefined, lines, layout.producerOf, paths, ctx));
}

function appendContract(lines, producerOf, paths, fallback, entry) {
  const producer = producerName(producerOf, entry, fallback);
  lines.push(...entryBody(entry, producer, paths.dddDir, paths.manifest));
}

function appendConsumed(lines, layout, ctx) {
  const entries = layout.consumed.get(ctx);
  if (!entries.length) {
    return;
  }
  lines.push("### Consumes", "");
  entries.forEach(appendConsumption.bind(undefined, lines, layout));
  lines.push("");
}

function appendConsumption(lines, layout, entry) {
  const producer = producerName(layout.producerOf, entry, "?");
  const target = contractLink(layout, contractHome(layout.place, entry));
  lines.push(`${consumptionLine(entry, producer)}; full contract under ${target}.`);
}

function contractLink(layout, home) {
  const label = contextName(layout.names, home) + " context";
  return layout.haveSection.has(home) ? `[${label}](#${slug(label)})` : "[Unplaced contracts](#unplaced-contracts)";
}

function consumptionLine(e, producer) {
  const also = truthy(get(e, "channels")) ? `, also via ${channelNames(e.channels)}` : "";
  return `- **${pyStr(get(e, "name"))}** (\`${pyStr(get(e, "id"))}\`) — ${pyStr(get(e, "kind"))} from ${pyStr(producer)} ` +
    `(${deliveryLabel(e)}${also})`;
}

function unplacedEntry(layout, entry) {
  return !layout.byCtx.has(contractHome(layout.place, entry));
}

function appendUnplaced(lines, entries, layout, paths) {
  const missing = entries.filter(unplacedEntry.bind(undefined, layout));
  if (!missing.length) {
    return;
  }
  lines.push("## Unplaced contracts", "");
  missing.forEach(appendContract.bind(undefined, lines, layout.producerOf, paths, "?"));
}

function appendInProcess(lines, inproc) {
  if (!inproc.size) {
    return;
  }
  lines.push("## In-process calls (no wire contract)", "", inProcessExplanation(), "",
    "| Message | Producer → consumers | Deployable |", "|---|---|---|");
  sortedEntries(inproc).forEach(appendInProcessRow.bind(undefined, lines));
  lines.push("");
}

function inProcessExplanation() {
  return "These messages cross a context boundary in the model but not a process boundary in the " +
    "build: ddd-organise puts the producer and every consumer in one deployable, so the call " +
    "is a function call the compiler checks. They are listed so the omission is a decision on " +
    "the record, not a gap. Cover each with a code-level test against the producing module; if " +
    "one of them really is a seam, split the deployable in ddd-organise and re-run this step.";
}

function appendInProcessRow(lines, [mid, info]) {
  lines.push(`| \`${pyStr(mid)}\` | ${pyStr(info.producer)} → ${joinIds(info.consumers)} | \`${pyStr(info.deployable)}\` |`);
}

function appendSummary(lines, producerOf, entries) {
  entries.forEach(appendSummaryRow.bind(undefined, lines, producerOf));
  lines.push("");
}

function appendSummaryRow(lines, producerOf, entry) {
  lines.push(summaryRow(producerOf, entry));
}

function renderSections(A, entries, xp) {
  const parties = partySets(A);
  const producerOf = contractProducers(entries, xp);
  const place = contractPlacement(entries, producerOf, parties);
  return layoutSections(entries, parties.contexts, { producerOf, place, names: parties.names });
}

function appendContractSections(lines, A, dddDir, entries, xp) {
  const paths = { dddDir, manifest: asDict(get(A, "manifest")) };
  const sections = renderSections(A, entries, xp);
  appendSummary(lines, sections.producerOf, entries);
  contextSections(lines, sections, entries, paths);
  return sections.haveSection.size;
}

function renderPage(doc, A, dddDir) {
  const entries = asList(or(get(doc, "entries", []), [])).filter(isDict);
  const routes = crossParty(A);
  const lines = pageOpening(doc, asDict(get(A, "manifest")), relPrefix(A, dddDir));
  const contexts = appendContractSections(lines, A, dddDir, entries, routes.xp);
  appendInProcess(lines, routes.inproc);
  return { lines, count: entries.length, inProcess: routes.inproc.size, contexts };
}

function writeRender(outDir, page, print) {
  fs.mkdirSync(outDir, { recursive: true });
  const mdpath = path.join(outDir, "contracts.md");
  fs.writeFileSync(mdpath, page.lines.join("\n").trimEnd() + "\n");
  print(`render: wrote ${mdpath} — ${page.count} contract(s) across ${page.contexts} context section(s)` +
    (page.inProcess ? `, ${page.inProcess} in-process call(s) listed` : ""));
}

export function cmdRender(a, dddDir, print) {
  const A = loadWorkspace(dddDir);
  const outDir = path.join(dddDir, "10-contracts");
  const doc = loadRenderDocument(path.join(outDir, "contracts.json"));
  writeRender(outDir, renderPage(doc, A, dddDir), print);
  return 0;
}

export function main(argv, ctx) {
  return runVerb({ argv, ctx, verb: "render", options: {}, usage: USAGE, body: cmdRender });
}
