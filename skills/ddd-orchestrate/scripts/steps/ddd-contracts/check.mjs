import fs from "node:fs";
import path from "node:path";
import { checkSchema, hasConditional, vocabProblems } from "../../lib/jsonschema.mjs";
import {
  COMPANIONS, DELIVERIES, ENTITY_STATUS, IoError, KINDS, LIST_KEYS, MARK_RE, PATTERNS, REQUIRED_KEYS, Report,
  SYNC_VIAS, VIAS, asDict, asList, crossParty, entriesHash, exists, get, glossaryHeadings, has, ids, isDict,
  isKebab, loadJson, loadWorkspace, or, partySets, pyDumps, pyIn, pyRepr, pyStr, readText, resolvePath,
  runVerb, slug, sorted, sortedEntries, strip, truthy,
} from "./lib.mjs";

const USAGE = "[ddd_dir] [--strict] [--json]";
const OPTIONS = {
  "--strict": { dest: "strict", flag: true },
  "--json": { dest: "json", flag: true },
};

const scanTodo = (text) => (text || "").includes("TODO");
const joinIds = (xs) => asList(xs).map(pyStr).join(", ");
const blank = (v) => v === null || v === undefined || v === "" || (Array.isArray(v) && v.length === 0);

function verifySchemaFile(rep, eid, label, spath, sdisp) {
  if (scanTodo(readText(spath))) rep.err(`[${eid}] ${label}schema ${sdisp} still contains TODO`);
  let schema;
  try {
    schema = loadJson(spath);
  } catch (ex) {
    rep.err(`[${eid}] ${label}schema ${sdisp} is not valid JSON: ${ex.message}`);
    return null;
  }
  if (!isDict(schema)) {
    rep.err(`[${eid}] ${label}schema ${sdisp} is not an object`);
    return null;
  }
  const probs = [];
  vocabProblems(schema, "schema", probs);
  for (const x of probs) rep.err(`[${eid}] ${label}${sdisp} ${x}`);
  if (get(schema, "type") !== "object") {
    rep.warn(`[${eid}] ${label}schema root type is '${pyStr(get(schema, "type"))}' — a payload is usually an object`);
  }
  const props = or(get(schema, "properties"), {});
  if (truthy(props) && !truthy(get(schema, "required"))) {
    rep.warn(`[${eid}] ${label}schema has properties but required is empty — is really nothing mandatory?`);
  }
  if (!has(schema, "additionalProperties")) {
    rep.warn(`[${eid}] ${label}schema does not set additionalProperties — close the payload (false) or open it deliberately`);
  }
  for (const [k, sub] of Object.entries(asDict(props))) {
    if (isDict(sub) && !["type", "enum", "const", "$ref", "anyOf", "oneOf", "allOf"].some((x) => has(sub, x))) {
      rep.warn(`[${eid}] ${label}property '${k}' has no type (and no enum/const/$ref) — the example check cannot constrain it`);
    }
  }
  return schema;
}

function verifyExampleFile(rep, eid, label, epath, edisp, schema) {
  if (scanTodo(readText(epath))) rep.err(`[${eid}] ${label}example ${edisp} still contains TODO`);
  let example;
  try {
    example = loadJson(epath);
  } catch (ex) {
    rep.err(`[${eid}] ${label}example ${edisp} is not valid JSON: ${ex.message}`);
    return;
  }
  if (isDict(schema)) {
    const probs = [];
    checkSchema(example, schema, "example", probs);
    for (const x of probs) rep.err(`[${eid}] ${label}example does not validate against its schema: ${x}`);
  }
}

function verifyInvalidFile(rep, eid, label, ipath, idisp, schema) {
  let cases;
  try {
    cases = loadJson(ipath);
  } catch (ex) {
    rep.err(`[${eid}] ${label}negative examples ${idisp} are not valid JSON: ${ex.message}`);
    return 0;
  }
  const shaped = Array.isArray(cases) && cases.length > 0 && cases.every((c) =>
    isDict(c) && typeof get(c, "why") === "string" && strip(c.why) && has(c, "payload"));
  if (!shaped) {
    rep.err(`[${eid}] ${label}${idisp} must be a non-empty list of ` +
      '{"why": "<the rule this payload breaks>", "payload": <the payload>} objects');
    return 0;
  }
  if (!isDict(schema)) return 0;
  cases.forEach((c, i) => {
    const probs = [];
    checkSchema(c.payload, schema, "payload", probs);
    if (!probs.length) {
      rep.err(`[${eid}] ${label}negative example ${i} ('${c.why}') VALIDATES against the schema — ` +
        "the rule is described but not encoded; use anyOf/oneOf/if/const/not so it actually fails");
    }
  });
  return cases.length;
}

