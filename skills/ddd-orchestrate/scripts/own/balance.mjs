import fs from "node:fs";
import path from "node:path";
import { FOLDER, loadJson, resolvePath } from "../lib/workspace.mjs";
import { checkSchemaCore, loadSchema } from "../lib/jsonschema.mjs";
import { now } from "../lib/manifest.mjs";

const USAGE = "usage: ddd balance draft|check|final <dir> [--out FILE] [--draft]";

const STRENGTH_SCORE = { intrusive: 4, functional: 3, model: 2, contract: 1 };
const DISTANCE_SCORE = { "same-module": 1, "other-module": 2, "other-deployable": 3, "other-team": 4 };
const SUBDOMAIN_RANK = { core: 3, supporting: 2, generic: 1 };
const VOLATILITY_OF_RANK = { 3: "high", 2: "low", 1: "low" };
const VOLATILITY_SCORES = { high: [3], low: [2, 1] };
const REMEDY_OWNER = { "lower-strength": "connect", "lower-distance": "organise", "merge-or-split": "decompose" };
const DECISION_KIND = { "lower-strength": "integration", "lower-distance": "topology", "merge-or-split": "boundary" };
const LOW_COHESION_OWNERS = ["decompose", "organise"];
const PATTERN_STRENGTH = {
  partnership: "functional",
  conformist: "model",
  "shared-kernel": "model",
  "anticorruption-layer": "contract",
  "open-host-service": "contract",
  "published-language": "contract",
  "customer-supplier": "contract",
};
const HIGH_DISTANCES = {
  "other-deployable": ["other-deployable", "other-team"],
  "other-module": ["other-module", "other-deployable", "other-team"],
};
const EVIDENCE_FIELDS = ["strength_evidence", "distance_evidence", "volatility_evidence"];
const BASELINE_PHRASES = [["frozen baseline", /frozen[- ]baseline/i], ["new violations", /new violations/i], ["shrink-only", /shrink[- ]only/i]];
const SCHEMA_LISTS = ["allOf", "anyOf", "oneOf", "prefixItems"];
const OWN_INTERNAL_KINDS = new Set(["aggregate", "entity"]);
const GATEWAY_TEXT = /\bACL\b|anticorruption|conformist/i;
const DRAFT_INPUTS = ["decompose", "strategize", "connect", "organise"];
const FINAL_INPUTS = ["balance", "define", "code", "contracts"];

const isDict = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
const asList = (v) => (Array.isArray(v) ? v : []);
const blank = (v) => typeof v !== "string" || v.trim() === "";
const pascal = (id) => String(id).split(/[^A-Za-z0-9]+/).filter(Boolean).map((w) => w[0].toUpperCase() + w.slice(1)).join("");
const stepFile = (dir, step) => path.join(dir, FOLDER[step], `${step}.json`);
const readStep = (dir, step) => loadJson(stepFile(dir, step)) ?? {};
const readSteps = (dir, steps) => Object.fromEntries(steps.map((s) => [s, readStep(dir, s)]));
const contextIds = (decompose) => new Set(asList(decompose.bounded_contexts).map((b) => b.id));
const label = (i) => `integrations[${i.id}]`;

export const thresholdFor = (count) => (count >= 2 ? "other-deployable" : "other-module");
export const isDistanceHigh = (threshold, distance) => asList(HIGH_DISTANCES[threshold]).includes(distance);
export const isStrengthHigh = (strength) => strength !== "contract";
export const scoreOf = (i) => i.strength_score * i.distance_score * i.volatility_score;

export function verdictOf(i) {
  const strong = isStrengthHigh(i.strength);
  const unbalanced = strong && i.distance_high && i.volatility === "high";
  const lowCohesion = !strong && !i.distance_high;
  return unbalanced ? "unbalanced" : (lowCohesion ? "low-cohesion" : "balanced");
}

const needsRemedy = (i) => i.verdict === "unbalanced" || (i.verdict === "low-cohesion" && i.volatility === "high");
const needsWarningNote = (i) => i.verdict === "low-cohesion" && i.volatility === "low";
const withId = (id) => (x) => x.id === id;
const idOf = (x) => x.id;
const isIn = (list) => (x) => list.includes(x);
const memberOf = (set) => (x) => set.has(x);
const problemIf = (failed, message) => (failed ? [message] : []);
const isFirstOfId = (item, n, list) => list.findIndex(withId(item.id)) === n;
const uniqueById = (list) => list.filter(isFirstOfId);

function pushTo(map, key, value) {
  map.set(key, [...(map.get(key) ?? []), value]);
}

const ownerEntries = (field) => (owner) => asList(owner[field]).map((c) => [c, owner.id]);
const ownerOf = (owners, field) => new Map(asList(owners).flatMap(ownerEntries(field)));

function topology(organise) {
  return { deployableOf: ownerOf(organise.deployables, "contexts"), teamOf: ownerOf(organise.teams, "owns_contexts") };
}

function distanceBetween(topo, a, b) {
  const placed = topo.deployableOf.has(a) && topo.deployableOf.has(b);
  const sameTeam = placed && topo.teamOf.get(a) === topo.teamOf.get(b);
  const sameDeployable = topo.deployableOf.get(a) === topo.deployableOf.get(b);
  return sameTeam ? (sameDeployable ? "other-module" : "other-deployable") : "other-team";
}

