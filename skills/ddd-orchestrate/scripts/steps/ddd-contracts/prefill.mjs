import fs from "node:fs";
import path from "node:path";
import {
  DELIVERIES, ENTITY_STATUS, FOLDER, IoError, KINDS, PATTERNS, VIAS, asDict, asList, canvasRelationship,
  channelNames, chooseVia, crossParty, discoverLookup, exists, findRelationship, firstPattern, get,
  glossaryAnchor, has, isDict, ljust, loadJson, loadJsonOrNull, loadWorkspace, or, partySets, payloadName,
  propertyNames, pyDumps, pyStr, relPrefix, runVerb, saveJson, sortedEntries, strip, teamsOwning, titlecase,
  truthy, uniq, wrapperPattern,
} from "./lib.mjs";

const USAGE = "[ddd_dir] [--mode {interactive,auto}] [--depth {light,standard,deep}] [--no-schema-refresh]";
const OPTIONS = {
  "--mode": { dest: "mode", choices: ["interactive", "auto"] },
  "--depth": { dest: "depth", choices: ["light", "standard", "deep"] },
  "--no-schema-refresh": { dest: "no_schema_refresh", flag: true },
};

const ENUMS = { kind: KINDS, entityStatus: ENTITY_STATUS, pattern: PATTERNS, delivery: DELIVERIES, via: VIAS };

export function isFilled(v) {
  if (v === null || v === undefined) return false;
  if (typeof v === "string") return Boolean(strip(v)) && !v.includes("TODO");
  if (Array.isArray(v)) return v.length > 0 && v.some(isFilled);
  return true;
}

export function mergeEntry(old, nu) {
  for (const [k, v] of Object.entries(nu)) {
    if (k === "provenance") old[k] = v;
    else if (has(ENUMS, k) && !ENUMS[k].includes(get(old, k)) && ENUMS[k].includes(v)) old[k] = v;
    else if (!has(old, k) || !isFilled(get(old, k))) old[k] = v;
  }
  const known = new Map();
  for (const c of [{ via: get(nu, "via") }, ...asList(get(nu, "channels")), ...asList(get(old, "channels"))]) {
    if (!isDict(c) || !VIAS.includes(get(c, "via"))) continue;
    if (!known.has(c.via)) known.set(c.via, {});
    const target = known.get(c.via);
    for (const [k, v] of Object.entries(c)) if (v !== null && v !== undefined) target[k] = v;
  }
  known.delete(get(old, "via"));
  if (known.size) old.channels = [...known.values()];
  else delete old.channels;
  return old;
}