function loadCheckDocument(rep, cpath) {
  return exists(cpath) ? parseCheckDocument(rep, cpath)
    : rep.err("10-contracts/contracts.json missing — run ddd contracts prefill first");
}

function parseCheckDocument(rep, cpath) {
  let doc;
  try {
    doc = loadJson(cpath);
  } catch (e) {
    rep.err(`invalid JSON in ${cpath}: ${e.message}`);
  }
  return doc;
}

function errorIf(rep, condition, message) {
  return condition ? rep.err(message) : undefined;
}

function warnIf(rep, condition, message) {
  return condition ? rep.warn(message) : undefined;
}

function inProcessNote([message, info]) {
  return `${message} (${info.producer} → ${joinIds(info.consumers)}, in ${info.deployable})`;
}

function reportInProcess(rep, inproc) {
  if (!inproc.size) {
    return;
  }
  const calls = sortedEntries(inproc).map(inProcessNote).join(", ");
  rep.note(`${inproc.size} message(s) stay inside one deployable, so no wire contract is demanded ` +
    "(cover them with code-level tests): " + calls);
}

function flowMessages(flow) {
  return asList(get(flow, "steps")).map(stepMessage);
}

function stepMessage(step) {
  return get(step, "message");
}

function connectReferences(connect) {
  const flows = get(connect, "flows");
  return {
    flowIds: new Set(ids(flows)),
    msgIds: new Set(ids(get(connect, "messages"))),
    flowMsgs: new Set(asList(flows).flatMap(flowMessages)),
  };
}

function partyReferences(A) {
  const { contexts, externals, actors } = partySets(A);
  const teams = ids(get(get(A, "organise"), "teams"));
  return { contexts, externals, actors, parties: new Set([...contexts, ...externals, ...actors]),
    knownOwner: new Set([...teams, ...externals]) };
}

function referenceIds(A) {
  const glossary = get(A, "glossary_text");
  return {
    ...partyReferences(A),
    ...connectReferences(A.connect),
    rels: new Set(ids(get(get(A, "decompose"), "relationships"))),
    glossaryRequired: glossary !== null,
    glossSlugs: new Set(glossaryHeadings(or(glossary, "")).map(slug)),
  };
}

function indexEntry(rep, byId, e) {
  const eid = get(e, "id");
  errorIf(rep, byId.has(eid), `duplicate entry id '${pyStr(eid)}'`);
  byId.set(eid, e);
}

function indexEntries(rep, entries) {
  const byId = new Map();
  entries.forEach(indexEntry.bind(undefined, rep, byId));
  return byId;
}

function requireCrossPartyEntries(rep, byId, xp) {
  xp.forEach(requireCrossPartyEntry.bind(undefined, rep, byId));
}

function requireCrossPartyEntry(rep, byId, info, mid) {
  const parties = `${info.producer} → ${joinIds(info.consumers)}`;
  errorIf(rep, !byId.has(mid), `cross-party message '${mid}' (${parties}) has no contract entry`);
}

function checkEntryFields(rep, e, eid, glossaryRequired) {
  REQUIRED_KEYS.forEach(checkRequired.bind(undefined, rep, e, eid));
  errorIf(rep, glossaryRequired && blank(get(e, "glossary")), `[${eid}] missing required field 'glossary'`);
  LIST_KEYS.forEach(checkStringList.bind(undefined, rep, e, eid));
  checkEnums(rep, e, eid);
  checkEntryFormat(rep, e, eid);
}

function checkRequired(rep, e, eid, key) {
  errorIf(rep, blank(get(e, key)), `[${eid}] missing required field '${key}'`);
}

function isBlankString(value) {
  return typeof value !== "string" || !strip(value);
}

function checkStringList(rep, e, eid, key) {
  const list = get(e, key);
  const malformed = list !== null && (!Array.isArray(list) || list.some(isBlankString));
  errorIf(rep, malformed, `[${eid}] ${key} must be a list of non-empty strings`);
}

