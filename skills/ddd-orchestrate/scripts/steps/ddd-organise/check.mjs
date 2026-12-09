import path from "node:path";
import { ExitError } from "../../lib/manifest.mjs";
import { pyRepr, pyStr } from "../../lib/jsonschema.mjs";
import {
  DOC, FILES, KEBAB, contextFacts, crossContextSteps, dictOr, get, ids, list, load, or, out, print, pyEq,
  resolveDir, strLen, truthy,
} from "./organise-lib.mjs";

function direction(i) {
  const f = pyStr(get(i, "from"));
  const t = pyStr(get(i, "to"));
  const m = get(i, "mode");
  if (m === "x-as-a-service") return `${f} → ${t}  x-as-a-service: '${f}' consumes what '${t}' provides`;
  if (m === "facilitating") return `${f} → ${t}  facilitating: enabling team '${f}' helps '${t}'`;
  if (m === "collaboration") return `${f} ↔ ${t}  collaboration (either order; the reason says why): ${pyStr(or(get(i, "reason"), "(no reason)"))}`;
  return `${f} → ${t}  ${pyStr(m)}`;
}

const rule = (level, when, text) => ({ level, texts: (facts) => (when(facts) ? [text(facts)] : []) });

function applyRules(L, rules, facts) {
  rules.forEach((r) => r.texts(facts).forEach((text) => L[r.level].push(text)));
}

const applyEach = (L, rules, factsList) => factsList.forEach((facts) => applyRules(L, rules, facts));

function byId(items) {
  const map = new Map();
  items.filter((x) => get(x, "id") !== null).forEach((x) => map.set(x.id, x));
  return map;
}

function pushTo(map, key, value) {
  const bucket = map.get(key) ?? [];
  map.set(key, bucket);
  bucket.push(value);
}

const owned = (map, key) => map.get(key) ?? [];
const valuesOf = (map) => [...map.values()];
const contextsOf = (d) => list(get(d, "contexts", []));
const ownedContexts = (t) => list(get(t, "owns_contexts", []));
const hostedContexts = (d) => list(or(get(d, "hosts_runtime_of"), []));
const unknownContext = (x, c) => x.contexts.length > 0 && !x.contexts.includes(c);
const depOf = (x, c, d = null) => (x.ctx2dep.has(c) ? x.ctx2dep.get(c) : d);
const contextFact = (x, c) => (x.facts.has(c) ? x.facts.get(c) : {});

function ownership(teams, deps) {
  const ownT = new Map();
  const ownD = new Map();
  valuesOf(teams).forEach((t) => ownedContexts(t).forEach((c) => pushTo(ownT, c, t.id)));
  valuesOf(deps).forEach((d) => contextsOf(d).forEach((c) => pushTo(ownD, c, d.id)));
  const ctx2dep = new Map([...ownD].filter(([, v]) => v.length === 1).map(([c, v]) => [c, v[0]]));
  return { ownT, ownD, ctx2dep };
}

function inputs(ddd) {
  const [man, dec, strat, con] = ["manifest", "decompose", "strategize", "connect"].map((k) => load(ddd, k));
  return { man, con, contexts: ids(get(dictOr(dec), "bounded_contexts")), facts: contextFacts(dec, strat) };
}

function organiseFacts(ddd, org) {
  const teams = byId(list(get(org, "teams", [])));
  const deps = byId(list(get(org, "deployables", [])));
  const base = inputs(ddd);
  const tgt = or(get(dictOr(base.man), "scale_target"), {});
  return { ...base, org, teams, deps, tgt, interactions: list(get(org, "interactions", [])), ...ownership(teams, deps) };
}

const badId = (i) => truthy(i) && !(KEBAB.test(pyStr(i)) || /^[AQ]\d+$/.test(pyStr(i)));
const idsOf = (org, key) => list(get(org, key, [])).map((a) => get(a, "id"));