function draftEntry(info, A, rel, names, externals, actors) {
  const contexts = new Set(names.keys());
  const { producer, consumers } = info;
  const d = or(discoverLookup(A, info.id), {});
  const domain = contexts.has(producer) ? producer : (consumers.find((c) => contexts.has(c)) ?? "TODO");
  const rid = findRelationship(A, producer, consumers);
  const ext = uniq([producer, ...consumers].filter((p) => externals.has(p)));
  const hum = uniq([producer, ...consumers].filter((p) => actors.has(p)));
  let relPattern = null;
  if (truthy(rid)) {
    const r = asList(get(asDict(get(A, "decompose")), "relationships")).find((x) => isDict(x) && get(x, "id") === rid) ?? {};
    relPattern = get(r, "pattern");
  }
  let pattern = firstPattern(get(info, "pattern"));
  if (!truthy(pattern) && ext.length) pattern = wrapperPattern(A, domain, ext[0]);
  if (!truthy(pattern) && hum.length) pattern = or(firstPattern(canvasRelationship(A, domain, hum[0])), "open-host-service");
  pattern = or(pattern, or(firstPattern(relPattern), "TODO"));
  const wePublish = ext.length > 0 && !externals.has(producer) && ["published-language", "open-host-service"].includes(pattern);
  const inherited = ext.length > 0 && !wePublish;
  const owners = inherited ? ext : or(teamsOwning(A, [domain]), ["TODO"]);
  const reviewers = or(teamsOwning(A, [producer, ...consumers].filter((c) => contexts.has(c))), ["TODO"]);
  const [via, otherChannels] = chooseVia(info);
  const semantics = truthy(get(info, "idempotency")) ? [info.idempotency] : ["TODO"];
  const entry = {
    id: info.id,
    kind: or(get(info, "kind"), "TODO"),
    name: or(get(info, "name"), or(get(d, "name"), titlecase(info.id))),
    description: or(get(info, "description"), or(strip(pyStr(or(get(d, "description"), ""))), "TODO")),
    entityStatus: "Draft",
    version: "1.0",
    domain,
    owners,
    consumers,
    reviewers,
    pattern,
    delivery: or(get(info, "delivery"), "TODO"),
    via,
    schema: `${rel}/10-contracts/schemas/${info.id}.schema.json`,
    example: `${rel}/10-contracts/examples/${info.id}.json`,
    semantics,
    termsOfUse: "TODO",
    glossary: or(glossaryAnchor(A, rel, domain, names), `${rel}/glossary.md`),
    provenance: { connect: info.id, relationship: rid, flows: info.flows },
  };
  if (otherChannels.length) entry.channels = otherChannels;
  if (inherited) entry.inherited = true;
  if (inherited) entry.direction = externals.has(producer) ? "inbound" : "outbound";
  if (hum.length) entry.client = hum[0];
  return entry;
}

function companionPath(outDir, mid, suffix, kind) {
  const [sub, ext] = kind === "schema" ? ["schemas", ".schema.json"] : ["examples", ".json"];
  return path.join(outDir, sub, `${mid}.${suffix}${ext}`);
}

function schemaSkeleton(rel, sid, title, desc, props) {
  return {
    $schema: "https://json-schema.org/draft/2020-12/schema",
    $id: `${rel}/10-contracts/schemas/${sid}.schema.json`,
    title,
    description: desc,
    type: "object",
    additionalProperties: false,
    required: [],
    properties: Object.fromEntries(props.map(([n, p]) => [n, { description: propSeed(n, p) }])),
  };
}

function propSeed(name, raw) {
  return strip(pyStr(raw)) === name ? "TODO" : `TODO — connect payload notation: ${pyStr(raw)}`;
}

const namedProps = (raw) => raw.map((p) => [payloadName(p), p]).filter(([n]) => truthy(n));

function loadPrefillWorkspace(dddDir) {
  const A = loadWorkspace(dddDir);
  const missing = ["connect", "define"].filter(missingInput.bind(undefined, A));
  if (missing.length) {
    throw missingInputsError(missing);
  }
  return A;
}

function missingInput(A, step) {
  return !has(A, step);
}

function inputPath(step) {
  return `${FOLDER[step]}/${step}.json`;
}

function missingInputsError(missing) {
  return new IoError(`error: missing required input(s): ${missing.map(inputPath).join(", ")} ` +
    `— run ddd-${missing[0]} first`);
}

function prepareOutput(outDir) {
  fs.mkdirSync(path.join(outDir, "schemas"), { recursive: true });
  fs.mkdirSync(path.join(outDir, "examples"), { recursive: true });
  return path.join(outDir, "contracts.json");
}

function prefillInputs(A, rel) {
  const steps = ["connect", "define", "organise", "decompose", "discover"];
  const inputs = steps.filter(has.bind(undefined, A)).map(inputPath);
  const glossary = get(A, "glossary_text") !== null ? ["glossary.md"] : [];
  return inputs.concat(glossary).map(relativeInput.bind(undefined, rel));
}

function relativeInput(rel, file) {
  return `${rel}/${file}`;
}

function readPrefillJson(file) {
  let doc;
  try {
    doc = loadJson(file);
  } catch (e) {
    throw new IoError(`error: invalid JSON in ${file}: ${e.message}`);
  }
  return doc;
}

