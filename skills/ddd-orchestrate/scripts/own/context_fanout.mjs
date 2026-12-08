import fs from "node:fs";
import path from "node:path";
import { checkSchemaCore, loadSchema } from "../lib/jsonschema.mjs";
import { writeJson } from "../lib/manifest.mjs";
import { FOLDER, STEPS, loadJson } from "../lib/workspace.mjs";

const UPSTREAM = ["understand", "discover", "decompose", "strategize", "connect", "organise"];
const DECOMPOSE_FILE = `${FOLDER.decompose}/decompose.json`;
const ENVELOPE_KEYS = { assumptions: "id", open_questions: "id", decisions: "id", notes_for_downstream: "id", deprecated: "id", coined_terms: "term" };
const REQUIRED_ENVELOPE = ["assumptions", "open_questions"];
const USAGE = {
  "check-context": "usage: ddd <define|code|contracts> check-context <ddd-dir> --context <ctx>",
  merge: "usage: ddd <define|code|contracts> merge <ddd-dir>",
};

const isDict = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
const list = (o, k) => (isDict(o) && Array.isArray(o[k]) ? o[k] : []);
const idsOf = (items, key = "id") => items.filter(isDict).map((x) => x[key]).filter((x) => x !== undefined && x !== null);
const compareText = (a, b) => (String(a) < String(b) ? -1 : String(a) > String(b) ? 1 : 0);
const stableJson = (v) => JSON.stringify(v, (_, x) => (isDict(x) ? Object.fromEntries(Object.entries(x).sort(([a], [b]) => compareText(a, b))) : x));
const stepFolder = (step) => FOLDER[step];
const partialRel = (step, ctx) => `${stepFolder(step)}/contexts/${ctx}.json`;
const canonicalRel = (step) => `${stepFolder(step)}/${step}.json`;

const stepFile = (dddDir, step) => path.join(dddDir, FOLDER[step], `${step}.json`);
const upstreamEntry = (dddDir) => (step) => [step, loadJson(stepFile(dddDir, step))];
const hasDocument = ([, doc]) => doc !== null;

function loadUpstream(dddDir) {
  const up = Object.fromEntries(UPSTREAM.map(upstreamEntry(dddDir)).filter(hasDocument));
  up.manifest = loadJson(path.join(dddDir, "manifest.json"));
  return up;
}

const contextIds = (up) => [...idsOf(list(up.decompose, "bounded_contexts"))].sort(compareText);

function parties(up) {
  return new Set([
    ...idsOf(list(up.decompose, "bounded_contexts")),
    ...idsOf(list(up.discover, "actors")),
    ...idsOf(list(up.discover, "external_systems")),
    ...idsOf(list(up.understand, "actors")),
    ...idsOf(list(up.connect, "parties")),
  ]);
}

function knownMessages(up) {
  return new Set([
    ...idsOf(list(up.connect, "messages")),
    ...idsOf(list(up.discover, "events")),
    ...idsOf(list(up.discover, "commands")),
  ]);
}

const isUnknown = (known) => (value) => !known.has(value);
const unknownRefMessage = (field, source) => (value) => `${field}: '${value}' is not in ${source}`;

function refErrors(field, values, known, source) {
  const unknown = known.size ? values.filter(isUnknown(known)) : [];
  return unknown.map(unknownRefMessage(field, source));
}

const PARTY_SOURCE = `${DECOMPOSE_FILE} bounded_contexts[] or an upstream party, actor or external system`;
const MESSAGE_SOURCE = `${FOLDER.connect}/connect.json messages[] or ${FOLDER.discover}/discover.json events[]/commands[]`;

function collaborationErrors(at, collaboration, pts, msgs) {
  const collaborator = refErrors(`${at}.collaborator`, [collaboration.collaborator], pts, PARTY_SOURCE);
  const messages = refErrors(`${at}.messages`, idsOf(list(collaboration, "messages")), msgs, MESSAGE_SOURCE);
  return [...collaborator, ...messages];
}

const collaborationErrorsOn = (side, pts, msgs) => (collaboration, i) => collaborationErrors(`canvas.${side}[${i}]`, collaboration, pts, msgs);
const sideErrors = (canvas, pts, msgs) => (side) => list(canvas, side).flatMap(collaborationErrorsOn(side, pts, msgs));

