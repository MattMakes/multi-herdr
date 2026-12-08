import fs from "node:fs";
import path from "node:path";
import { checkSchemaCore, loadSchema } from "./jsonschema.mjs";
import { writeJson } from "./manifest.mjs";
import { FOLDER, STEPS, loadJson } from "./workspace.mjs";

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

function mergeKeyed(name, key, partials) {
  const byKey = new Map();
  const errors = [];
  for (const item of partials.flatMap((p) => list(p, name))) {
    const prior = byKey.get(item[key]);
    if (prior === undefined) byKey.set(item[key], item);
    else if (stableJson(prior) !== stableJson(item)) errors.push(`${name}: 2 contexts give '${item[key]}' different content`);
  }
  const items = [...byKey.values()].sort((a, b) => compareText(a[key], b[key]));
  return { items, errors };
}

function uniqueErrors(step, items) {
  const key = SPECS[step].unique;
  const seen = new Map();
  const errors = [];
  for (const item of items) {
    if (seen.has(item[key])) errors.push(`${SPECS[step].target}[].${key}: '${item[key]}' is claimed by both '${seen.get(item[key])}' and '${item.context ?? item.domain}'`);
    else seen.set(item[key], item.context ?? item.domain);
  }
  return errors;
}

function sharedField(field, partials, base) {
  const stated = [...new Set(partials.map((p) => p[field]).filter((v) => v !== undefined))];
  if (stated.length > 1) return { errors: [`${field}: the context partials state different values: ${stated.join(", ")}`] };
  if (stated.length === 1) return { value: stated[0], errors: [] };
  return { value: base[field], errors: [] };
}

function upstreamInputs(dddDir, step, rel) {
  return STEPS.slice(0, STEPS.indexOf(step))
    .filter((s) => fs.existsSync(path.join(dddDir, FOLDER[s], `${s}.json`)))
    .map((s) => `${rel}/${FOLDER[s]}/${s}.json`);
}

function baseDocument(dddDir, step, manifest) {
  const existing = loadJson(path.join(dddDir, canonicalRel(step)));
  if (isDict(existing)) return existing;
  const rel = String(manifest?.ddd_dir ?? "ddd");
  const base = { schema_version: 1, step, produced_by: `ddd-${step}`, mode: manifest?.mode, depth: manifest?.depth, inputs: upstreamInputs(dddDir, step, rel) };
  if (step === "code") Object.assign(base, { scaffold: { generated: false }, handoff: { plan_path: `${rel}/${FOLDER.code}/implementation-plan.md` } });
  return base;
}

function qualityAttributes(base, partials, contexts) {
  const kept = list(base, "quality_attributes").filter((q) => !contexts.includes(q.context));
  const seen = new Set();
  const isNew = (q) => !seen.has(stableJson(q)) && seen.add(stableJson(q));
  return [...kept, ...partials.flatMap((p) => list(p, "quality_attributes"))].filter(isNew);
}

function envelopeFields(base, partials) {
  const fields = {};
  const errors = [];
  for (const [name, key] of Object.entries(ENVELOPE_KEYS)) {
    const merged = mergeKeyed(name, key, partials);
    errors.push(...merged.errors);
    if (merged.items.length || REQUIRED_ENVELOPE.includes(name) || base[name] === undefined) fields[name] = merged.items;
  }
  return { fields, errors };
}

function sharedFields(step, base, partials) {
  const fields = {};
  const errors = [];
  for (const field of SPECS[step].shared ?? []) {
    const r = sharedField(field, partials, base);
    errors.push(...r.errors);
    if (r.value !== undefined) fields[field] = r.value;
  }
  return { fields, errors };
}

const latest = (partials) => partials.map((p) => p.produced_at).sort(compareText).at(-1);

function assemble(dddDir, step, partials, up) {
  const base = baseDocument(dddDir, step, up.manifest);
  const items = partials.flatMap(SPECS[step].slice);
  const envelope = envelopeFields(base, partials);
  const shared = sharedFields(step, base, partials);
  const errors = [...uniqueErrors(step, items), ...envelope.errors, ...shared.errors];
  const doc = { ...base, ...envelope.fields, ...shared.fields, produced_at: latest(partials), [SPECS[step].target]: items };
  if (step === "define") doc.quality_attributes = qualityAttributes(base, partials, contextIds(up));
  return { doc, errors };
}