function checkEnums(rep, e, eid) {
  const enums = [["kind", KINDS], ["entityStatus", ENTITY_STATUS], ["pattern", PATTERNS],
    ["delivery", DELIVERIES], ["via", VIAS]];
  enums.forEach(checkEnum.bind(undefined, rep, e, eid));
}

function checkEnum(rep, e, eid, [key, allowed]) {
  const value = get(e, key);
  errorIf(rep, value !== null && !pyIn(value, allowed), `[${eid}] ${key} '${pyStr(value)}' not in ${pyRepr(allowed)}`);
}

function checkEntryFormat(rep, e, eid) {
  const id = get(e, "id");
  const version = get(e, "version");
  const direction = get(e, "direction");
  warnIf(rep, truthy(id) && !isKebab(pyStr(id)), `[${eid}] id is not a kebab-case slug`);
  warnIf(rep, version !== null && !/^\d+\.\d+$/.test(pyStr(version)), `[${eid}] version '${pyStr(version)}' is not MAJOR.MINOR`);
  errorIf(rep, direction !== null && !["inbound", "outbound"].includes(direction), `[${eid}] direction '${pyStr(direction)}' is not inbound|outbound`);
}

function checkChannels(rep, e, eid) {
  const chans = get(e, "channels") ?? [];
  if (invalidChannels(chans)) {
    reportInvalidChannels(rep, eid);
    return;
  }
  const seenVia = new Set();
  chans.forEach(checkChannel.bind(undefined, rep, eid, get(e, "via"), seenVia));
}

function invalidChannels(chans) {
  return !Array.isArray(chans) || chans.some(invalidChannel);
}

function invalidChannel(channel) {
  return !isDict(channel) || !pyIn(get(channel, "via"), VIAS);
}

function reportInvalidChannels(rep, eid) {
  rep.err(`[${eid}] channels must be a list of {via, sync?, delivery?, note?} objects ` +
    `whose \`via\` is one of ${pyRepr(VIAS)} — a bare transport name drops what that ` +
    "channel promises (contract §4.9)");
}

function isExtraChannelKey(key) {
  return !["via", "sync", "delivery", "note"].includes(key);
}

function checkChannel(rep, eid, primary, seenVia, channel) {
  const via = channel.via;
  warnIf(rep, via === primary, `[${eid}] channels repeats the primary via '${via}'`);
  errorIf(rep, seenVia.has(via), `[${eid}] channels lists '${via}' twice`);
  seenVia.add(via);
  checkChannelFields(rep, eid, channel);
}

function checkChannelFields(rep, eid, channel) {
  const label = `[${eid}] channels[${channel.via}]`;
  const extra = Object.keys(channel).filter(isExtraChannelKey);
  errorIf(rep, extra.length, `${label}: unknown key(s) ${pyRepr(sorted(extra))}`);
  checkChannelDelivery(rep, label, get(channel, "delivery"));
  checkChannelSync(rep, label, get(channel, "sync"), channel.via);
}

function checkChannelDelivery(rep, label, delivery) {
  errorIf(rep, delivery !== null && !pyIn(delivery, DELIVERIES),
    `${label}.delivery '${pyStr(delivery)}' not in ${pyRepr(DELIVERIES)}`);
  warnIf(rep, delivery === null, `${label} has no delivery — a second transport is a ` +
    "second promise; say what this one guarantees or drop it");
}

function checkChannelSync(rep, label, sync, via) {
  errorIf(rep, sync !== null && typeof sync !== "boolean", `${label}.sync must be true or false`);
  warnIf(rep, truthy(sync) && !SYNC_VIAS.includes(via), `${label} is marked sync but '${via}' is not a synchronous transport`);
}

function checkEntryReferences(rep, e, eid, refs) {
  checkEntryParties(rep, e, eid, refs);
  checkEntryProvenance(rep, get(e, "provenance"), eid, refs);
}

function checkEntryParties(rep, e, eid, refs) {
  checkClient(rep, e, eid, refs.actors);
  const domain = get(e, "domain");
  errorIf(rep, refs.contexts.length && !refs.contexts.includes(domain),
    `[${eid}] domain '${pyStr(domain)}' is not a bounded context in decompose`);
  checkEntryOwners(rep, e, eid, refs.knownOwner);
  asList(get(e, "consumers")).forEach(checkConsumer.bind(undefined, rep, eid, refs.parties));
}