function collaboratorErrors(canvas, up) {
  const pts = parties(up);
  const msgs = knownMessages(up);
  return ["inbound", "outbound"].flatMap(sideErrors(canvas, pts, msgs));
}

const contextWithIndex = (q, i) => [q.context, i];
const isForeignQuality = (ctx) => ([c]) => c !== ctx && c !== "system";
const foreignQualityMessage = (ctx) => ([c, i]) => `quality_attributes[${i}].context: '${c}' is not '${ctx}' or 'system'`;

function qualityAttributeErrors(partial, ctx) {
  const tagged = list(partial, "quality_attributes").map(contextWithIndex);
  return tagged.filter(isForeignQuality(ctx)).map(foreignQualityMessage(ctx));
}

function defineErrors(partial, ctx, up) {
  const own = partial.canvas.context === ctx ? [] : [`canvas.context: '${partial.canvas.context}' is not '${ctx}'`];
  return [...own, ...collaboratorErrors(partial.canvas, up), ...qualityAttributeErrors(partial, ctx)];
}

const ORGANISE_FILE = `${FOLDER.organise}/organise.json`;
const hasId = (id) => (item) => item.id === id;

function placementErrors(found, deployable, ctx) {
  const missing = `context_spec.deployable: '${deployable}' is not in ${ORGANISE_FILE} deployables[]`;
  const misplaced = `context_spec.deployable: '${deployable}' does not place '${ctx}' in ${ORGANISE_FILE}`;
  return !found ? [missing] : list(found, "contexts").includes(ctx) ? [] : [misplaced];
}

function deployableErrors(spec, ctx, up) {
  const deployables = list(up.organise, "deployables");
  const found = deployables.find(hasId(spec.deployable));
  return deployables.length ? placementErrors(found, spec.deployable, ctx) : [];
}

const discoverSource = (kind) => `${FOLDER.discover}/discover.json ${kind}[]`;

function aggregateRefErrors(at, aggregate, commands, events) {
  const commandErrors = refErrors(`${at}.commands`, list(aggregate, "commands"), commands, discoverSource("commands"));
  const eventErrors = refErrors(`${at}.events`, list(aggregate, "events"), events, discoverSource("events"));
  return [...commandErrors, ...eventErrors];
}

const aggregateErrorsOf = (commands, events) => (aggregate, i) => aggregateRefErrors(`context_spec.aggregates[${i}]`, aggregate, commands, events);

function aggregateErrors(spec, up) {
  const commands = new Set(idsOf(list(up.discover, "commands")));
  const events = new Set(idsOf(list(up.discover, "events")));
  return list(spec, "aggregates").flatMap(aggregateErrorsOf(commands, events));
}

function codeErrors(partial, ctx, up) {
  const spec = partial.context_spec;
  const own = spec.context === ctx ? [] : [`context_spec.context: '${spec.context}' is not '${ctx}'`];
  return [...own, ...deployableErrors(spec, ctx, up), ...aggregateErrors(spec, up)];
}

function entryErrors(entry, i, ctx, up) {
  const domain = entry.domain === ctx ? [] : [`entries[${i}].domain: '${entry.domain}' belongs to another context; only entries whose domain is '${ctx}' go here`];
  const messages = new Set(idsOf(list(up.connect, "messages")));
  return [
    ...domain,
    ...refErrors(`entries[${i}].provenance.connect`, [entry.provenance.connect], messages, `${FOLDER.connect}/connect.json messages[]`),
    ...refErrors(`entries[${i}].consumers`, list(entry, "consumers"), parties(up), "any upstream party"),
  ];
}

const contractsErrors = (partial, ctx, up) => list(partial, "entries").flatMap((e, i) => entryErrors(e, i, ctx, up));

const SPECS = {
  define: { slice: (p) => [p.canvas], target: "canvases", refs: defineErrors, unique: "context" },
  code: { slice: (p) => [p.context_spec], target: "contexts", refs: codeErrors, unique: "module_path", shared: ["language", "framework", "architecture_style"] },
  contracts: { slice: (p) => list(p, "entries"), target: "entries", refs: contractsErrors, unique: "id" },
};

function parsePartial(file, rel) {
  let read;
  try {
    read = { partial: JSON.parse(fs.readFileSync(file, "utf8")), errors: [] };
  } catch (e) {
    read = { errors: [`${rel}: invalid JSON: ${e.message}`] };
  }
  return read;
}