function freshDocument(inputs, manifest, a) {
  const mode = or(a.mode, or(get(manifest, "mode"), "auto"));
  const depth = or(a.depth, or(get(manifest, "depth"), "standard"));
  return { schema_version: 1, step: "contracts", produced_by: "ddd-contracts",
    produced_at: "1970-01-01T00:00:00Z", mode, depth, inputs,
    assumptions: [], open_questions: [], entries: [] };
}

function keepDocument(doc, inputs) {
  doc.inputs = inputs;
  ["assumptions", "open_questions", "entries"].forEach(defaultList.bind(undefined, doc));
  return doc;
}

function defaultList(doc, key) {
  if (!has(doc, key)) {
    doc[key] = [];
  }
  return doc;
}

function prefillDocument(cpath, A, rel, a) {
  const inputs = prefillInputs(A, rel);
  const doc = exists(cpath) ? readPrefillJson(cpath) : null;
  return doc === null ? freshDocument(inputs, get(A, "manifest"), a) : keepDocument(doc, inputs);
}

function keyedEntry(entry) {
  return [get(entry, "id"), entry];
}

function anyDraft(xp, entry) {
  return xp.has(get(entry, "id"));
}

function unmatchedDraft(xp, entry) {
  return !anyDraft(xp, entry);
}

function mergeDrafts(docEntries, xp, A, rel) {
  const byId = new Map(docEntries.map(keyedEntry));
  const entries = [...xp.values()].map(materializeDraft.bind(undefined, A, rel, partySets(A), byId));
  const unmatched = docEntries.filter(unmatchedDraft.bind(undefined, xp));
  return draftTotals(entries, unmatched, byId.size - new Set(unmatched.map(entryId)).size);
}

function draftTotals(entries, unmatched, keptN) {
  return { entries: entries.concat(unmatched), newN: entries.length - keptN, keptN, unmatched: unmatched.length };
}

function entryId(entry) {
  return get(entry, "id");
}

function materializeDraft(A, rel, parties, byId, info) {
  const draft = draftEntry(info, A, rel, parties.names, parties.externals, parties.actors);
  const old = byId.get(info.id);
  return old === undefined ? draft : mergeEntry(old, draft);
}

function newProperty(have, [name]) {
  return !have.has(name);
}

function addProperties(schema, properties) {
  const target = asDict(get(schema, "properties"));
  properties.forEach(seedProperty.bind(undefined, target));
  schema.properties = target;
}

function seedProperty(target, [name, raw]) {
  target[name] = { description: propSeed(name, raw) };
}

function schemaRefreshAvailable(schema, noRefresh) {
  return isDict(schema) && !noRefresh;
}

function refreshSchema(spath, props, noRefresh) {
  const schema = loadJsonOrNull(spath);
  return schemaRefreshAvailable(schema, noRefresh) ? addMissingProperties(spath, props, schema) : 0;
}

function addMissingProperties(spath, props, schema) {
  const have = propertyNames(schema);
  const added = props.filter(newProperty.bind(undefined, have));
  if (!added.length) {
    return 0;
  }
  addProperties(schema, added);
  saveJson(spath, schema);
  return added.length;
}

function queryDescription(desc, mid, payload) {
  const answer = isFilled(desc) ? desc : draftAnswer(payload.props);
  return payload.params.length ? describeQueryRequest(answer, mid) : answer;
}

function draftAnswer(props) {
  return props.length ? "TODO — describe the answer this query returns."
    : "TODO — design the response payload; connect does not carry it.";
}

function describeQueryRequest(desc, mid) {
  const text = pyStr(desc);
  const punctuation = text && !".!?".includes(text.slice(-1)) ? "." : "";
  return `${text}${punctuation} The caller's parameters are their own contract: schemas/${mid}.request.schema.json.`;
}

function todoValue([name]) {
  return [name, "TODO"];
}