const DISTANCE_REASON = {
  "other-team": (a, b) => `organise: ${a} and ${b} have different owners, or one is an external system`,
  "other-module": (a, b, topo) => `organise: ${a} and ${b} both run in deployable ${topo.deployableOf.get(a)}`,
  "other-deployable": (a, b, topo) => `organise: ${a} runs in ${topo.deployableOf.get(a)}, ${b} runs in ${topo.deployableOf.get(b)}`,
};

function rateDistance(base, draftCtx) {
  const distance = distanceBetween(draftCtx.topo, base.upstream, base.downstream);
  return {
    distance,
    distance_score: DISTANCE_SCORE[distance],
    distance_high: isDistanceHigh(draftCtx.threshold, distance),
    distance_evidence: DISTANCE_REASON[distance](base.upstream, base.downstream, draftCtx.topo),
  };
}

const classificationEntry = (c) => [c.subdomain, c.type];
const subdomainTypes = (strategize) => new Map(asList(strategize.classifications).map(classificationEntry));
const rankOf = (types) => (subdomain) => SUBDOMAIN_RANK[types.get(subdomain)] ?? 0;
const hasRank = (rank) => (type) => SUBDOMAIN_RANK[type] === rank;

function contextRank(ctx, draftCtx) {
  const bc = asList(draftCtx.decompose.bounded_contexts).find(withId(ctx));
  const best = Math.max(0, ...asList(bc?.subdomains).map(rankOf(draftCtx.types)));
  return { best, type: Object.keys(SUBDOMAIN_RANK).find(hasRank(best)) };
}

function rateVolatility(base, draftCtx) {
  const ctx = draftCtx.contexts.has(base.upstream) ? base.upstream : base.downstream;
  const { best, type } = contextRank(ctx, draftCtx);
  if (!best) return { volatility: "high", volatility_score: 3, volatility_evidence: `strategize: ${ctx} has no classified subdomain, so it rates as volatile` };
  return { volatility: VOLATILITY_OF_RANK[best], volatility_score: best, volatility_evidence: `strategize: ${ctx} is ${type}` };
}

const sharesDb = (base) => base.mechanism === "shared-db" || base.viaDb;

function nonDbStrength(base) {
  const smelly = base.smell === "distributed-transaction";
  const strength = smelly ? "functional" : (PATTERN_STRENGTH[base.pattern] ?? "model");
  const why = smelly ? "concern smell distributed-transaction" : `pattern ${base.pattern} drafts as ${strength}`;
  return [strength, `${base.source_ref}: ${why}`];
}

const defaultStrength = (base) => (sharesDb(base) ? ["intrusive", `${base.source_ref}: the parties share a database`] : nonDbStrength(base));

function rateStrength(base) {
  const [strength, evidence] = defaultStrength(base);
  return { strength, strength_score: STRENGTH_SCORE[strength], strength_evidence: evidence, strength_confirmed: false };
}

const BASE_FIELDS = ["id", "source_ref", "upstream", "downstream", "pattern", "mechanism"];
const baseFields = (base) => Object.fromEntries(BASE_FIELDS.map((f) => [f, base[f]]));

function rate(base, draftCtx) {
  const rated = { ...baseFields(base), ...rateStrength(base), ...rateDistance(base, draftCtx), ...rateVolatility(base, draftCtx) };
  return { ...rated, verdict: verdictOf(rated), score: scoreOf(rated) };
}

const rateIn = (draftCtx) => (base) => rate(base, draftCtx);
const stepsOfFlow = (f) => asList(f.steps);
const flowSteps = (connect) => asList(connect.flows).flatMap(stepsOfFlow);
const stepsBetween = (connect, a, b) => flowSteps(connect)
  .filter((s) => (s.from === a && s.to === b) || (s.from === b && s.to === a));

function relationshipBase(r, connect) {
  const decided = asList(connect.integration_patterns).find((p) => p.relationship === r.id);
  return {
    id: r.id,
    source_ref: r.id,
    upstream: r.upstream,
    downstream: r.downstream,
    pattern: r.pattern ?? "undecided",
    mechanism: decided?.mechanism ?? "undecided",
    viaDb: stepsBetween(connect, r.upstream, r.downstream).some((s) => s.via === "db"),
  };
}

const isOpenConcern = (contexts) => (c) => c.status !== "resolved" && asList(c.contexts).filter((x) => contexts.has(x)).length >= 2;

function concernBase(c) {
  const [upstream, downstream] = c.contexts;
  return { id: c.id, source_ref: c.id, upstream, downstream, pattern: "coupling-concern", mechanism: "undecided", smell: c.smell };
}

const isExternalParty = (p) => p.kind === "external-system";

function externalIds(steps) {
  const fromDiscover = asList(steps.discover?.external_systems).map(idOf);
  const fromConnect = asList(steps.connect.parties).filter(isExternalParty).map(idOf);
  return new Set([...fromDiscover, ...fromConnect]);
}

const carries = (messageId) => (s) => s.message === messageId;
const messageVia = (connect, messageId) => flowSteps(connect).find(carries(messageId))?.via;
const pairWith = (exts) => (ctx) => exts.map((ext) => ({ ctx, ext }));