const readPartial = (file, rel) => (fs.existsSync(file) ? parsePartial(file, rel) : { errors: [`${rel}: file not found`] });

function schemaErrors(step, partial) {
  const probs = [];
  checkSchemaCore(partial, loadSchema(`contexts/${step}-context`), "partial", probs);
  return probs;
}

function contentErrors(step, partial, ctx, up) {
  const own = partial.context === ctx ? [] : [`context: '${partial.context}' is not '${ctx}'`];
  return [...own, ...SPECS[step].refs(partial, ctx, up)];
}

function partialErrors(step, partial, ctx, up) {
  const shape = schemaErrors(step, partial);
  return shape.length ? shape : contentErrors(step, partial, ctx, up);
}

const inFile = (rel) => (error) => `${rel}: ${error}`;

function checkFile(dddDir, rel, step, ctx, up) {
  const read = readPartial(path.join(dddDir, rel), rel);
  const errors = read.errors.length ? read.errors : partialErrors(step, read.partial, ctx, up).map(inFile(rel));
  return { partial: read.partial, errors };
}

function checkPartial(dddDir, step, ctx, up) {
  const unknown = { errors: [`${DECOMPOSE_FILE}: bounded_contexts[] has no context '${ctx}'`] };
  return contextIds(up).includes(ctx) ? checkFile(dddDir, partialRel(step, ctx), step, ctx, up) : unknown;
}

const listOf = (name) => (doc) => list(doc, name);
const byField = (key) => (a, b) => compareText(a[key], b[key]);
const keepFirst = (key) => (byKey, item) => (byKey.has(item[key]) ? byKey : byKey.set(item[key], item));
const firstByKey = (key, items) => items.reduce(keepFirst(key), new Map());
const differsFromFirst = (first, key) => (item) => stableJson(first.get(item[key])) !== stableJson(item);
const conflictMessage = (name, key) => (item) => `${name}: 2 contexts give '${item[key]}' different content`;

function mergeKeyed(name, key, partials) {
  const all = partials.flatMap(listOf(name));
  const first = firstByKey(key, all);
  const errors = all.filter(differsFromFirst(first, key)).map(conflictMessage(name, key));
  return { items: [...first.values()].sort(byField(key)), errors };
}

const ownerOf = (item) => item.context ?? item.domain;
const isNotFirst = (first, key) => (item) => first.get(item[key]) !== item;
const claimMessage = (first, key, target) => (item) => `${target}[].${key}: '${item[key]}' is claimed by both '${ownerOf(first.get(item[key]))}' and '${ownerOf(item)}'`;

function uniqueErrors(step, items) {
  const { unique, target } = SPECS[step];
  const first = firstByKey(unique, items);
  return items.filter(isNotFirst(first, unique)).map(claimMessage(first, unique, target));
}

const fieldOf = (field) => (doc) => doc[field];
const isDefined = (value) => value !== undefined;
const statedValues = (field, partials) => [...new Set(partials.map(fieldOf(field)).filter(isDefined))];

function sharedField(field, partials, base) {
  const stated = statedValues(field, partials);
  const conflict = { errors: [`${field}: the context partials state different values: ${stated.join(", ")}`] };
  return stated.length > 1 ? conflict : { value: stated.length ? stated[0] : base[field], errors: [] };
}

const hasStepFile = (dddDir) => (step) => fs.existsSync(stepFile(dddDir, step));
const inputPath = (rel) => (step) => `${rel}/${FOLDER[step]}/${step}.json`;

function upstreamInputs(dddDir, step, rel) {
  const earlier = STEPS.slice(0, STEPS.indexOf(step));
  return earlier.filter(hasStepFile(dddDir)).map(inputPath(rel));
}

const codeHandoff = (rel) => ({ scaffold: { generated: false }, handoff: { plan_path: `${rel}/${FOLDER.code}/implementation-plan.md` } });

function freshDocument(dddDir, step, manifest) {
  const rel = String(manifest?.ddd_dir ?? "ddd");
  const base = { schema_version: 1, step, produced_by: `ddd-${step}`, mode: manifest?.mode, depth: manifest?.depth, inputs: upstreamInputs(dddDir, step, rel) };
  return step === "code" ? { ...base, ...codeHandoff(rel) } : base;
}