function partialFilesOnDisk(dddDir, step) {
  const dir = path.join(dddDir, stepFolder(step), "contexts");
  if (!fs.existsSync(dir)) return [];
  return fs.readdirSync(dir).filter((f) => f.endsWith(".json")).map((f) => f.slice(0, -".json".length));
}

function coverageErrors(dddDir, step, contexts) {
  const onDisk = partialFilesOnDisk(dddDir, step);
  const missing = contexts.filter((c) => !onDisk.includes(c));
  const extra = onDisk.filter((c) => !contexts.includes(c)).sort(compareText);
  const errors = [];
  if (missing.length) errors.push(`missing context partials: ${missing.join(", ")} (expected under ${stepFolder(step)}/contexts/)`);
  if (extra.length) errors.push(`${stepFolder(step)}/contexts/: partials for contexts that ${DECOMPOSE_FILE} does not list: ${extra.join(", ")}`);
  return errors;
}

function report(errors, io) {
  for (const e of errors) io.err(`error: ${e}\n`);
  return errors.length ? 1 : 0;
}

const missingDecompose = (dddDir) => [`${DECOMPOSE_FILE}: not found or not valid JSON under ${dddDir}`];

function runCheck(dddDir, step, ctx, io) {
  const up = loadUpstream(dddDir);
  if (!up.decompose) return report(missingDecompose(dddDir), io);
  const { errors } = checkPartial(dddDir, step, ctx, up);
  if (!errors.length) io.out(`ok: ${partialRel(step, ctx)}\n`);
  return report(errors, io);
}

function runMerge(dddDir, step, io) {
  const up = loadUpstream(dddDir);
  if (!up.decompose) return report(missingDecompose(dddDir), io);
  const contexts = contextIds(up);
  if (!contexts.length) return report([`${DECOMPOSE_FILE}: no bounded_contexts[] to merge`], io);
  const coverage = coverageErrors(dddDir, step, contexts);
  if (coverage.length) return report(coverage, io);
  const checks = contexts.map((c) => checkPartial(dddDir, step, c, up));
  const checkErrs = checks.flatMap((c) => c.errors);
  if (checkErrs.length) return report(checkErrs, io);
  const { doc, errors } = assemble(dddDir, step, checks.map((c) => c.partial), up);
  if (errors.length) return report(errors, io);
  writeJson(path.join(dddDir, canonicalRel(step)), doc);
  io.out(`merged ${contexts.length} contexts into ${canonicalRel(step)}\n`);
  return 0;
}

function parseArgs(rest) {
  const args = { positional: [] };
  for (let i = 0; i < rest.length; i++) {
    const a = rest[i];
    if (a === "-h" || a === "--help") args.help = true;
    else if (a === "--context") args.context = rest[++i];
    else if (a.startsWith("--context=")) args.context = a.slice("--context=".length);
    else if (a.startsWith("-")) args.unknown = a;
    else args.positional.push(a);
  }
  return args;
}

function usageProblem(verb, args) {
  if (args.unknown) return `unrecognized argument: ${args.unknown}`;
  if (args.positional.length !== 1) return "expected exactly 1 <ddd-dir>";
  if (verb === "check-context" && !args.context) return "--context <ctx> is required";
  return null;
}

const io = { out: (s) => process.stdout.write(s), err: (s) => process.stderr.write(s) };

export function main(argv) {
  const [step, verb, ...rest] = argv;
  if (!SPECS[step] || !USAGE[verb]) { io.err(`error: unknown fan-out command '${step} ${verb}'\n`); return 2; }
  const args = parseArgs(rest);
  if (args.help) { io.out(`${USAGE[verb]}\n`); return 0; }
  const problem = usageProblem(verb, args);
  if (problem) { io.err(`${USAGE[verb]}\nerror: ${problem}\n`); return 2; }
  const dddDir = path.resolve(args.positional[0]);
  if (verb === "merge") return runMerge(dddDir, step, io);
  return runCheck(dddDir, step, args.context, io);
}