function externalPairs(m, contexts, externals) {
  const ends = [m.producer, ...asList(m.consumers)];
  const exts = ends.filter(memberOf(externals));
  return ends.filter(memberOf(contexts)).flatMap(pairWith(exts));
}

function externalBase(m, pair, connect) {
  return {
    id: `EXT-${pair.ctx}-${pair.ext}`, source_ref: m.id, upstream: pair.ext, downstream: pair.ctx,
    pattern: m.contract ?? "undecided",
    mechanism: messageVia(connect, m.id) ?? m.delivery ?? "undecided",
  };
}

const messageBases = (contexts, externals, connect) => (m) => externalPairs(m, contexts, externals).map((pair) => externalBase(m, pair, connect));

function externalBases(steps, contexts) {
  const bases = asList(steps.connect.messages).flatMap(messageBases(contexts, externalIds(steps), steps.connect));
  return uniqueById(bases);
}

function draftContext(steps) {
  const count = Math.max(1, Number(steps.organise.deployable_count) || asList(steps.organise.deployables).length || 1);
  return {
    count,
    threshold: thresholdFor(count),
    topo: topology(steps.organise),
    decompose: steps.decompose,
    types: subdomainTypes(steps.strategize),
    contexts: contextIds(steps.decompose),
  };
}

function remedyDecision(i, n, action) {
  const owner = REMEDY_OWNER[action];
  const options = [
    { id: "A", summary: `Apply ${action} in ${owner}.` },
    { id: "B", summary: "Keep the integration as it is and record why the coupling is safe." },
  ];
  const question = `How does ${owner} resolve the ${i.verdict} integration ${i.id} (${i.upstream} to ${i.downstream})?`;
  return { id: `D${n}`, question, kind: DECISION_KIND[action], options };
}

function remedyFor(i, n) {
  const action = i.verdict === "unbalanced" ? "lower-strength" : "merge-or-split";
  const owner = REMEDY_OWNER[action];
  const summary = `${i.id} is ${i.verdict} (score ${i.score}): ${action} through ${owner}.`;
  const remedy = { action, owner_step: owner, note_id: `N${n}`, decision_id: `D${n}`, summary };
  return { remedy, note: { id: `N${n}`, text: summary, for: [owner], kind: "boundary" } };
}

function warningNote(i, n) {
  return { id: `N${n}`, text: `${i.id} is low-cohesion with low volatility (score ${i.score}). No decision is needed.`, for: ["decompose"], kind: "risk" };
}

function remedyFollowUp(i, n) {
  const r = remedyFor(i, n);
  return { integration: { ...i, remedy: r.remedy }, notes: [r.note], decisions: [remedyDecision(i, n, r.remedy.action)] };
}

const warningFollowUp = (i, n) => ({ integration: { ...i, note_id: `N${n}` }, notes: [warningNote(i, n)], decisions: [] });
const plainFollowUp = (i) => ({ integration: i, notes: [], decisions: [] });

function followUpOf(i, n) {
  const make = needsRemedy(i) ? remedyFollowUp : (needsWarningNote(i) ? warningFollowUp : plainFollowUp);
  return make(i, n);
}

function attachFollowUp(acc, i) {
  const f = followUpOf(i, acc.notes.length + 1);
  acc.integrations.push(f.integration);
  acc.notes.push(...f.notes);
  acc.decisions.push(...f.decisions);
  return acc;
}

function envelope(manifest, inputs) {
  return {
    schema_version: 1,
    step: "balance",
    produced_by: "ddd-balance",
    produced_at: now(),
    mode: manifest?.mode ?? "interactive",
    depth: manifest?.depth ?? "standard",
    inputs: inputs.map((s) => `ddd/${FOLDER[s]}/${s}.json`),
    assumptions: [],
    open_questions: [],
  };
}

const relationshipBaseIn = (connect) => (r) => relationshipBase(r, connect);

function draftBases(steps, contexts) {
  return [
    ...asList(steps.decompose.relationships).map(relationshipBaseIn(steps.connect)),
    ...asList(steps.connect.coupling_concerns).filter(isOpenConcern(contexts)).map(concernBase),
    ...externalBases(steps, contexts),
  ];
}

const noFollowUps = () => ({ integrations: [], notes: [], decisions: [] });
const todoPlainWords = () => ({ what: "TODO", decided: "TODO", assumed: "TODO", riskiest: "TODO" });

export function draftBalance(steps, manifest) {
  const draftCtx = draftContext(steps);
  const rated = draftBases(steps, draftCtx.contexts).map(rateIn(draftCtx)).reduce(attachFollowUp, noFollowUps());
  return {
    ...envelope(manifest, DRAFT_INPUTS),
    plain_words: todoPlainWords(),
    deployable_count: draftCtx.count,
    distance_threshold: draftCtx.threshold,
    integrations: rated.integrations,
    notes_for_downstream: rated.notes,
    decisions: rated.decisions,
  };
}

function strengthScoreProblems(i) {
  const expected = STRENGTH_SCORE[i.strength];
  return problemIf(expected !== i.strength_score, `${label(i)}: strength_score ${i.strength_score} does not match strength ${i.strength} (${expected})`);
}