function writeExampleStub(epath, props, fallback) {
  if (exists(epath)) {
    return 0;
  }
  const stub = Object.fromEntries(props.map(todoValue));
  saveJson(epath, Object.keys(stub).length ? stub : { TODO: fallback });
  return 1;
}

function writePrimarySchema(files, settings, mid, entry, payload) {
  const spath = path.join(settings.outDir, "schemas", `${mid}.schema.json`);
  if (exists(spath)) {
    files.refreshed += refreshSchema(spath, payload.props, settings.noRefresh);
    return;
  }
  saveJson(spath, primarySkeleton(settings.rel, mid, entry, payload));
  files.schemas++;
}

function primarySkeleton(rel, mid, entry, payload) {
  const description = or(get(entry, "description"), "TODO");
  const desc = payload.isQuery ? queryDescription(description, mid, payload) : description;
  return schemaSkeleton(rel, mid, or(get(entry, "name"), titlecase(mid)), desc, payload.props);
}

function companionSpec(isQuery, params, response) {
  if (isQuery) {
    return params.length ? requestSpec(params) : null;
  }
  return truthy(response) ? responseSpec(response) : null;
}

function requestSpec(params) {
  return { suffix: "request", props: namedProps(params), desc: "What the caller sends. Named in connect as this query's payload." };
}

function responseSpec(response) {
  return { suffix: "response", props: namedProps(asList(response)),
    desc: "What the producer sends back. Part of this contract, not a separate message." };
}

function writeCompanion(files, settings, mid, name, spec) {
  saveCompanionSchema(files, settings, mid, name, spec);
  const epath = companionPath(settings.outDir, mid, spec.suffix, "example");
  files.examples += writeExampleStub(epath, spec.props, `replace with a realistic ${spec.suffix}`);
}

function saveCompanionSchema(files, settings, mid, name, spec) {
  const spath = companionPath(settings.outDir, mid, spec.suffix, "schema");
  if (exists(spath)) {
    return;
  }
  saveJson(spath, companionSkeleton(settings.rel, mid, name, spec));
  files.schemas++;
}

function companionSkeleton(rel, mid, name, spec) {
  return schemaSkeleton(rel, `${mid}.${spec.suffix}`, `${name} (${spec.suffix})`, spec.desc, spec.props);
}

function payloadSpec(A, mid, entry, info) {
  const isQuery = get(entry, "kind") === "query";
  const params = [...asList(or(info.payload, []))];
  const raw = isQuery
    ? [...asList(or(info.response_payload, []))]
    : or(info.payload, [...asList(or(get(or(discoverLookup(A, mid), {}), "data"), []))]);
  return { isQuery, params, props: namedProps(raw) };
}

function writePayloadFiles(files, settings, mid, entry, info) {
  const payload = payloadSpec(settings.workspace, mid, entry, info);
  writePrimarySchema(files, settings, mid, entry, payload);
  files.examples += writePrimaryExample(settings.outDir, mid, payload);
  writePayloadCompanion(files, settings, mid, entry, companionSpec(payload.isQuery, payload.params, info.response_payload));
}

function writePayloadCompanion(files, settings, mid, entry, companion) {
  const name = or(get(entry, "name"), titlecase(mid));
  return companion ? writeCompanion(files, settings, mid, name, companion) : undefined;
}

function writePrimaryExample(outDir, mid, payload) {
  const epath = path.join(outDir, "examples", `${mid}.json`);
  const fallback = payload.isQuery ? "replace with a realistic response payload" : "replace with realistic values";
  return writeExampleStub(epath, payload.props, fallback);
}

function entryForId(mid, entry) {
  return get(entry, "id") === mid;
}

function writePayloads(xp, entries, settings) {
  const files = { schemas: 0, examples: 0, refreshed: 0 };
  for (const [mid, info] of xp) {
    writePayloadFiles(files, settings, mid, entries.find(entryForId.bind(undefined, mid)), info);
  }
  return files;
}