function checkClient(rep, e, eid, actors) {
  const client = get(e, "client");
  errorIf(rep, truthy(client) && actors.size && !actors.has(client), `[${eid}] client '${pyStr(client)}' is not a human actor`);
  warnIf(rep, get(e, "delivery") === "sync" && get(e, "via") === "file",
    `[${eid}] 'sync via file' contradicts itself — make the synchronous channel primary ` +
    "(the file transfer goes in channels[]) or say the delivery is not sync");
  errorIf(rep, scanTodo(pyDumps(e, { ensureAscii: false })), `[${eid}] entry still contains TODO`);
}

function checkEntryOwners(rep, e, eid, known) {
  checkOwnerField(rep, e, eid, known, "owners");
  checkOwnerField(rep, e, eid, known, "reviewers");
}

function checkOwnerField(rep, e, eid, known, role) {
  const subject = `[${eid}] ${role}`;
  asList(get(e, role)).forEach(checkKnownOwner.bind(undefined, rep, subject, known));
}

function checkKnownOwner(rep, subject, known, owner) {
  errorIf(rep, known.size && !known.has(owner), `${subject}: unknown id '${pyStr(owner)}' (not an organise team or an external system)`);
}

function checkConsumer(rep, eid, parties, consumer) {
  errorIf(rep, parties.size && !parties.has(consumer), `[${eid}] consumers: unknown id '${pyStr(consumer)}' (not a context, actor or external system)`);
}

function checkEntryProvenance(rep, pv, eid, refs) {
  const pvConnect = get(pv, "connect");
  const knownMessage = refs.msgIds.has(pvConnect) || refs.flowMsgs.has(pvConnect);
  errorIf(rep, truthy(pvConnect) && !knownMessage, `[${eid}] provenance.connect '${pyStr(pvConnect)}' not found in connect messages/flows`);
  const pvRel = get(pv, "relationship");
  errorIf(rep, pvRel !== null && refs.rels.size && !refs.rels.has(pvRel), `[${eid}] provenance.relationship '${pyStr(pvRel)}' not in decompose relationships`);
  asList(get(pv, "flows")).forEach(checkFlowReference.bind(undefined, rep, eid, refs.flowIds));
}

function checkFlowReference(rep, eid, flows, flow) {
  errorIf(rep, flows.size && !flows.has(flow), `[${eid}] provenance.flows: unknown flow '${pyStr(flow)}'`);
}

function checkEntryRouting(rep, e, eid, routes, refs) {
  const message = routes.xp.get(eid);
  if (message) {
    checkRouteMessage(rep, e, eid, message, refs.actors);
  } else {
    reportUnmatchedRoute(rep, eid, routes.inproc.get(eid));
  }
  checkExternalOwner(rep, e, eid, refs.externals);
  checkGlossary(rep, get(e, "glossary"), eid, refs.glossSlugs);
}

function reportUnmatchedRoute(rep, eid, internal) {
  const warning = internal ? inProcessWarning(internal.deployable)
    : "has no matching cross-party message in connect — set entityStatus Deprecated " +
      "and record it in the envelope's deprecated[], or re-run ddd-connect";
  rep.warn(`[${eid}] ${warning}`);
}

function inProcessWarning(unit) {
  return "producer and consumers all sit inside deployable " +
    `'${pyStr(unit)}' (organise), so this call never crosses a process ` +
    "boundary — a wire contract invents a seam the build does not have. Cover it with a " +
    "code-level test instead, or split the deployable in ddd-organise if the seam is real";
}

function checkRouteMessage(rep, e, eid, message, actors) {
  checkConsumers(rep, eid, get(e, "consumers"), message.consumers);
  const parties = [message.producer, ...message.consumers];
  warnIf(rep, parties.some(actors.has.bind(actors)) && !truthy(get(e, "client")),
    `[${eid}] a human actor is on one end but no 'client' is named`);
  warnIf(rep, truthy(get(e, "inherited")) && !truthy(get(e, "direction")),
    `[${eid}] inherited but 'direction' (inbound = their message arriving, outbound = a call we make) is unset`);
}

function checkConsumers(rep, eid, actual, expected) {
  const differs = pyRepr(sorted(asList(actual))) !== pyRepr(sorted(expected));
  warnIf(rep, differs, `[${eid}] consumers ${pyRepr(actual)} differ from connect's ${pyRepr(expected)} — drift? ` +
    "(prefill keeps filled fields; align by hand or deliberately diverge)");
}