function distanceScoreProblems(i) {
  const expected = DISTANCE_SCORE[i.distance];
  return problemIf(expected !== i.distance_score, `${label(i)}: distance_score ${i.distance_score} does not match distance ${i.distance} (${expected})`);
}

function volatilityScoreProblems(i) {
  const allowed = asList(VOLATILITY_SCORES[i.volatility]);
  return problemIf(!allowed.includes(i.volatility_score), `${label(i)}: volatility_score ${i.volatility_score} does not match volatility ${i.volatility}`);
}

const scoreProblems = (i) => [...strengthScoreProblems(i), ...distanceScoreProblems(i), ...volatilityScoreProblems(i)];

function distanceHighProblems(i, high, threshold) {
  return problemIf(i.distance_high !== high, `${label(i)}: distance_high must be ${high} for distance ${i.distance} with distance_threshold ${threshold}`);
}

function verdictProblems(i, high) {
  const verdict = verdictOf({ ...i, distance_high: high });
  return problemIf(i.verdict !== verdict, `${label(i)}: verdict is ${i.verdict} but the balance rule gives ${verdict}`);
}

function productProblems(i) {
  const product = scoreOf(i);
  return problemIf(i.score !== product, `${label(i)}: score ${i.score} must equal strength_score x distance_score x volatility_score = ${product}`);
}

function derivedProblems(i, threshold) {
  const high = isDistanceHigh(threshold, i.distance);
  return [...distanceHighProblems(i, high, threshold), ...verdictProblems(i, high), ...productProblems(i)];
}

const isBlankIn = (i) => (field) => blank(i[field]);
const emptyFieldMessage = (i) => (field) => `${label(i)}: ${field} is empty`;
const UNCONFIRMED = "strength_confirmed is not true - review the drafted strength and confirm or override it with evidence";

function ratingProblems(i) {
  const empty = EVIDENCE_FIELDS.filter(isBlankIn(i)).map(emptyFieldMessage(i));
  return [...empty, ...problemIf(i.strength_confirmed !== true, `${label(i)}: ${UNCONFIRMED}`)];
}

export function integrationMath(i, threshold) {
  return [...scoreProblems(i), ...derivedProblems(i, threshold), ...ratingProblems(i)];
}

function countProblems(doc, organise) {
  const out = [];
  const expected = thresholdFor(doc.deployable_count);
  if (doc.distance_threshold !== expected) out.push(`distance_threshold is ${doc.distance_threshold} but deployable_count ${doc.deployable_count} gives ${expected}`);
  if (isDict(organise) && organise.deployable_count !== undefined && organise.deployable_count !== doc.deployable_count) {
    out.push(`deployable_count is ${doc.deployable_count} but 06-organise/organise.json says ${organise.deployable_count}`);
  }
  return out;
}

function addresseeProblems(i, note, owners) {
  const addressed = asList(note.for).some(isIn(owners));
  return problemIf(!addressed, `${label(i)}: note ${note.id} is not addressed to ${owners.join(" or ")}`);
}

function noteProblems(i, noteId, owners, notes) {
  const note = notes.find(withId(noteId));
  const missing = [`${label(i)}: note ${noteId} is missing from notes_for_downstream`];
  return note ? addresseeProblems(i, note, owners) : missing;
}

function openDecisionProblems(i, decision) {
  const chosen = decision.chosen !== undefined;
  return problemIf(chosen, `${label(i)}: decision ${decision.id} must stay open for DDD Gate 2, but it has chosen ${decision.chosen}`);
}

function decisionProblems(i, decisionId, decisions) {
  const decision = decisions.find(withId(decisionId));
  const missing = [`${label(i)}: decision ${decisionId} is missing from decisions`];
  return decision ? openDecisionProblems(i, decision) : missing;
}

function ownerProblems(i) {
  const r = i.remedy;
  const owner = REMEDY_OWNER[r.action];
  const out = r.owner_step === owner ? [] : [`${label(i)}: remedy action ${r.action} belongs to owner_step ${owner}, not ${r.owner_step}`];
  if (i.verdict === "low-cohesion" && !LOW_COHESION_OWNERS.includes(r.owner_step)) {
    out.push(`${label(i)}: a low-cohesion remedy must target decompose or organise, not ${r.owner_step}`);
  }
  return out;
}

function remedyProblems(i, doc) {
  if (!isDict(i.remedy)) return [`${label(i)}: verdict ${i.verdict} with ${i.volatility} volatility needs a remedy`];
  return [
    ...ownerProblems(i),
    ...noteProblems(i, i.remedy.note_id, [i.remedy.owner_step], asList(doc.notes_for_downstream)),
    ...decisionProblems(i, i.remedy.decision_id, asList(doc.decisions)),
  ];
}

function riskNoteProblems(i, notes) {
  const found = noteProblems(i, i.note_id, LOW_COHESION_OWNERS, notes);
  const kind = notes.find(withId(i.note_id))?.kind;
  return found.length ? found : problemIf(kind !== "risk", `${label(i)}: note ${i.note_id} must have kind risk`);
}

function warningNoteProblems(i, doc) {
  const missing = [`${label(i)}: low-cohesion with low volatility needs note_id naming a risk note for decompose or organise`];
  return blank(i.note_id) ? missing : riskNoteProblems(i, asList(doc.notes_for_downstream));
}