function printDraftRows(print, entries, xp) {
  entries.filter(anyDraft.bind(undefined, xp)).map(draftRow.bind(undefined, xp)).forEach(printLine.bind(undefined, print));
}

function printLine(print, line) {
  print(line);
}

function draftRow(xp, e) {
  const id = get(e, "id");
  const parties = routeParties(xp.get(id).producer, asList(get(e, "consumers")));
  return `  ${ljust(pyStr(id), 16)} ${ljust(pyStr(get(e, "kind")), 8)} ${ljust(parties, 32)} ` +
    `${ljust(pyStr(get(e, "pattern")), 22)} ${draftTransport(e)}${draftTags(e)}`;
}

function draftTags(e) {
  const inherited = truthy(get(e, "inherited")) ? "  [inherited]" : "";
  const direction = truthy(get(e, "direction")) ? `  [${pyStr(e.direction)} external]` : "";
  const client = truthy(get(e, "client")) ? `  [client: ${pyStr(e.client)}]` : "";
  return inherited + direction + client;
}

function draftTransport(e) {
  const also = truthy(get(e, "channels")) ? ` (+ ${channelNames(e.channels)})` : "";
  return `${pyStr(get(e, "delivery"))} via ${pyStr(get(e, "via"))}${also}`;
}

function routeParties(producer, consumers) {
  return `${pyStr(producer)} → ${consumers.map(pyStr).join(", ")}`;
}

function printInternalRow(print, [mid, info]) {
  print(`  ${ljust(pyStr(mid), 24)} ${routeParties(info.producer, info.consumers)}   [in ${pyStr(info.deployable)}]`);
}

function printInProcess(print, inproc) {
  if (!inproc.size) {
    return;
  }
  print(`in-process, so deliberately NOT drafted (${inproc.size}): organise puts producer and every ` +
    "consumer in one deployable, so the call compiles and a versioned wire schema would invent " +
    "a seam the build does not have. Cover each with a code-level test, or split the deployable " +
    "in ddd-organise if the seam is real:");
  sortedEntries(inproc).forEach(printInternalRow.bind(undefined, print));
}

function isFlowOnly([, info]) {
  return info.source === "flow";
}

function messageKey([mid]) {
  return mid;
}

function printFlowOnly(print, xp) {
  const flowOnly = [...xp].filter(isFlowOnly).map(messageKey);
  if (!flowOnly.length) {
    return;
  }
  print("flow-only (no connect.messages[] entry, so no payload/delivery/contract from upstream): " +
    `${flowOnly.join(", ")} — design them here and log an open question owned by ddd-connect ` +
    "asking for them in the catalogue");
}

function primaryChannel(entries, mid) {
  return get(entries.find(entryForId.bind(undefined, mid)), "via");
}

function isPrimaryNote(primary, channel) {
  return isDict(channel) && get(channel, "via") === primary && truthy(get(channel, "note"));
}

function hasSeedHint(entries, [mid, info]) {
  const hasText = truthy(get(info, "idempotency")) || truthy(get(info, "description"));
  return hasText || asList(info.channels).some(isPrimaryNote.bind(undefined, primaryChannel(entries, mid)));
}

function printPrimaryNote(print, mid, primary, channel) {
  print(`  [${mid}] connect's note on the primary transport (${pyStr(primary)}) has no field ` +
    `of its own — put it in description or semantics: ${pyStr(channel.note)}`);
}

function printSeededMessage(print, entries, [mid, info]) {
  const desc = get(info, "description");
  const idempotency = get(info, "idempotency");
  printIf(print, truthy(desc), `  [${mid}] description: ${desc}`);
  printIf(print, truthy(idempotency), `  [${mid}] idempotency → semantics: ${idempotency}`);
  const primary = primaryChannel(entries, mid);
  asList(info.channels).filter(isPrimaryNote.bind(undefined, primary))
    .forEach(printPrimaryNote.bind(undefined, print, mid, primary));
}

function printIf(print, condition, line) {
  return condition ? print(line) : undefined;
}