function baseDocument(dddDir, step, manifest) {
  const existing = loadJson(path.join(dddDir, canonicalRel(step)));
  return isDict(existing) ? existing : freshDocument(dddDir, step, manifest);
}

const isOutside = (contexts) => (q) => !contexts.includes(q.context);
const isFirstSeen = (seen) => (q) => !seen.has(stableJson(q)) && seen.add(stableJson(q));

function qualityAttributes(base, partials, contexts) {
  const kept = list(base, "quality_attributes").filter(isOutside(contexts));
  const stated = partials.flatMap(listOf("quality_attributes"));
  return [...kept, ...stated].filter(isFirstSeen(new Set()));
}

const errorsOf = (result) => result.errors;
const mergeEnvelope = (partials) => ([name, key]) => ({ name, ...mergeKeyed(name, key, partials) });
const keepsEnvelope = (base) => (merged) => merged.items.length || REQUIRED_ENVELOPE.includes(merged.name) || base[merged.name] === undefined;
const envelopeEntry = (merged) => [merged.name, merged.items];

function envelopeFields(base, partials) {
  const merged = Object.entries(ENVELOPE_KEYS).map(mergeEnvelope(partials));
  const fields = Object.fromEntries(merged.filter(keepsEnvelope(base)).map(envelopeEntry));
  return { fields, errors: merged.flatMap(errorsOf) };
}

const sharedFieldOf = (partials, base) => (field) => ({ field, ...sharedField(field, partials, base) });
const hasValue = (result) => result.value !== undefined;
const valueEntry = (result) => [result.field, result.value];

function sharedFields(step, base, partials) {
  const results = (SPECS[step].shared ?? []).map(sharedFieldOf(partials, base));
  const fields = Object.fromEntries(results.filter(hasValue).map(valueEntry));
  return { fields, errors: results.flatMap(errorsOf) };
}

const latest = (partials) => partials.map((p) => p.produced_at).sort(compareText).at(-1);

function mergedFields(step, base, partials) {
  const envelope = envelopeFields(base, partials);
  const shared = sharedFields(step, base, partials);
  return { fields: { ...envelope.fields, ...shared.fields }, errors: [...envelope.errors, ...shared.errors] };
}

const defineFields = (step, base, partials, up) => (step === "define" ? { quality_attributes: qualityAttributes(base, partials, contextIds(up)) } : {});

function stepFields(step, base, partials, up) {
  const items = partials.flatMap(SPECS[step].slice);
  const fields = { produced_at: latest(partials), [SPECS[step].target]: items, ...defineFields(step, base, partials, up) };
  return { fields, errors: uniqueErrors(step, items) };
}

function assemble(dddDir, step, partials, up) {
  const base = baseDocument(dddDir, step, up.manifest);
  const merged = mergedFields(step, base, partials);
  const own = stepFields(step, base, partials, up);
  return { doc: { ...base, ...merged.fields, ...own.fields }, errors: [...own.errors, ...merged.errors] };
}

const isJsonFile = (name) => name.endsWith(".json");
const withoutJson = (name) => name.slice(0, -".json".length);

function partialFilesOnDisk(dddDir, step) {
  const dir = path.join(dddDir, stepFolder(step), "contexts");
  return fs.existsSync(dir) ? fs.readdirSync(dir).filter(isJsonFile).map(withoutJson) : [];
}

const isNotIn = (values) => (value) => !values.includes(value);
const missingErrors = (missing, folder) => (missing.length ? [`missing context partials: ${missing.join(", ")} (expected under ${folder})`] : []);
const extraErrors = (extra, folder) => (extra.length ? [`${folder}: partials for contexts that ${DECOMPOSE_FILE} does not list: ${extra.join(", ")}`] : []);

function coverageErrors(dddDir, step, contexts) {
  const onDisk = partialFilesOnDisk(dddDir, step);
  const folder = `${stepFolder(step)}/contexts/`;
  const missing = missingErrors(contexts.filter(isNotIn(onDisk)), folder);
  return [...missing, ...extraErrors(onDisk.filter(isNotIn(contexts)).sort(compareText), folder)];
}

const errorLine = (error) => `error: ${error}\n`;

function report(errors, io) {
  io.err(errors.map(errorLine).join(""));
  return errors.length ? 1 : 0;
}