const noProblems = () => [];

function followUpProblems(i, doc) {
  const check = needsRemedy(i) ? remedyProblems : (needsWarningNote(i) ? warningNoteProblems : noProblems);
  return check(i, doc);
}

const sourceRefOf = (i) => i.source_ref;
const wantedRelationship = (r) => ["relationship", r.id];
const wantedConcern = (c) => ["coupling concern", c.id];
const isUncovered = (refs) => ([, id]) => !refs.has(id);
const uncoveredMessage = ([kind, id]) => `${kind} ${id} has no integration (no integrations[].source_ref names it)`;

function wantedSources(steps) {
  const contexts = contextIds(steps.decompose ?? {});
  return [
    ...asList(steps.decompose?.relationships).map(wantedRelationship),
    ...asList(steps.connect?.coupling_concerns).filter(isOpenConcern(contexts)).map(wantedConcern),
  ];
}

function coverageProblems(doc, steps) {
  const refs = new Set(asList(doc.integrations).map(sourceRefOf));
  return wantedSources(steps).filter(isUncovered(refs)).map(uncoveredMessage);
}

const isRepeatAt = (id, n, ids) => ids.indexOf(id) !== n;
const duplicateMessage = (id) => `integrations: duplicate id ${id}`;
const duplicateProblems = (doc) => asList(doc.integrations).map(idOf).filter(isRepeatAt).map(duplicateMessage);

const warningsOf = (doc) => asList(doc.integrations).filter(needsWarningNote)
  .map((i) => `${label(i)}: low-cohesion with low volatility (score ${i.score}); warning note ${i.note_id ?? "missing"}`);

const mathIn = (threshold) => (i) => integrationMath(i, threshold);
const followUpsIn = (doc) => (i) => followUpProblems(i, doc);

function run1DocProblems(doc, steps) {
  const integrations = asList(doc.integrations);
  const errors = [
    ...countProblems(doc, steps.organise),
    ...duplicateProblems(doc),
    ...coverageProblems(doc, steps),
    ...integrations.flatMap(mathIn(doc.distance_threshold)),
    ...integrations.flatMap(followUpsIn(doc)),
  ];
  return { errors, warnings: warningsOf(doc) };
}

const noRun1Doc = () => ({ errors: ["07-balance/balance.json is missing - run ddd balance draft"], warnings: [] });
export const run1Problems = (doc, steps) => (isDict(doc) ? run1DocProblems(doc, steps) : noRun1Doc());

function schemaProblems(doc, name, where) {
  const out = [];
  const schema = loadSchema(name);
  if (schema) checkSchemaCore(doc, schema, where, out);
  return out;
}

export function checkWorkspace(dddDir) {
  const doc = loadJson(stepFile(dddDir, "balance"));
  const schema = isDict(doc) ? schemaProblems(doc, "balance", "balance") : [];
  if (schema.length) return { errors: schema, warnings: [] };
  return run1Problems(doc, readSteps(dddDir, ["decompose", "connect", "organise"]));
}

const typeEntry = (ctx, kind) => (name) => ({ name, ctx, kind });
const isTypeName = (t) => typeof t.name === "string" && t.name !== "";

function aggregateTypes(ctx, a) {
  return [
    ...[...new Set([a.name, a.root_entity])].map(typeEntry(ctx, "aggregate")),
    ...asList(a.entities).map(typeEntry(ctx, "entity")),
    ...asList(a.value_objects).map(typeEntry(ctx, "value-object")),
    ...asList(a.events).map(pascal).map(typeEntry(ctx, "event")),
  ];
}

const aggregateTypesIn = (ctx) => (a) => aggregateTypes(ctx, a);
const contextTypes = (c) => asList(c.aggregates).flatMap(aggregateTypesIn(c.context));

function addTypeEntry(types, t) {
  pushTo(types, t.name, { ctx: t.ctx, kind: t.kind });
  return types;
}

export function domainTypes(code) {
  return asList(code.contexts).flatMap(contextTypes).filter(isTypeName).reduce(addTypeEntry, new Map());
}

const isSharedKernel = (r) => r.pattern === "shared-kernel";
const kernelKeys = (r) => [`${r.upstream}|${r.downstream}`, `${r.downstream}|${r.upstream}`];
const sharedKernels = (decompose) => new Set(asList(decompose.relationships).filter(isSharedKernel).flatMap(kernelKeys));

const refName = (ref) => String(ref).split("/").pop().replace(/(\.schema)?\.json$/, "");
const namesAt = (node) => [node.$ref && refName(node.$ref), node.title, node["x-type"], node["x-domain-type"]].filter((n) => typeof n === "string" && n);
const childField = (field, key) => (field ? `${field}.${key}` : key);
const refAt = (field) => (name) => ({ field, name });
const listAt = (node) => (key) => asList(node[key]);
const childSchemas = (node) => [node.items, node.additionalProperties, ...SCHEMA_LISTS.flatMap(listAt(node))];
const propertyEntries = (node) => Object.entries(isDict(node.properties) ? node.properties : {});
const propertyRefs = (field) => ([key, sub]) => typeRefs(sub, childField(field, key));
const childRefs = (field) => (sub) => typeRefs(sub, field);