function checkExternalOwner(rep, e, eid, externals) {
  const inh = truthy(get(e, "inherited"));
  const extOwner = asList(get(e, "owners")).some(externals.has.bind(externals));
  warnIf(rep, inh && externals.size && !extOwner, `[${eid}] inherited is true but no owner is an external system`);
  warnIf(rep, !inh && extOwner, `[${eid}] an external system owns this contract — should it be inherited: true?`);
}

function checkGlossary(rep, glossary, eid, anchors) {
  const ref = pyStr(glossary);
  const hash = ref.indexOf("#");
  if (!truthy(glossary) || hash === -1) {
    return;
  }
  const anchor = ref.slice(hash + 1);
  warnIf(rep, anchors.size && !anchors.has(anchor), `[${eid}] glossary anchor '#${anchor}' not found in glossary.md`);
}

function resolvePayloadFile(rep, eid, paths, kind, ref) {
  const file = resolvePath(ref, paths.dddDir, paths.manifest);
  const found = file && exists(file);
  errorIf(rep, !found, `[${eid}] ${kind} file '${pyStr(ref)}' not found`);
  return found ? file : null;
}

function checkEntryPayload(rep, e, eid, paths) {
  const schema = primarySchema(rep, eid, paths, get(e, "schema"));
  primaryExample(rep, eid, paths, get(e, "example"), schema);
  checkNegativeExamples(rep, eid, paths.outDir, { label: "", invalid: `examples/${pyStr(eid)}.invalid.json` }, schema);
  COMPANIONS.forEach(checkCompanion.bind(undefined, rep, eid, paths.outDir));
}

function primarySchema(rep, eid, paths, ref) {
  const file = resolvePayloadFile(rep, eid, paths, "schema", ref);
  return file ? verifySchemaFile(rep, eid, "", file, pyStr(ref)) : null;
}

function primaryExample(rep, eid, paths, ref, schema) {
  const file = resolvePayloadFile(rep, eid, paths, "example", ref);
  return file ? verifyExampleFile(rep, eid, "", file, pyStr(ref), schema) : undefined;
}

function checkCompanion(rep, eid, outDir, type) {
  const files = companionFiles(eid, type);
  const schema = companionSchema(rep, eid, outDir, files);
  if (schema === undefined) {
    return;
  }
  companionExample(rep, eid, outDir, files, schema);
  checkNegativeExamples(rep, eid, outDir, files, schema);
}

function companionFiles(eid, type) {
  const stem = `${eid}.${type}`;
  return {
    label: `${type} `,
    schema: `schemas/${stem}.schema.json`,
    example: `examples/${stem}.json`,
    invalid: `examples/${stem}.invalid.json`,
  };
}

function companionSchema(rep, eid, outDir, files) {
  const file = path.join(outDir, files.schema);
  if (exists(file)) {
    return verifySchemaFile(rep, eid, files.label, file, files.schema);
  }
  errorIf(rep, exists(path.join(outDir, files.example)),
    `[${eid}] ${files.example} exists but ${files.schema} does not — an example nothing validates proves nothing`);
  return undefined;
}

function companionExample(rep, eid, outDir, files, schema) {
  const file = path.join(outDir, files.example);
  if (exists(file)) {
    return verifyExampleFile(rep, eid, files.label, file, files.example, schema);
  }
  rep.err(`[${eid}] ${files.schema} has no ${files.example} to validate it`);
}

function checkNegativeExamples(rep, eid, outDir, payload, schema) {
  const count = countNegativeExamples(rep, eid, payload, schema, outDir);
  warnIf(rep, hasConditional(schema) && !count,
    `[${eid}] ${payload.label}schema encodes a conditional rule but has no ` +
    `${payload.invalid} — add a payload the rule must reject, so a later edit cannot quietly loosen it`);
}

function countNegativeExamples(rep, eid, payload, schema, outDir) {
  const file = path.join(outDir, payload.invalid);
  return exists(file) ? verifyInvalidFile(rep, eid, payload.label, file, payload.invalid, schema) : 0;
}

function checkOrphans(rep, outDir, byId) {
  checkOrphanFiles(rep, outDir, byId, "schemas", ".schema.json");
  checkOrphanFiles(rep, outDir, byId, "examples", ".json");
}