function idWarnings(L, x) {
  const all = [...x.teams.keys(), ...x.deps.keys(), ...idsOf(x.org, "assumptions"), ...idsOf(x.org, "open_questions")];
  all.filter(badId).forEach((i) => L.warnings.push(`id '${pyStr(i)}' is not kebab-case (or A1/Q1 style)`));
}

const TEAM_CONTEXT_RULES = [
  {
    level: "errors",
    texts: (p) => ownedContexts(p.t).filter((c) => unknownContext(p.x, c)).map((c) => `team '${pyStr(p.t.id)}' owns unknown context '${pyStr(c)}'`),
  },
];

const DEPLOYABLE_CONTEXT_RULES = [
  {
    level: "errors",
    texts: (p) => contextsOf(p.d).filter((c) => unknownContext(p.x, c)).map((c) => `deployable '${pyStr(p.d.id)}' contains unknown context '${pyStr(c)}'`),
  },
  rule("errors", (p) => !p.x.teams.has(get(p.d, "team")), (p) => `deployable '${pyStr(p.d.id)}' references unknown team '${pyStr(get(p.d, "team"))}'`),
];

const CONTEXT_RULES = [
  rule("errors", (p) => owned(p.x.ownT, p.c).length !== 1,
    (p) => `context '${pyStr(p.c)}' must be owned by exactly one team (found ${pyRepr(owned(p.x.ownT, p.c))})`),
  rule("errors", (p) => owned(p.x.ownD, p.c).length !== 1,
    (p) => `context '${pyStr(p.c)}' must be in exactly one deployable (found ${pyRepr(owned(p.x.ownD, p.c))})`),
];

const MEMBERSHIP = [
  [TEAM_CONTEXT_RULES, (x) => valuesOf(x.teams).map((t) => ({ x, t }))],
  [DEPLOYABLE_CONTEXT_RULES, (x) => valuesOf(x.deps).map((d) => ({ x, d }))],
  [CONTEXT_RULES, (x) => x.contexts.map((c) => ({ x, c }))],
];

function membershipErrors(L, x) {
  MEMBERSHIP.forEach(([rules, factsOf]) => applyEach(L, rules, factsOf(x)));
}

const ownerTeam = (x, c) => owned(x.ownT, c)[0];
const straddles = (x, d, c) => truthy(ownerTeam(x, c)) && ownerTeam(x, c) !== get(d, "team");
const straddleText = (x, d, c) => `deployable '${pyStr(d.id)}' is run by team '${pyStr(get(d, "team"))}' but contains context '${pyStr(c)}' ` +
  `owned by team '${pyStr(ownerTeam(x, c))}' — deployables must not straddle team boundaries (Inverse Conway): move the context or split the deployable`;

function straddleErrors(L, x) {
  valuesOf(x.deps).forEach((d) => contextsOf(d).filter((c) => straddles(x, d, c)).forEach((c) => L.errors.push(straddleText(x, d, c))));
}

const carrying = (x) => valuesOf(x.deps).filter((d) => truthy(get(d, "contexts"))).length;
const topology = (n) => (n <= 1 ? "modular-monolith" : (n <= 5 ? "few-services" : "many-services"));

const COUNT_RULES = [
  rule("errors", (x) => !pyEq(get(x.org, "deployable_count"), x.deps.size),
    (x) => `deployable_count=${pyStr(get(x.org, "deployable_count"))} but ${x.deps.size} deployables listed`),
  rule("errors", (x) => get(x.org, "topology_style") !== topology(carrying(x)),
    (x) => `topology_style='${pyStr(get(x.org, "topology_style"))}' but ${carrying(x)} deployable(s) carry contexts → expected ` +
      `'${topology(carrying(x))}' (rule: 1 → modular-monolith, 2–5 → few-services, 6+ → many-services)`),
];

