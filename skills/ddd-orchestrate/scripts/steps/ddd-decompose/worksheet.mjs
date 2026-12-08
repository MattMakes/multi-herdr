import fs from "node:fs";
import path from "node:path";
import { pyDumps, pyRepr, pyStr } from "../../lib/jsonschema.mjs";

const HELP = `usage: ddd decompose worksheet [-h] [--json] ddd_dir

Boundary worksheet for ddd-decompose: every deterministic signal in discover.json (and
understand.json / manifest.json when present) that helps cut the timeline into subdomains and
bounded contexts. Signals only — no scoring, no verdicts; those are the modeller's job.

Usage:
  ddd decompose worksheet <ddd-dir> [--json]

Prints: upstream notes_for_downstream addressed to decompose, scale band, timeline by phase (pivotal
marked), swimlanes by actor, aggregate candidates, policies that cross phases/actors (relationship
hints), policy-driven commands (actor null), external/existing systems with the evidence for or
against a wrapper context (a \`clock\` actor is a time trigger, not a system), capabilities, regulatory
constraints, glossary seeds + conflict hotspots, and a coverage checklist of every event/command/
aggregate id that must be owned by one context.

Zero dependencies. Exit 0 = ok, 2 = missing/invalid input.

positional arguments:
  ddd_dir

options:
  -h, --help  show this help message and exit
  --json
`;
const USAGE = HELP.split("\n\n")[0];

const out = (s) => process.stdout.write(s + "\n");
const err = (s) => process.stderr.write(s + "\n");

const isDict = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
const has = (o, k) => isDict(o) && Object.prototype.hasOwnProperty.call(o, k);
const get = (o, k, dflt = null) => (has(o, k) ? (o[k] === undefined ? null : o[k]) : dflt);
const truthy = (v) => !(v === null || v === undefined || v === false || v === 0 || v === "" ||
  (Array.isArray(v) && v.length === 0) || (isDict(v) && Object.keys(v).length === 0));
const or = (a, b) => (truthy(a) ? a : b);
const list = (v) => (Array.isArray(v) ? v : []);
const cmp = (a, b) => (a < b ? -1 : a > b ? 1 : 0);
const sorted = (xs, key = (x) => x) => [...xs].sort((a, b) => cmp(key(a), key(b)));
const padR = (v, n) => pyStr(v).padEnd(n);
const padL = (v, n) => pyStr(v).padStart(n);
const escapeRe = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

function load(file) {
  return JSON.parse(fs.readFileSync(file, "utf8"));
}

function byId(items) {
  const m = new Map();
  for (const x of list(items)) {
    if (isDict(x) && get(x, "id") !== null) m.set(get(x, "id"), x);
  }
  return m;
}

function scaleBand(scale) {
  const lo = get(scale || {}, "deployables_min");
  const hi = get(scale || {}, "deployables_max");
  if (hi === null) return [1, 2, 6, "no scale target in manifest — assuming 1–3 deployables"];
  const aim = hi <= 3 ? [2, 6] : hi <= 9 ? [4, 10] : [6, 15];
  return [or(lo, 1), aim[0], aim[1], `deployables ${pyStr(lo)}–${pyStr(hi)}`];
}

function parseArgs(argv) {
  const flags = ["--json"];
  const res = { json: false, dir: null };
  let onlyPositional = false;
  const positional = [];
  for (const a of argv) {
    if (!onlyPositional && a === "--") { onlyPositional = true; continue; }
    if (!onlyPositional && a.startsWith("-") && a.length > 1) {
      if (a === "-h" || a === "--help") return { help: true };
      const name = a.includes("=") ? a.slice(0, a.indexOf("=")) : a;
      const matches = flags.filter((f) => f.startsWith(name));
      if (matches.length !== 1) throw new UsageError(`unrecognized arguments: ${a}`);
      if (a.includes("=")) throw new UsageError(`argument ${matches[0]}: ignored explicit argument '${a.slice(a.indexOf("=") + 1)}'`);
      res[matches[0].slice(2)] = true;
      continue;
    }
    positional.push(a);
  }
  if (positional.length === 0) throw new UsageError("the following arguments are required: ddd_dir");
  if (positional.length > 1) throw new UsageError(`unrecognized arguments: ${positional.slice(1).join(" ")}`);
  res.dir = positional[0];
  return res;
}