function printSeededHints(print, xp, entries) {
  const seeded = [...xp].filter(hasSeedHint.bind(undefined, entries));
  printIf(print, seeded.length, "judgement hints — what connect already carries (seeded into the entry; sharpen it, never drop it):");
  seeded.forEach(printSeededMessage.bind(undefined, print, entries));
}

function entryDomain(entry) {
  return get(entry, "domain");
}

function collectDecisions(decisions, handling, canvas) {
  const ctx = get(canvas, "context");
  const items = get(canvas, "business_decisions");
  if (handling.has(ctx) && truthy(items)) {
    decisions.set(ctx, items);
  }
}

function contextDecisions(A, entries, xp) {
  const handling = new Set(entries.filter(anyDraft.bind(undefined, xp)).map(entryDomain));
  const decisions = new Map();
  asList(get(get(A, "define"), "canvases")).filter(isDict).forEach(collectDecisions.bind(undefined, decisions, handling));
  return decisions;
}

function printDecision(print, context, decision) {
  print(`  [${pyStr(context)}] ${pyStr(decision)}`);
}

function printContextDecisions(print, decisions, context) {
  asList(decisions).forEach(printDecision.bind(undefined, print, context));
}

function printDecisionHints(print, A, entries, xp) {
  const decisions = contextDecisions(A, entries, xp);
  printIf(print, decisions.size,
    "judgement hints — the handling context's business decisions (define.json); pick the ones that constrain each message:");
  decisions.forEach(printContextDecisions.bind(undefined, print));
}

function printDraftTotals(print, cpath, draft, files) {
  print(`prefill: ${cpath} — ${draft.entries.length} entrie(s) (${draft.newN} new, ${draft.keptN} merged, ` +
    `${draft.unmatched} without a cross-party match), ${files.schemas} schema skeleton(s), ` +
    `${files.examples} example stub(s), ${files.refreshed} propertie(s) added to existing schemas`);
}

function printPrefillHints(print, entries, routes, A) {
  printDraftRows(print, entries, routes.xp);
  printInProcess(print, routes.inproc);
  printFlowOnly(print, routes.xp);
  printSeededHints(print, routes.xp, entries);
  printDecisionHints(print, A, entries, routes.xp);
  printRemainingWork(print, entries);
}

function countTodos(total, entry) {
  return total + pyDumps(entry, { ensureAscii: false }).split("TODO").length - 1;
}

function printRemainingWork(print, entries) {
  const todo = entries.reduce(countTodos, 0);
  print("left to fill (judgement): field types/formats/required-ness in schemas/, example values, " +
    `description, semantics, termsOfUse — ${todo} TODO marker(s) in entries; then ddd contracts render + check`);
}

function writeDraft(a, settings, cpath, xp) {
  const { workspace, rel } = settings;
  const doc = prefillDocument(cpath, workspace, rel, a);
  const draft = mergeDrafts(asList(get(doc, "entries", [])).filter(isDict), xp, workspace, rel);
  doc.entries = draft.entries;
  saveJson(cpath, doc);
  return draft;
}

function writePrefill(a, settings, print) {
  const routes = crossParty(settings.workspace);
  const cpath = prepareOutput(settings.outDir);
  const draft = writeDraft(a, settings, cpath, routes.xp);
  const files = writePayloads(routes.xp, draft.entries, settings);
  printDraftTotals(print, cpath, draft, files);
  printPrefillHints(print, draft.entries, routes, settings.workspace);
}

export function cmdPrefill(a, dddDir, print) {
  const workspace = loadPrefillWorkspace(dddDir);
  writePrefill(a, { workspace, rel: relPrefix(workspace, dddDir), outDir: path.join(dddDir, "10-contracts"),
    noRefresh: a.no_schema_refresh }, print);
  return 0;
}

export function main(argv, ctx) {
  return runVerb({ argv, ctx, verb: "prefill", options: OPTIONS, usage: USAGE, body: cmdPrefill });
}