function typeRefs(node, field) {
  if (!isDict(node)) return [];
  const here = namesAt(node).map(refAt(field || "(root)"));
  const properties = propertyEntries(node).flatMap(propertyRefs(field));
  const children = childSchemas(node).flatMap(childRefs(field));
  return [...here, ...properties, ...children];
}

const SCHEMA_VARIANTS = [".schema.json", ".request.schema.json", ".response.schema.json"];
const withStem = (stem) => (variant) => stem + variant;
const fileExists = (f) => fs.existsSync(f);
const schemaVariants = (main) => SCHEMA_VARIANTS.map(withStem(main.slice(0, -".schema.json".length))).filter(fileExists);

function contractSchemas(entry, dddDir, manifest) {
  const main = resolvePath(entry.schema, dddDir, manifest);
  const isSchemaJson = Boolean(main) && main.endsWith(".schema.json");
  return isSchemaJson ? schemaVariants(main) : [main].filter(Boolean);
}

function leakMessage(entry, ref, owner) {
  if (owner.ctx !== entry.domain) {
    return `contract ${entry.id}: field ${ref.field} carries domain type ${ref.name} of bounded context ${owner.ctx}`;
  }
  if (OWN_INTERNAL_KINDS.has(owner.kind)) {
    return `contract ${entry.id}: field ${ref.field} publishes the internal ${owner.kind} type ${ref.name} of ${owner.ctx} as a cross-context contract type`;
  }
  return null;
}

const fileTypeRefs = (f) => typeRefs(loadJson(f), "");
const isAllowedOwner = (entry, scan) => (owner) => !scan.kernels.has(`${entry.domain}|${owner.ctx}`);
const leakOf = (entry, ref) => (owner) => leakMessage(entry, ref, owner);
const refLeaks = (entry, scan) => (ref) => asList(scan.types.get(ref.name)).filter(isAllowedOwner(entry, scan)).map(leakOf(entry, ref));

function entryLeaks(entry, files, scan) {
  return files.flatMap(fileTypeRefs).flatMap(refLeaks(entry, scan)).filter(Boolean);
}

const contractLeaks = (dddDir, manifest, scan) => (entry) => entryLeaks(entry, contractSchemas(entry, dddDir, manifest), scan);

export function foreignTypeProblems(dddDir, steps, manifest) {
  const scan = { types: domainTypes(steps.code), kernels: sharedKernels(steps.decompose) };
  return asList(steps.contracts.entries).flatMap(contractLeaks(dddDir, manifest, scan));
}