class UsageError extends Error {}

function attempt(run, onError) { try { return run(); } catch (e) { return onError(e); } }

function fail(text) {
  err(text);
  return { rc: 2 };
}

const rethrow = (e) => { throw e; };
const usageFailure = (e) => (e instanceof UsageError ? fail(`${USAGE}\nddd decompose worksheet: error: ${e.message}`) : rethrow(e));
const parseCli = (argv) => attempt(() => ({ args: parseArgs(argv) }), usageFailure);

function readDiscover(dpath) {
  return fs.existsSync(dpath)
    ? attempt(() => ({ value: load(dpath) }), (e) => fail(`error: invalid JSON in ${dpath}: ${e.message}`))
    : fail(`error: ${dpath} not found — run ddd-discover first (or bootstrap per modes.md §0)`);
}

const loadIfPresent = (file) => (fs.existsSync(file) ? load(file) : {});

function stormOf(d) {
  return {
    events: byId(get(d, "events")),
    commands: byId(get(d, "commands")),
    actors: byId(get(d, "actors")),
    externals: byId(get(d, "external_systems")),
  };
}

function modelOf(ddd, d) {
  const u = loadIfPresent(path.join(ddd, "01-understand", "understand.json"));
  const m = loadIfPresent(path.join(ddd, "manifest.json"));
  return { ddd, d, u, m, ...stormOf(d) };
}

const notNull = (x) => x !== null;
const linesIf = (cond, lines) => (cond ? lines : []);
const bySequence = (e) => get(e, "sequence", 0);
const triggerOf = (w, e) => w.commands.get(get(e, "triggered_by")) || {};
const eventActor = (w, e) => (truthy(get(e, "actor")) ? e.actor : get(triggerOf(w, e), "actor"));
const eventPhase = (w, eid) => get(w.events.get(eid) || {}, "phase");
const eventsOf = (w) => [...w.events.values()];

function headOf(w) {
  const scale = or(get(w.m, "scale_target"), or(get(w.u, "scale_target"), {}));
  const [floor, aimLo, aimHi, label] = scaleBand(scale);
  return {
    ddd_dir: w.ddd,
    project: or(get(w.m, "project"), get(or(get(w.u, "system"), {}), "name")),
    mode: get(w.m, "mode"),
    depth: get(w.m, "depth"),
    scale_target: scale,
    context_band: { floor, aim_min: aimLo, aim_max: aimHi, basis: label },
  };
}

const isForDecompose = (n) => list(or(get(n, "for"), [])).includes("decompose");
const noteRow = (step) => (n) => ({ from: step, id: get(n, "id"), kind: get(n, "kind", "other"), text: get(n, "text") });
const notesOf = (step, art) => list(or(get(art, "notes_for_downstream", []), [])).filter(isForDecompose).map(noteRow(step));
const upstreamNotes = (w) => [...notesOf("understand", w.u), ...notesOf("discover", w.d)];

function eventRow(w, pivotal, e) {
  return { id: e.id, sequence: get(e, "sequence"), actor: eventActor(w, e), triggered_by: get(e, "triggered_by"), pivotal: pivotal.has(e.id) };
}

function phaseRow(w, pivotal, p) {
  const evs = sorted(eventsOf(w).filter((e) => get(e, "phase") === get(p, "id")), bySequence);
  return { phase: get(p, "id"), name: get(p, "name"), events: evs.map((e) => eventRow(w, pivotal, e)) };
}

function timelineOf(w) {
  const phases = sorted(list(get(w.d, "phases", [])), (p) => get(p, "order", 0));
  const pivotal = new Set(list(get(w.d, "pivotal_events", [])));
  const phaseIds = new Set(phases.map((p) => get(p, "id")));
  return {
    timeline: phases.map((p) => phaseRow(w, pivotal, p)),
    events_without_known_phase: eventsOf(w).filter((e) => !phaseIds.has(get(e, "phase"))).map((e) => e.id),
  };
}

const laneOf = (lanes, k) => (lanes[k] ??= { events: [], commands: [] });

function pushToLane(lanes, k, kind, id) {
  laneOf(lanes, or(k, "(none)"))[kind].push(id);
  return lanes;
}