function scaleFacts(x) {
  const sc = or(get(x.org, "scale_check"), {});
  const lo = get(x.tgt, "deployables_min");
  const hi = get(x.tgt, "deployables_max");
  const n = x.deps.size;
  return { sc, lo, hi, n, within: lo <= n && n <= hi, noNote: !pyStr(or(get(sc, "note"), "")).trim(), range: `${pyStr(lo)}–${pyStr(hi)}` };
}

const hasTarget = (s) => s.lo !== null && s.hi !== null;
const mirrorsTarget = (s) => pyEq(get(s.sc, "target_min"), s.lo) && pyEq(get(s.sc, "target_max"), s.hi);

const SCALE_RULES = [
  rule("errors", (s) => hasTarget(s) && !mirrorsTarget(s),
    (s) => `scale_check.target_min/max = ${pyStr(get(s.sc, "target_min"))}–${pyStr(get(s.sc, "target_max"))} must mirror manifest scale_target ${s.range}`),
  rule("errors", (s) => hasTarget(s) && !pyEq(get(s.sc, "within_target"), s.within),
    (s) => `scale_check.within_target=${pyStr(get(s.sc, "within_target"))} but ${s.n} deployables vs target ${s.range} → should be ${pyStr(s.within)}`),
  rule("errors", (s) => hasTarget(s) && !s.within && s.noNote,
    (s) => `${s.n} deployables is outside the target ${s.range}: allowed, but scale_check.note must carry the argument`),
  rule("warnings", (s) => hasTarget(s) && s.noNote, () => "scale_check.note is empty — put the one-line 'why not fewer / why not more' here"),
  rule("warnings", (s) => !hasTarget(s), () => "manifest has no scale_target — scale check cannot be verified (ddd init --deployables-min/max)"),
];

const isRunnable = (d) => get(d, "kind") === "service" || get(d, "kind") === "function";
const singleContext = (x, d) => (contextsOf(d).length === 1 && isRunnable(d) ? contextFact(x, contextsOf(d)[0]) : null);
const isBought = (f) => get(f, "sourcing") === "buy" || get(f, "sourcing") === "outsource" || get(f, "type") === "generic";
const thinRationale = (d) => strLen(pyStr(or(get(d, "rationale"), "")).trim()) < 25;
const listedTwice = (p, c) => !unknownContext(p.x, c) && contextsOf(p.d).includes(c);

const deployableFacts = (x, d) => ({ x, d, id: pyStr(d.id), ds: get(d, "data_store"), hro: hostedContexts(d), single: singleContext(x, d) });

const DEPLOYABLE_RULES = [
  rule("warnings", (p) => p.ds === "shared",
    (p) => `deployable '${p.id}' has data_store=shared — a shared database couples deployables; state which store, with whom, and why in the rationale`),
  rule("info", (p) => p.ds === null, (p) => `deployable '${p.id}' has no data_store — set own | shared | none`),
  rule("warnings", (p) => thinRationale(p.d),
    (p) => `deployable '${p.id}' rationale is too thin — name the reason from references/deployable-split-decisions.md`),
  rule("info", (p) => !truthy(get(p.d, "contexts")) && !p.hro.length,
    (p) => `deployable '${p.id}' carries no bounded context (auxiliary) — make sure the inputs evidence it`),
  {
    level: "errors",
    texts: (p) => p.hro.filter((c) => unknownContext(p.x, c)).map((c) => `deployable '${p.id}' hosts_runtime_of unknown context '${pyStr(c)}'`),
  },
  {
    level: "warnings",
    texts: (p) => p.hro.filter((c) => listedTwice(p, c)).map((c) => `deployable '${p.id}' lists '${pyStr(c)}' in both contexts and ` +
      "hosts_runtime_of — list it once, in the server-side deployable; hosts_runtime_of is for the client"),
  },
  rule("warnings", (p) => p.hro.length > 0 && p.ds === "none",
    (p) => `deployable '${p.id}' runs ${p.hro.map(pyStr).join(", ")} offline but data_store=none — an offline-first client holds the source of truth ` +
      "until synced: use 'own' (contract §4.6)"),
  rule("warnings", (p) => isBought(p.single),
    (p) => `deployable '${p.id}' is just the bought/generic context '${pyStr(get(p.single, "id"))}' — usually an adapter inside another deployable, ` +
      "not a deployable; keep only with a concrete reason in the rationale"),
  rule("warnings", (p) => get(p.single, "ish") === "merge",
    (p) => `deployable '${p.id}' isolates context '${pyStr(get(p.single, "id"))}' whose ISH verdict is 'merge'`),
];