function checkOrphanFiles(rep, outDir, byId, sub, suffix) {
  const dir = path.join(outDir, sub);
  if (!(exists(dir) && fs.statSync(dir).isDirectory())) {
    return;
  }
  sorted(fs.readdirSync(dir)).forEach(checkOrphanFile.bind(undefined, rep, byId, sub, suffix));
}

function stripSuffix(stem, suffix) {
  return stem.endsWith(suffix) ? stem.slice(0, -suffix.length) : stem;
}

function checkOrphanFile(rep, byId, sub, suffix, file) {
  if (!file.endsWith(suffix)) {
    return;
  }
  const stem = [suffix, ".invalid", ".request", ".response"].reduce(stripSuffix, file);
  warnIf(rep, !byId.has(stem), `${sub}/${file} has no contract entry — orphan file`);
}

function checkRenderMarker(rep, outDir, doc) {
  const md = readText(path.join(outDir, "contracts.md"));
  return md === null ? rep.err("10-contracts/contracts.md missing — run ddd contracts render (never hand-write it)")
    : checkRenderHash(rep, MARK_RE.exec(md), doc);
}

function checkRenderHash(rep, mark, doc) {
  if (!mark) {
    rep.err("contracts.md has no generated marker — hand-written? run ddd contracts render");
    return;
  }
  const expected = entriesHash(get(doc, "entries", []), get(doc, "plain_words"));
  errorIf(rep, mark[1] !== expected,
    "contracts.md is stale — entries[] or plain_words changed since the last render; run ddd contracts render");
}

function checkEntries(rep, doc, A, paths) {
  const entries = asList(or(get(doc, "entries", []), [])).filter(isDict);
  const routes = crossParty(A);
  reportInProcess(rep, routes.inproc);
  checkListedEntries(rep, entries, routes, paths, referenceIds(A));
  checkRenderMarker(rep, paths.outDir, doc);
  return { entries: entries.length, messages: routes.xp.size };
}

function checkListedEntries(rep, entries, routes, paths, refs) {
  const byId = indexEntries(rep, entries);
  requireCrossPartyEntries(rep, byId, routes.xp);
  entries.forEach(checkEntry.bind(undefined, rep, paths, routes, refs));
  checkOrphans(rep, paths.outDir, byId);
}

function checkEntry(rep, paths, routes, refs, e) {
  const eid = or(get(e, "id"), "?");
  checkEntryFields(rep, e, eid, refs.glossaryRequired);
  checkChannels(rep, e, eid);
  checkEntryReferences(rep, e, eid, refs);
  checkEntryRouting(rep, e, eid, routes, refs);
  checkEntryPayload(rep, e, eid, paths);
}

function checkWorkspace(rep, dddDir) {
  const A = loadWorkspace(dddDir);
  if (!has(A, "connect")) {
    throw new IoError(`error: 05-connect/connect.json not found under ${dddDir}`);
  }
  const outDir = path.join(dddDir, "10-contracts");
  const doc = loadCheckDocument(rep, path.join(outDir, "contracts.json"));
  const paths = { dddDir, outDir, manifest: asDict(get(A, "manifest")) };
  return doc === undefined ? { entries: 0, messages: 0 } : checkEntries(rep, doc, A, paths);
}

export function cmdCheck(a, dddDir, print) {
  const rep = new Report();
  const counts = checkWorkspace(rep, dddDir);
  return finish(rep, a, counts.entries, counts.messages, print);
}

function finish(rep, a, nEntries, nMsgs, print) {
  const ok = !rep.errors.length && !(a.strict && rep.warnings.length);
  if (a.json) {
    print(pyDumps({ ok, entries: nEntries, cross_party_messages: nMsgs, errors: rep.errors, warnings: rep.warnings }, { indent: 2 }));
    return ok ? 0 : 1;
  }
  print(`contracts check: ${nEntries} entrie(s) against ${nMsgs} cross-party message(s)`);
  for (const m of rep.errors) print(`  e ${m}`);
  for (const m of rep.warnings) print(`  w ${m}`);
  for (const m of rep.notes) print(`  i ${m}`);
  print(`${rep.errors.length} error(s), ${rep.warnings.length} warning(s)`);
  print("RESULT: " + (ok ? "OK" : "FAIL"));
  return ok ? 0 : 1;
}

export function main(argv, ctx) {
  return runVerb({ argv, ctx, verb: "check", options: OPTIONS, usage: USAGE, body: cmdCheck });
}