const addEventLanes = (w, lanes) => sorted(eventsOf(w), bySequence).reduce((acc, e) => pushToLane(acc, eventActor(w, e), "events", e.id), lanes);
const addCommandLanes = (w, lanes) => [...w.commands.values()].reduce((acc, c) => pushToLane(acc, get(c, "actor"), "commands", c.id), lanes);
const swimlanesOf = (w) => addCommandLanes(w, addEventLanes(w, {}));

const aggregatesIn = (w) => list(get(w.d, "aggregate_candidates", []));
const coveredBy = (aggs, key) => new Set(aggs.flatMap((ag) => list(get(ag, key, []))));
const uncovered = (ids, covered) => [...ids].filter((x) => !covered.has(x));
const aggregateRow = (ag) => ({ id: get(ag, "id"), handles: get(ag, "handles", []), emits: get(ag, "emits", []) });

function aggregatesOf(w) {
  const aggs = aggregatesIn(w);
  return {
    aggregate_candidates: aggs.map(aggregateRow),
    not_in_any_aggregate: {
      events: uncovered(w.events.keys(), coveredBy(aggs, "emits")),
      commands: uncovered(w.commands.keys(), coveredBy(aggs, "handles")),
    },
  };
}

function thenRow(w, cid) {
  const produced = get(or(w.commands.get(cid), {}), "produces", []);
  const known = list(produced).filter((x) => w.events.has(x));
  return {
    command: cid,
    produces: produced,
    phases: sorted(new Set(known.map((x) => eventPhase(w, x)).filter(notNull))),
    actors: sorted(new Set(known.map((x) => eventActor(w, w.events.get(x))).filter(notNull))),
  };
}

const differs = (values, anchor) => values.length > 0 && truthy(anchor) && values.some((v) => v !== anchor);
const crossingsOf = (t, anchor) => [...linesIf(differs(t.phases, anchor.phase), ["phase"]), ...linesIf(differs(t.actors, anchor.actor), ["actor"])];

const CROSSING_HINT = "relationship candidate: owner of the 'when' event is UPSTREAM of the owner of the 'then' command";
const LOCAL_HINT = "no phase/actor change — check against your contexts (it can still cross a context boundary)";

function anchorOf(w, when) {
  return { phase: eventPhase(w, when), actor: w.events.has(when) ? eventActor(w, w.events.get(when)) : null };
}

function policyRow(w, p) {
  const when = get(p, "when");
  const anchor = anchorOf(w, when);
  const thens = list(get(p, "then", [])).map((cid) => thenRow(w, cid));
  const crosses = thens.flatMap((t) => crossingsOf(t, anchor));
  return {
    id: get(p, "id"), kind: get(p, "kind"), when, when_phase: anchor.phase, when_actor: anchor.actor,
    then: thens, crosses: sorted(new Set(crosses)),
    hint: crosses.length ? CROSSING_HINT : LOCAL_HINT,
  };
}

const policiesOf = (w) => list(get(w.d, "policies", [])).map((p) => policyRow(w, p));

const commandRow = (c) => ({
  id: c.id, produces: get(c, "produces", []),
  hint: "policy-driven (actor null): own it in the context that owns its produced event(s)",
});

const commandsWithoutActor = (w) => [...w.commands.values()].filter((c) => !truthy(get(c, "actor"))).map(commandRow);

const lowerOf = (x, key) => pyStr(or(get(x, key), "")).toLowerCase();
const namesOf = (x) => new Set([lowerOf(x, "id"), lowerOf(x, "name")].filter((s) => s !== ""));
const termText = (g) => `${pyStr(get(g, "term", ""))} ${pyStr(get(g, "definition", ""))}`.toLowerCase();
const mentions = (text, k) => new RegExp(`\\b${escapeRe(k)}\\b`).test(text);
const namesTerm = (x, keys) => (g) => get(g, "context") === get(x, "id") || keys.some((k) => mentions(termText(g), k));
const termsNaming = (w, x) => list(get(w.d, "glossary", [])).filter(namesTerm(x, [...namesOf(x)])).map((g) => get(g, "term"));