function printed(write, text, code) {
  write(text);
  return code;
}

const missingDecompose = (dddDir) => [`${DECOMPOSE_FILE}: not found or not valid JSON under ${dddDir}`];

function runCheck(dddDir, step, ctx, io) {
  const up = loadUpstream(dddDir);
  const errors = up.decompose ? checkPartial(dddDir, step, ctx, up).errors : missingDecompose(dddDir);
  const ok = errors.length ? "" : `ok: ${partialRel(step, ctx)}\n`;
  io.out(ok);
  return report(errors, io);
}

const NO_CONTEXTS = [`${DECOMPOSE_FILE}: no bounded_contexts[] to merge`];

function gateErrors(dddDir, step, up) {
  const contexts = contextIds(up);
  return !up.decompose ? missingDecompose(dddDir) : !contexts.length ? NO_CONTEXTS : coverageErrors(dddDir, step, contexts);
}

const checkOf = (dddDir, step, up) => (ctx) => checkPartial(dddDir, step, ctx, up);
const partialOf = (check) => check.partial;

function checkedPartials(dddDir, step, up) {
  const checks = contextIds(up).map(checkOf(dddDir, step, up));
  return { partials: checks.map(partialOf), errors: checks.flatMap(errorsOf) };
}

function writeMerged(dddDir, step, doc, count, io) {
  writeJson(path.join(dddDir, canonicalRel(step)), doc);
  return printed(io.out, `merged ${count} contexts into ${canonicalRel(step)}\n`, 0);
}

function mergeChecked(dddDir, step, up, io) {
  const checked = checkedPartials(dddDir, step, up);
  const merged = checked.errors.length ? checked : assemble(dddDir, step, checked.partials, up);
  return merged.errors.length ? report(merged.errors, io) : writeMerged(dddDir, step, merged.doc, checked.partials.length, io);
}

function runMerge(dddDir, step, io) {
  const up = loadUpstream(dddDir);
  const gate = gateErrors(dddDir, step, up);
  return gate.length ? report(gate, io) : mergeChecked(dddDir, step, up, io);
}

const isHelp = (word) => word === "-h" || word === "--help";
const wordKind = (word) => (isHelp(word) ? "help" : word === "--context" ? "context" : word.startsWith("--context=") ? "inlineContext" : word.startsWith("-") ? "unknown" : "positional");

const STORE_WORD = {
  help: (args) => { args.help = true; return 1; },
  context: (args, word, next) => { args.context = next; return 2; },
  inlineContext: (args, word) => { args.context = word.slice("--context=".length); return 1; },
  unknown: (args, word) => { args.unknown = word; return 1; },
  positional: (args, word) => { args.positional.push(word); return 1; },
};

const storeWord = (args, rest, i) => STORE_WORD[wordKind(rest[i])](args, rest[i], rest[i + 1]);

function parseArgs(rest) {
  const args = { positional: [] };
  let i = 0;
  while (i < rest.length) i += storeWord(args, rest, i);
  return args;
}

function usageProblem(verb, args) {
  const needsContext = verb === "check-context" && !args.context;
  return args.unknown ? `unrecognized argument: ${args.unknown}` : args.positional.length !== 1 ? "expected exactly 1 <ddd-dir>" : needsContext ? "--context <ctx> is required" : null;
}

const runVerb = (verb, dddDir, step, args, io) => (verb === "merge" ? runMerge(dddDir, step, io) : runCheck(dddDir, step, args.context, io));

function runCommand(step, verb, rest, io) {
  const args = parseArgs(rest);
  const problem = usageProblem(verb, args);
  const usage = `${USAGE[verb]}\n`;
  return args.help ? printed(io.out, usage, 0) : problem ? printed(io.err, `${usage}error: ${problem}\n`, 2) : runVerb(verb, path.resolve(args.positional[0]), step, args, io);
}

const isFanoutCommand = (step, verb) => Boolean(SPECS[step] && USAGE[verb]);

const io = { out: (s) => process.stdout.write(s), err: (s) => process.stderr.write(s) };

export function main(argv) {
  const [step, verb, ...rest] = argv;
  return isFanoutCommand(step, verb) ? runCommand(step, verb, rest, io) : printed(io.err, `error: unknown fan-out command '${step} ${verb}'\n`, 2);
}