const crosses = (s) => truthy(s.a) && truthy(s.b) && s.a !== s.b;

const TRAFFIC_RULES = [
  rule("warnings", (s) => s.st.sync && crosses(s),
    (s) => `sync ${pyStr(s.st.kind)} '${pyStr(s.st.message)}' ${pyStr(s.st.from)}→${pyStr(s.st.to)} crosses deployables ${pyStr(s.a)}→${pyStr(s.b)} ` +
      `(${pyStr(s.st.flow)}#${pyStr(s.st.seq)}) — a network hop with temporal coupling; make it async, co-locate, or accept it explicitly in the rationale`),
  rule("warnings", (s) => s.st.via === "in-process" && crosses(s),
    (s) => `connect says '${pyStr(s.st.message)}' ${pyStr(s.st.from)}→${pyStr(s.st.to)} is in-process, but they are in different deployables ` +
      `(${pyStr(s.a)}, ${pyStr(s.b)}) — connect is now stale for that edge; note it as an open question`),
];

const trafficFacts = (x) => crossContextSteps(x.con, x.contexts).map((st) => ({ st, a: depOf(x, st.from), b: depOf(x, st.to) }));

function deployableWarnings(L, x) {
  applyEach(L, DEPLOYABLE_RULES, valuesOf(x.deps).map((d) => deployableFacts(x, d)));
  applyEach(L, TRAFFIC_RULES, trafficFacts(x));
}

const knownPair = (p) => p.x.teams.has(p.from) && p.x.teams.has(p.to);
const timeBoxed = (i) => /until|review|week|month|sprint|quarter|end|then/i.test(pyStr(or(get(i, "reason"), "")));
const pairText = (p) => `${pyStr(p.from)}→${pyStr(p.to)}`;

const INTERACTION_RULES = [
  rule("errors", (p) => !knownPair(p), (p) => `interaction ${pairText(p)} references an unknown team`),
  rule("errors", (p) => knownPair(p) && p.from === p.to, (p) => `interaction ${pairText(p)}: a team does not interact with itself`),
  rule("warnings", (p) => get(p.i, "mode") === "collaboration" && !timeBoxed(p.i),
    (p) => `collaboration ${pairText(p)} is not time-boxed — put the end condition in reason (then switch to x-as-a-service)`),
];

const ofType = (x, type) => valuesOf(x.teams).filter((t) => get(t, "type") === type);

const FLEET_RULES = [
  rule("warnings", (x) => x.teams.size >= 2 && !x.interactions.length,
    () => "2+ teams but no interactions — record at least the modes implied by cross-team relationships"),
  rule("warnings", (x) => ofType(x, "platform").length > 0 && ofType(x, "stream-aligned").length < 3,
    (x) => `platform team with only ${ofType(x, "stream-aligned").length} stream-aligned team(s) — usually premature; justify in notes or fold it into a stream-aligned team`),
];

function interactionChecks(L, x) {
  applyEach(L, INTERACTION_RULES, x.interactions.map((i) => ({ x, i, from: get(i, "from"), to: get(i, "to") })));
  applyRules(L, FLEET_RULES, x);
}