const CLOCK_HINT = "time trigger, not a system to wrap — own each command where its produced event lives (the scheduler is infrastructure)";
const NO_EVIDENCE_HINT = "no evidence on the storm — an adapter inside the context that calls it, not a context of its own (record it in that context's `wraps`)";
const WRAPPER_RULE = " — a wrapper context only if these carry their own language or a distinct actor drives them; otherwise an adapter inside the context that owns them (record `wraps` there)";

const hasEvidence = (row) => row.events_acted.length + row.commands_acted.length + row.terms.length > 0;

function evidenceHint(row) {
  const named = row.terms.length ? `, named by terms ${pyRepr(row.terms)}` : ", no distinct terms";
  return `evidence: acts on ${row.events_acted.length} event(s) / ${row.commands_acted.length} command(s)${named}${WRAPPER_RULE}`;
}

const externalHint = (row) => (row.id === "clock" ? CLOCK_HINT : hasEvidence(row) ? evidenceHint(row) : NO_EVIDENCE_HINT);

function externalRow(w, x) {
  const row = {
    id: x.id,
    name: get(x, "name"),
    events_acted: eventsOf(w).filter((e) => eventActor(w, e) === x.id).map((e) => e.id),
    commands_acted: [...w.commands.values()].filter((c) => get(c, "actor") === x.id).map((c) => c.id),
    terms: termsNaming(w, x),
  };
  return { ...row, hint: externalHint(row) };
}

function existingMatch(ext, s) {
  const name = lowerOf(s, "name");
  return ext.find((x) => truthy(name) && namesOf(x).has(name)) ?? null;
}

const actsOnStorm = (match) => Boolean(match && (match.events_acted.length || match.commands_acted.length));

function replaceHint(match) {
  return actsOnStorm(match)
    ? `being replaced but acts on the storm as '${pyStr(match.id)}' — a big-ball-of-mud context only while other contexts must integrate with it live; imported once and retired → not on the map`
    : "being replaced; no evidence it acts on the storm — import once and retire: not on the map (log an assumption)";
}

function integrateHint(match) {
  return match
    ? `see external '${pyStr(match.id)}' above — same evidence rule`
    : "not on the storm — no evidence; an adapter inside the context that uses it unless it has its own language or actor";
}

const EXISTING_HINTS = new Map([["ignore", () => "not on the map"], ["replace", replaceHint], ["integrate", integrateHint]]);
const noHint = () => "";
const existingHint = (ext, s) => (EXISTING_HINTS.get(get(s, "will")) ?? noHint)(existingMatch(ext, s));
const existingRow = (ext, s) => ({ name: get(s, "name"), role: get(s, "role"), will: get(s, "will"), hint: existingHint(ext, s) });

function systemsOf(w) {
  const ext = [...w.externals.values()].map((x) => externalRow(w, x));
  return { external_systems: ext, existing_systems: list(get(w.u, "existing_systems", [])).map((s) => existingRow(ext, s)) };
}

const capabilityRow = (c) => ({ id: get(c, "id"), name: get(c, "name"), evolution: get(c, "evolution"), description: get(c, "description") });

function understandOf(w) {
  return {
    capabilities: list(get(w.u, "capabilities", [])).map(capabilityRow),
    regulatory_constraints: list(get(w.u, "constraints", [])).filter((c) => get(c, "kind") === "regulatory"),
  };
}

const seedRow = (g) => ({ term: get(g, "term"), definition: get(g, "definition"), avoid: get(g, "avoid", []), context: get(g, "context") });
const hotspotHint = (h) => (get(h, "kind") === "conflict" ? "possible language clash — a boundary?" : "");

function hotspotRow(w, h) {
  return { id: get(h, "id"), kind: get(h, "kind"), near: get(h, "near"), near_phase: eventPhase(w, get(h, "near")), text: get(h, "text"), hint: hotspotHint(h) };
}

const readModelRow = (r) => ({ id: get(r, "id"), informs: get(r, "informs"), used_by: get(r, "used_by") });

function languageOf(w) {
  return {
    glossary_seeds: list(get(w.d, "glossary", [])).map(seedRow),
    hotspots: list(get(w.d, "hotspots", [])).map((h) => hotspotRow(w, h)),
    read_models: list(get(w.d, "read_models", [])).map(readModelRow),
  };
}