const HEADING = /^(#{1,6})\s+(.*)$/;
const isSliceZeroHeading = (line) => /^#{1,6}\s+Slice 0\b/i.test(line);
const headingLevel = (line) => HEADING.exec(line)[1].length;
const endsSection = (level) => (line) => HEADING.test(line) && headingLevel(line) <= level;

function sectionBody(lines) {
  const rest = lines.slice(1);
  const end = rest.findIndex(endsSection(headingLevel(lines[0])));
  return end < 0 ? rest : rest.slice(0, end);
}

function sliceZero(text) {
  const lines = text.split("\n");
  const start = lines.findIndex(isSliceZeroHeading);
  return start < 0 ? null : sectionBody(lines.slice(start));
}

const wordIn = (line, word) => new RegExp(`(^|[^\\w-])${word.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}([^\\w-]|$)`).test(line);
const coversBoundary = (r) => (line) => /test/i.test(line) && (wordIn(line, r.id) || (wordIn(line, r.upstream) && wordIn(line, r.downstream)));

const lacksFitnessTest = (slice) => (r) => !slice.some(coversBoundary(r));
const fitnessMessage = (where) => (r) => `Slice 0 of ${where} has no architecture fitness test for boundary ${r.id} (${r.upstream} -> ${r.downstream})`;
const fitnessProblems = (slice, where, decompose) => asList(decompose.relationships).filter(lacksFitnessTest(slice)).map(fitnessMessage(where));
const isAbsentPhrase = (text) => ([, re]) => !re.test(text);
const phraseName = ([name]) => name;

function baselineProblems(text, where) {
  const absent = BASELINE_PHRASES.filter(isAbsentPhrase(text)).map(phraseName);
  return problemIf(absent.length > 0, `Slice 0 of ${where} does not state the frozen baseline shrink-only rule (missing: ${absent.join(", ")})`);
}

function planProblems(text, where, decompose) {
  const slice = sliceZero(text);
  const noSlice = [`Slice 0: ${where} has no Slice 0 section`];
  return slice ? [...fitnessProblems(slice, where, decompose), ...baselineProblems(slice.join("\n"), where)] : noSlice;
}

function sliceZeroProblems(dddDir, decompose) {
  const where = `${FOLDER.code}/implementation-plan.md`;
  const file = path.join(dddDir, FOLDER.code, "implementation-plan.md");
  const missing = [`Slice 0: ${where} is missing`];
  return fs.existsSync(file) ? planProblems(fs.readFileSync(file, "utf8"), where, decompose) : missing;
}

function checkedFinal(doc) {
  const invalid = { doc: null, errors: [`${FOLDER.balance}/balance-final.json is not valid JSON`] };
  return isDict(doc) ? { doc, errors: schemaProblems(doc, "balance-final", "balance-final") } : invalid;
}

function readFinal(dddDir) {
  const file = path.join(dddDir, FOLDER.balance, "balance-final.json");
  const missing = { doc: null, errors: [`${FOLDER.balance}/balance-final.json is missing - run ddd balance final --draft`] };
  return fs.existsSync(file) ? checkedFinal(loadJson(file)) : missing;
}

const isUnbalanced = (i) => i.verdict === "unbalanced";
const unbalancedMessage = (i) => `${label(i)}: Run 2 found an unbalanced integration (score ${i.score})`;

function finalDocProblems(doc, organise) {
  const integrations = asList(doc.integrations);
  return [
    ...countProblems(doc, organise),
    ...duplicateProblems(doc),
    ...integrations.flatMap(mathIn(doc.distance_threshold)),
    ...integrations.filter(isUnbalanced).map(unbalancedMessage),
  ];
}

export function verifyFinal(dddDir) {
  const steps = readSteps(dddDir, ["decompose", "organise", "code", "contracts"]);
  const manifest = loadJson(path.join(dddDir, "manifest.json"));
  const { doc, errors } = readFinal(dddDir);
  if (!fs.existsSync(path.join(dddDir, FOLDER.balance, "balance-final.md"))) errors.push(`${FOLDER.balance}/balance-final.md is missing`);
  if (doc && !errors.length) errors.push(...finalDocProblems(doc, steps.organise));
  errors.push(...foreignTypeProblems(dddDir, steps, manifest), ...sliceZeroProblems(dddDir, steps.decompose));
  return { errors, warnings: doc ? warningsOf(doc) : [], doc };
}

const pairKey = (a, b) => [a, b].sort().join("|");

const basePairKey = (b) => pairKey(b.upstream, b.downstream);
const collaboratesIn = (contexts) => (o) => contexts.has(o.collaborator);

function defineBase(c, o) {
  const id = `DEF-${c.context}-${o.collaborator}`;
  return { id, source_ref: `define:${c.context}`, upstream: c.context, downstream: o.collaborator, pattern: o.relationship ?? "undecided", mechanism: "undecided" };
}

const defineBaseOf = (c) => (o) => defineBase(c, o);
const canvasBases = (contexts) => (c) => asList(c.outbound).filter(collaboratesIn(contexts)).map(defineBaseOf(c));
const isUnknownPair = (known) => (b) => !known.has(basePairKey(b));
const samePair = (b) => (x) => basePairKey(x) === basePairKey(b);
const isFirstOfPair = (b, n, list) => list.findIndex(samePair(b)) === n;

function defineBases(define, integrations, contexts) {
  const known = new Set(integrations.map(basePairKey));
  const candidates = asList(define.canvases).flatMap(canvasBases(contexts));
  return candidates.filter(isUnknownPair(known)).filter(isFirstOfPair);
}

const isGateway = (p) => p.kind === "driven" && (/Gateway$/.test(p.name ?? "") || GATEWAY_TEXT.test(p.description ?? ""));
const gatewaySource = (c) => (p) => ({ kind: "gateway", ref: `code:${c.context}:${p.name}`, context: c.context, text: p.description ?? "" });
const contextGateways = (c) => asList(c.ports).filter(isGateway).map(gatewaySource(c));
const gatewaySources = (code) => asList(code.contexts).flatMap(contextGateways);

const kernelSource = (r) => ({ kind: "shared-package", ref: `decompose:${r.id}`, context: r.upstream, text: `shared kernel between ${r.upstream} and ${r.downstream}` });
const hostsRuntime = (d) => asList(d.hosts_runtime_of).length > 0;
const hostSource = (d) => ({ kind: "shared-package", ref: `organise:${d.id}`, context: d.hosts_runtime_of[0], text: `${d.id} hosts the runtime of ${d.hosts_runtime_of.join(", ")}` });

function sharedSources(decompose, organise) {
  const kernels = asList(decompose.relationships).filter(isSharedKernel).map(kernelSource);
  const hosted = asList(organise.deployables).filter(hostsRuntime).map(hostSource);
  return [...kernels, ...hosted];
}

const isResponseSchema = (f) => f.endsWith(".response.schema.json");
const hasResponseSchema = (dddDir, manifest) => (e) => contractSchemas(e, dddDir, manifest).some(isResponseSchema);
const responseSource = (e) => ({ kind: "response-shape", ref: `contracts:${e.id}`, context: e.domain, text: `${e.id} has a response schema` });
const responseSources = (contracts, dddDir, manifest) => asList(contracts.entries).filter(hasResponseSchema(dddDir, manifest)).map(responseSource);

function run2Sources(steps, dddDir, manifest) {
  return [...gatewaySources(steps.code), ...sharedSources(steps.decompose, steps.organise), ...responseSources(steps.contracts, dddDir, manifest)];
}

const unconfirmed = (i) => ({ ...i, strength_confirmed: false });

function run2Integrations(steps, draftCtx) {
  const run1 = asList(steps.balance.integrations).map(unconfirmed);
  return [...run1, ...defineBases(steps.define, run1, draftCtx.contexts).map(rateIn(draftCtx))];
}

function run2Draft(steps, dddDir, manifest) {
  const draftCtx = draftContext(steps);
  return {
    ...envelope(manifest, FINAL_INPUTS),
    run: 2,
    run_1_produced_at: steps.balance.produced_at ?? "",
    notes_for_downstream: [],
    deployable_count: draftCtx.count,
    distance_threshold: draftCtx.threshold,
    integrations: run2Integrations(steps, draftCtx),
    sources: run2Sources(steps, dddDir, manifest),
  };
}

export function draftFinal(dddDir) {
  const steps = readSteps(dddDir, ["decompose", "strategize", "organise", ...FINAL_INPUTS]);
  return run2Draft(steps, dddDir, loadJson(path.join(dddDir, "manifest.json")));
}

const sameRating = (before, after) => before.verdict === after.verdict && before.score === after.score;
const ratingChange = (before, after) => (sameRating(before, after) ? "unchanged" : "changed");
const changeOf = (before, after) => (!before ? "added" : (!after ? "removed" : ratingChange(before, after)));
const idEntry = (i) => [i.id, i];
const integrationsById = (doc) => new Map(asList(doc?.integrations).map(idEntry));

function deltaOf(id, before, after) {
  const was = before.get(id) ?? null;
  const is = after.get(id) ?? null;
  return { id, before: was, after: is, change: changeOf(was, is) };
}

const deltaIn = (before, after) => (id) => deltaOf(id, before, after);

export function balanceDelta(run1, final) {
  const before = integrationsById(run1);
  const after = integrationsById(final);
  return [...new Set([...before.keys(), ...after.keys()])].map(deltaIn(before, after));
}

function report(name, result) {
  const lines = [...result.errors.map((e) => `error: ${e}`), ...result.warnings.map((w) => `warning: ${w}`)];
  lines.push(`balance ${name}: ${result.errors.length} error(s), ${result.warnings.length} warning(s)`);
  process.stdout.write(lines.join("\n") + "\n");
  return result.errors.length ? 1 : 0;
}

const writeStdout = (text) => process.stdout.write(text);
const writeFileAt = (out) => (text) => fs.writeFileSync(out, text);

function emit(doc, out) {
  const write = out ? writeFileAt(out) : writeStdout;
  write(JSON.stringify(doc, null, 2) + "\n");
  return 0;
}

const isDirectory = (dir) => fs.existsSync(dir) && fs.statSync(dir).isDirectory();

function missingDir(dir) {
  process.stderr.write(`error: ${dir} does not exist\n`);
  return 2;
}

const requireDir = (dir) => (isDirectory(dir) ? null : missingDir(dir));

function runDraft(a) {
  const steps = readSteps(a.dir, DRAFT_INPUTS);
  steps.discover = readStep(a.dir, "discover");
  return emit(draftBalance(steps, loadJson(path.join(a.dir, "manifest.json"))), a.out);
}

const runCheck = (a) => report("check", checkWorkspace(a.dir));

function missingRun1() {
  process.stderr.write(`error: ${FOLDER.balance}/balance.json is missing - Run 1 comes first\n`);
  return 1;
}

function runFinalDraft(a) {
  const hasRun1 = fs.existsSync(stepFile(a.dir, "balance"));
  return hasRun1 ? emit(draftFinal(a.dir), a.out) : missingRun1();
}

const runFinal = (a) => (a.draft ? runFinalDraft(a) : report("final", verifyFinal(a.dir)));

const VERBS = { draft: runDraft, check: runCheck, final: runFinal };

function setDraft(a) {
  a.draft = true;
  return 0;
}

function setOut(a, word, value) {
  a.out = value;
  return 1;
}

function addPositional(a, word) {
  a.positional.push(word);
  return 0;
}

const FLAGS = { "--draft": setDraft, "--out": setOut };

function parseArgs(argv) {
  const a = { verb: argv[0], dir: "ddd", out: null, draft: false, positional: [] };
  for (let i = 1; i < argv.length; i += 1) {
    i += (FLAGS[argv[i]] ?? addPositional)(a, argv[i], argv[i + 1]);
  }
  a.dir = path.resolve(a.positional[0] ?? a.dir);
  return a;
}

function usageError(message) {
  process.stderr.write(`${USAGE}\nddd balance: error: ${message}\n`);
  return 2;
}

function printUsage() {
  process.stdout.write(`${USAGE}\n`);
  return 0;
}

const USAGE_RULES = [
  [(a) => !VERBS[a.verb], (a) => `unknown verb '${a.verb ?? ""}' (choose from draft, check, final)`],
  [(a) => a.positional.length > 1, (a) => `unrecognized arguments: ${a.positional.slice(1).join(" ")}`],
  [(a) => a.out === undefined, () => "argument --out: expected one argument"],
];

const isBrokenBy = (a) => ([broken]) => broken(a);

function usageProblem(a) {
  const rule = USAGE_RULES.find(isBrokenBy(a));
  return rule ? rule[1](a) : null;
}

function runParsed(a) {
  const problem = usageProblem(a);
  return problem ? usageError(problem) : (requireDir(a.dir) ?? VERBS[a.verb](a));
}

const wantsHelp = (argv) => argv.includes("-h") || argv.includes("--help");

export async function main(argv) {
  return wantsHelp(argv) ? printUsage() : runParsed(parseArgs(argv));
}

export default main;