const isStream = (t) => get(t, "type") === "stream-aligned";
const operated = (p) => valuesOf(p.x.deps).filter((d) => get(d, "team") === p.t.id).length;
const smallTeam = (t) => truthy(get(t, "size")) && t.size <= 3;

const TEAM_RULES = [
  rule("warnings", (p) => isStream(p.t) && !truthy(get(p.t, "owns_contexts")), (p) => `stream-aligned team '${p.id}' owns no context`),
  rule("warnings", (p) => get(p.t, "cognitive_load") === "high",
    (p) => `team '${p.id}' has high cognitive load — honest is right; put the mitigation in notes (ddd validate will warn too)`),
  rule("info", (p) => get(p.t, "cognitive_load") === null, (p) => `team '${p.id}' has no cognitive_load — set low | ok | high`),
  rule("warnings", (p) => smallTeam(p.t) && operated(p) > 2,
    (p) => `team '${p.id}' (${pyStr(p.t.size)} people) operates ${operated(p)} deployables — operational load; why not fewer?`),
  rule("warnings", (p) => isStream(p.t) && ownedContexts(p.t).length > 4 && or(get(p.t, "size"), 0) <= 8,
    (p) => `team '${p.id}' owns ${ownedContexts(p.t).length} contexts — check cognitive load honestly`),
];

const CLOSING_RULES = [
  rule("info", (x) => truthy(get(x.tgt, "teams")) && !pyEq(get(x.tgt, "teams"), x.teams.size),
    (x) => `manifest says ${pyStr(get(x.tgt, "teams"))} team(s), organise has ${x.teams.size} — fine if deliberate; record an assumption`),
  rule("warnings", (x) => !truthy(or(get(x.org, "assumptions"), [])) && get(x.org, "mode") === "auto",
    () => "auto mode with zero assumptions — an auto run always guesses something; record it"),
];

function teamChecks(L, x) {
  applyEach(L, TEAM_RULES, valuesOf(x.teams).map((t) => ({ x, t, id: pyStr(t.id) })));
  applyRules(L, CLOSING_RULES, x);
}

const SECTIONS = [
  idWarnings,
  membershipErrors,
  straddleErrors,
  (L, x) => applyRules(L, COUNT_RULES, x),
  (L, x) => applyRules(L, SCALE_RULES, scaleFacts(x)),
  deployableWarnings,
  interactionChecks,
  teamChecks,
];

const runtimeLine = (x, d, c) => `  runtime     '${pyStr(d.id)}' hosts '${pyStr(c)}' offline; the context is owned by deployable '${pyStr(depOf(x, c, "?"))}'`;

function report(ddd, x, L) {
  print(`organise check — ${path.resolve(ddd)}: ${x.teams.size} team(s), ${x.deps.size} deployable(s), ${x.contexts.length} context(s)`);
  x.interactions.forEach((i) => print(`  interaction ${direction(i)}`));
  valuesOf(x.deps).forEach((d) => hostedContexts(d).forEach((c) => print(runtimeLine(x, d, c))));
  [["ERROR", L.errors], ["warning", L.warnings], ["info", L.info]].forEach(([label, rows]) => rows.forEach((m) => print(`  [${label}] ${m}`)));
  print(`RESULT: ${L.errors.length ? "FAIL" : "OK"} (${L.errors.length} errors, ${L.warnings.length} warnings)`);
}

export function check(ddd) {
  const org = load(ddd, "organise");
  if (org === null) throw new ExitError(`error: ${path.join(ddd, FILES.organise)} not found — write it first`);
  const x = organiseFacts(ddd, org);
  const L = { errors: [], warnings: [], info: [] };
  SECTIONS.forEach((section) => section(L, x));
  report(ddd, x, L);
  return L.errors.length ? 1 : 0;
}

export function main(argv) {
  if (argv[0] === "-h" || argv[0] === "--help") { out(DOC); return 0; }
  const ddd = resolveDir(argv);
  if (ddd === null) return 2;
  return check(ddd);
}

export default main;