function coverageOf(w) {
  return { events: sorted(w.events.keys()), commands: sorted(w.commands.keys()), aggregates: sorted(byId(aggregatesIn(w)).keys()) };
}

function storyOf(w) {
  return {
    ...headOf(w),
    upstream_notes: upstreamNotes(w),
    ...timelineOf(w),
    swimlanes: swimlanesOf(w),
    ...aggregatesOf(w),
    policies: policiesOf(w),
  };
}

function resultOf(w) {
  return {
    ...storyOf(w),
    commands_without_actor: commandsWithoutActor(w),
    ...systemsOf(w),
    ...understandOf(w),
    ...languageOf(w),
    coverage_checklist: coverageOf(w),
  };
}

function introLines(r) {
  const band = r.context_band;
  return [
    `BOUNDARY WORKSHEET — ${pyStr(r.project)}  (${r.ddd_dir})`,
    `mode=${pyStr(r.mode)} depth=${pyStr(r.depth)} ${band.basis} → aim for ${band.aim_min}–${band.aim_max} contexts (never fewer than ${pyStr(band.floor)})`,
  ];
}

const noteLine = (n) => `  [${n.from} ${pyStr(n.id)}] (${pyStr(n.kind)}) ${pyStr(n.text)}`;

function notesLines(r) {
  const rows = r.upstream_notes.map(noteLine);
  return ["\n0. UPSTREAM NOTES ADDRESSED TO DECOMPOSE  (read before drafting; a 'language' note is a boundary candidate)", ...rows, ...linesIf(!rows.length, ["  (none)"])];
}

const eventLine = (e) => `    ${e.pivotal ? "*" : " "} ${padL(e.sequence, 4)}  ${padR(e.id, 32)} actor=${padR(or(e.actor, "-"), 14)} via=${pyStr(or(e.triggered_by, "-"))}`;
const phaseLines = (t) => [`  [${pyStr(t.phase)}] ${pyStr(t.name)}`, ...t.events.map(eventLine)];

function timelineLines(r) {
  const orphans = r.events_without_known_phase;
  return ["\n1. TIMELINE BY PHASE  (* = pivotal)", ...r.timeline.flatMap(phaseLines), ...linesIf(orphans.length, [`  events with unknown phase: ${pyRepr(orphans)}`])];
}

function laneRole(w, k) {
  const roles = [[k === "clock", "time trigger"], [w.externals.has(k), "external system"], [w.actors.has(k), "actor"], [true, ""]];
  return roles.find(([hit]) => hit)[1];
}

const laneLine = (w, [k, v]) => `  ${padR(k, 16)} ${padR(laneRole(w, k), 16)} events=${pyRepr(v.events)} commands=${pyRepr(v.commands)}`;
const laneLines = (w, r) => ["\n2. SWIMLANES BY ACTOR", ...Object.entries(r.swimlanes).map((entry) => laneLine(w, entry))];
const aggregateLine = (ag) => `  ${padR(ag.id, 20)} handles=${pyRepr(ag.handles)} emits=${pyRepr(ag.emits)}`;

function aggregateLines(r) {
  const nia = r.not_in_any_aggregate;
  return [
    "\n3. AGGREGATE CANDIDATES  (each lives in exactly one context)",
    ...r.aggregate_candidates.map(aggregateLine),
    ...linesIf(nia.events.length || nia.commands.length, [`  not in any aggregate: events=${pyRepr(nia.events)} commands=${pyRepr(nia.commands)}`]),
  ];
}

const thenText = (t) => `${pyStr(t.command)}→${pyRepr(t.produces)} phases=${pyRepr(t.phases)} actors=${pyRepr(t.actors)}`;

function policyLines(p) {
  return [
    `  ${padR(p.id, 20)} ${padR(p.kind, 9)} when ${pyStr(p.when)} (phase=${pyStr(p.when_phase)}, actor=${pyStr(p.when_actor)}) then ${p.then.map(thenText).join(", ")}`,
    `      crosses=${p.crosses.length ? pyRepr(p.crosses) : "none"} — ${p.hint}`,
  ];
}

const policySection = (r) => ["\n4. POLICIES  (a policy whose 'when' event and 'then' command land in different contexts is a RELATIONSHIP, not a reason to merge)", ...r.policies.flatMap(policyLines)];

function commandLines(r) {
  const rows = r.commands_without_actor;
  return linesIf(rows.length, ["\n5. POLICY-DRIVEN COMMANDS (actor null)  (own them where their produced event lives)", ...rows.map((c) => `  ${padR(c.id, 24)} produces=${pyRepr(c.produces)}`)]);
}

const externalLines = (x) => [`  external ${padR(x.id, 16)} events=${pyRepr(x.events_acted)} commands=${pyRepr(x.commands_acted)} terms=${pyRepr(x.terms)}`, `      → ${x.hint}`];
const existingLines = (s) => [`  existing ${padR(s.name, 16)} role=${pyStr(s.role)} will=${pyStr(s.will)}`, `      → ${s.hint}`];

function systemLines(r) {
  return [
    "\n6. EXTERNAL / EXISTING SYSTEMS  (a wrapper context needs evidence — its own language or its own actor; default is an adapter inside the context that uses it)",
    ...r.external_systems.flatMap(externalLines),
    ...r.existing_systems.flatMap(existingLines),
  ];
}

const capabilityLine = (c) => `  ${padR(c.id, 32)} ${padR(or(c.evolution, "-"), 10)} ${pyStr(c.name)}: ${pyStr(or(c.description, ""))}`;
const regulatoryLine = (c) => `    ${pyStr(get(c, "id"))}: ${pyStr(get(c, "text"))}`;

function capabilityLines(r) {
  const regs = r.regulatory_constraints;
  return [
    "\n7. CAPABILITIES (understand)  → each usually maps to one subdomain",
    ...r.capabilities.map(capabilityLine),
    ...linesIf(regs.length, ["  regulatory constraints (isolate the data they name):", ...regs.map(regulatoryLine)]),
  ];
}

const seedLine = (g) => `  ${padR(g.term, 20)} ${pyStr(g.definition)}  avoid=${pyRepr(g.avoid)}`;
const hotspotLine = (h) => `  hotspot ${pyStr(h.id)} [${pyStr(h.kind)}] near ${pyStr(h.near)} (${pyStr(h.near_phase)}): ${pyStr(h.text)} ${h.hint ? "— " + h.hint : ""}`;
const readModelLine = (r) => `  read model ${pyStr(r.id)} informs ${pyStr(r.informs)} used by ${pyStr(r.used_by)}`;

function languageLines(r) {
  return [
    "\n8. LANGUAGE  (glossary seeds; 'avoid' lists and conflict hotspots are boundary hints)",
    ...r.glossary_seeds.map(seedLine),
    ...r.hotspots.map(hotspotLine),
    ...r.read_models.map(readModelLine),
  ];
}

function coverageLines({ coverage_checklist: cl }) {
  return [
    "\n9. COVERAGE CHECKLIST — assign every id to exactly one bounded context",
    `  events (${cl.events.length}):     ${cl.events.map(pyStr).join(", ")}`,
    `  commands (${cl.commands.length}):   ${cl.commands.map(pyStr).join(", ")}`,
    `  aggregates (${cl.aggregates.length}): ${cl.aggregates.map(pyStr).join(", ")}`,
  ];
}

function stormLines(w, r) {
  return [...introLines(r), ...notesLines(r), ...timelineLines(r), ...laneLines(w, r), ...aggregateLines(r), ...policySection(r)];
}

function textLines(w, r) {
  return [...stormLines(w, r), ...commandLines(r), ...systemLines(r), ...capabilityLines(r), ...languageLines(r), ...coverageLines(r)];
}

function printResult(w, json) {
  const result = resultOf(w);
  out(json ? pyDumps(result, { indent: 2 }) : textLines(w, result).join("\n"));
  return 0;
}

function worksheet(args) {
  const ddd = path.resolve(args.dir);
  const read = readDiscover(path.join(ddd, "02-discover", "discover.json"));
  return read.rc ?? printResult(modelOf(ddd, read.value), args.json);
}

function printHelp() {
  process.stdout.write(HELP);
  return 0;
}

export function main(argv) {
  const cli = parseCli(argv);
  return cli.rc ?? (cli.args.help ? printHelp() : worksheet(cli.args));
}

export default main;
