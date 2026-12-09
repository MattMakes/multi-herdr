import fs from "node:fs";
import path from "node:path";
import { pyDumps, pyStr } from "../../lib/jsonschema.mjs";

const HELP = `usage: ddd strategize worksheet [-h] [--json] ddd_dir

Working sheets for ddd-strategize: one per subdomain, listing every deterministic signal in
decompose.json, understand.json and discover.json that feeds a score, a type, an evolution stage or
a sourcing call. Signals only — the scores and the classification are the modeller's job.

Usage:
  ddd strategize worksheet <ddd-dir> [--json]

Header: project, mode, depth, scale target (\`teams\` caps the decisive cores), the core cap
max(2, n // 2), value propositions, goals, existing systems (\`will: replace\` = the alternative the
customer has today), \`alternatives\` when understand carries them, regulatory constraints and every
upstream notes_for_downstream addressed to strategize.
Per subdomain: hosting context(s) with co-hosted subdomains, \`wraps\` and the ISH verdict; capabilities
with their Wardley evolution and the least-evolved stage; events (pivotal marked) and commands;
policies on its events; hotspots near its events/commands; aggregate candidates; the goals, impacts
and deliverables that name it (structural \`capabilities\`/\`subdomain\` links first, then text mentions);
existing/external systems it touches; constraints that mention it.

Zero dependencies. Exit 0 = ok, 2 = missing/invalid input.

positional arguments:
  ddd_dir

options:
  -h, --help  show this help message and exit
  --json
`;
const USAGE = HELP.split("\n\n")[0];

const EVO = ["genesis", "custom", "product", "commodity"];
const STOP = new Set(["management", "system", "systems", "service", "services", "process", "with", "from", "that", "this", "into", "their",
  "when", "then", "over", "under", "about", "after", "before", "data", "every", "each", "must", "should", "could"]);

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
const sorted = (xs) => [...xs].sort(cmp);
const intersects = (a, b) => [...a].some((x) => b.has(x));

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

function toks(...texts) {
  const s = new Set();
  for (const x of texts) {
    if (!truthy(x)) continue;
    for (const t of pyStr(x).toLowerCase().match(/[a-z]{4,}/g) ?? []) if (!STOP.has(t)) s.add(t);
  }
  return s;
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
const usageFailure = (e) => (e instanceof UsageError ? fail(`${USAGE}\nddd strategize worksheet: error: ${e.message}`) : rethrow(e));
const parseCli = (argv) => attempt(() => ({ args: parseArgs(argv) }), usageFailure);

function readDecompose(dpath) {
  return fs.existsSync(dpath)
    ? attempt(() => ({ value: load(dpath) }), (e) => fail(`error: invalid JSON in ${dpath}: ${e.message}`))
    : fail(`error: ${dpath} not found — run ddd-decompose first (or bootstrap per modes.md §0)`);
}

const optional = (ddd, rel) => (fs.existsSync(path.join(ddd, rel)) ? load(path.join(ddd, rel)) : {});

function loadUpstream(ddd) {
  return {
    u: optional(ddd, "01-understand/understand.json"),
    d: optional(ddd, "02-discover/discover.json"),
    m: optional(ddd, "manifest.json"),
  };
}

const readUpstream = (ddd) => attempt(() => loadUpstream(ddd), (e) => fail(`error: ${e.message}`));

function understandModel(u) {
  return {
    caps: byId(get(u, "capabilities")),
    goals: byId(get(u, "goals")),
    impacts: byId(get(u, "impacts")),
    dels: list(get(u, "deliverables", [])),
    existing: list(get(u, "existing_systems", [])),
    constraints: list(get(u, "constraints", [])),
  };
}

function pivotalOf(d, events) {
  const flagged = [...events].filter(([, ev]) => truthy(get(ev, "pivotal"))).map(([e]) => e);
  return new Set([...list(get(d, "pivotal_events", [])), ...flagged]);
}

function discoverModel(d) {
  const events = byId(get(d, "events"));
  return { events, pivotal: pivotalOf(d, events), ext: byId(get(d, "external_systems")) };
}

function modelOf(ddd, dc, upstream) {
  return {
    ddd,
    dc,
    ...upstream,
    subs: list(get(dc, "subdomains", [])),
    ctxs: list(get(dc, "bounded_contexts", [])),
    ...understandModel(upstream.u),
    ...discoverModel(upstream.d),
  };
}

const listOf = (x, key) => list(or(get(x, key, []), []));
const capRow = (ws, cid) => ({ id: cid, name: get(or(ws.caps.get(cid), {}), "name"), evolution: get(or(ws.caps.get(cid), {}), "evolution"), known: ws.caps.has(cid) });

function capScope(ws, s, sid) {
  const capset = new Set(listOf(s, "capabilities"));
  const capRows = sorted(capset).map((cid) => capRow(ws, cid));
  return { capset, capRows, words: toks(sid, get(s, "name"), ...capRows.map((r) => r.name)) };
}

function eventScope(s) {
  const sev = listOf(s, "events");
  const scm = listOf(s, "commands");
  return { sev, scm, sevSet: new Set(sev), scmSet: new Set(scm) };
}

function scopeOf(ws, s) {
  const sid = get(s, "id");
  return { sid, ...eventScope(s), ...capScope(ws, s, sid) };
}

const linksCaps = (sc, item) => intersects(sc.capset, new Set(list(or(get(item, "capabilities"), []))));
const isLinked = (sc, item) => linksCaps(sc, item) || sc.capset.has(get(item, "capability")) || get(item, "subdomain") === sc.sid;
const mentions = (sc, ...texts) => intersects(sc.words, toks(...texts));
const howOf = (sc, item) => (isLinked(sc, item) ? "link" : "mention");

function hostRow(sid, c) {
  return {
    id: get(c, "id"),
    co_hosted: list(get(c, "subdomains", [])).filter((x) => x !== sid),
    wraps: or(get(c, "wraps", []), []),
    ish_verdict: get(or(get(c, "independent_service_check"), {}), "verdict"),
  };
}

const hostsOf = (ws, sid) => ws.ctxs.filter((c) => list(get(c, "subdomains", [])).includes(sid)).map((c) => hostRow(sid, c));

const lessEvolved = (best, e) => (EVO.indexOf(e) < EVO.indexOf(best) ? e : best);

function leastEvolved(capRows) {
  const stages = capRows.map((r) => r.evolution).filter((e) => EVO.includes(e));
  return stages.length ? stages.reduce(lessEvolved) : null;
}

const impactRow = (sc, i) => ({ id: get(i, "id"), goal: get(i, "goal"), how: howOf(sc, i), change: get(i, "change") });
const impactHits = (ws, sc) => [...ws.impacts.values()].filter((i) => isLinked(sc, i) || mentions(sc, get(i, "change"))).map((i) => impactRow(sc, i));

function deliverableRow(ws, sc, x) {
  return {
    id: get(x, "id"),
    priority: get(x, "priority"),
    impact: get(x, "impact"),
    goal: get(or(ws.impacts.get(get(x, "impact")), {}), "goal"),
    how: howOf(sc, x),
    description: get(x, "description"),
  };
}

const deliverableHits = (ws, sc) => ws.dels.filter((x) => isLinked(sc, x) || mentions(sc, get(x, "description"))).map((x) => deliverableRow(ws, sc, x));

function pushHit(hits, key, text) {
  (hits[key] ??= []).push(text);
  return hits;
}

const isGoalNamed = (sc, g) => isLinked(sc, g) || mentions(sc, get(g, "statement"), get(g, "metric"));
const goalReason = (sc, g) => (isLinked(sc, g) ? "link" : "statement mention");

function goalHitsOf(ws, sc, hits) {
  const fromHits = hits.filter((h) => ws.goals.has(h.goal)).reduce((acc, h) => pushHit(acc, h.goal, `${pyStr(h.id)} ${h.how}`), {});
  return [...ws.goals.values()].filter((g) => isGoalNamed(sc, g)).reduce((acc, g) => pushHit(acc, g.id, goalReason(sc, g)), fromHits);
}

const extName = (ws, x) => or(get(or(ws.ext.get(x), {}), "name"), x);
const externalActors = (ws, sc) => sorted([...new Set(sc.sev.map((e) => get(or(ws.events.get(e), {}), "actor")))].filter((x) => ws.ext.has(x)));
const existingHit = (x) => ({ name: get(x, "name"), via: "mention", will: get(x, "will") });

function systemCandidates(ws, sc, hosts) {
  return [
    ...externalActors(ws, sc).map((x) => ({ name: extName(ws, x), via: "event actor", will: null })),
    ...hosts.flatMap((h) => list(h.wraps)).map((w) => ({ name: extName(ws, w), via: "context wraps", will: null })),
    ...ws.existing.filter((x) => mentions(sc, get(x, "name"), get(x, "role"))).map(existingHit),
  ];
}

const firstByName = (xs) => xs.filter((x, i) => xs.findIndex((y) => y.name === x.name) === i);
const withWill = (ws, x) => ({ ...x, will: or(x.will, get(ws.existing.find((e) => get(e, "name") === x.name), "will")) });
const systemsOf = (ws, sc, hosts) => firstByName(systemCandidates(ws, sc, hosts)).map((x) => withWill(ws, x));

const policyRow = (p) => ({ id: get(p, "id"), when: get(p, "when"), then: get(p, "then", []), kind: get(p, "kind") });
const hotspotRow = (h) => ({ id: get(h, "id"), kind: get(h, "kind"), near: get(h, "near"), text: get(h, "text") });
const aggregateRow = (g) => ({ id: get(g, "id"), handles: get(g, "handles", []), emits: get(g, "emits", []) });
const isNear = (sc, h) => sc.sevSet.has(get(h, "near")) || sc.scmSet.has(get(h, "near"));
const touchesAggregate = (sc, g) => intersects(new Set(list(get(g, "handles", []))), sc.scmSet) || intersects(new Set(list(get(g, "emits", []))), sc.sevSet);

function stormRows(ws, sc) {
  return {
    policies_on_its_events: list(get(ws.d, "policies", [])).filter((p) => sc.sevSet.has(get(p, "when"))).map(policyRow),
    hotspots_near: list(get(ws.d, "hotspots", [])).filter((h) => isNear(sc, h)).map(hotspotRow),
    aggregate_candidates: list(get(ws.d, "aggregate_candidates", [])).filter((g) => touchesAggregate(sc, g)).map(aggregateRow),
  };
}

function subdomainHead(ws, s, sc, hosts) {
  return {
    id: sc.sid,
    name: get(s, "name"),
    description: get(s, "description"),
    contexts: hosts,
    capabilities: sc.capRows,
    least_evolved: leastEvolved(sc.capRows),
    events: sc.sev.map((e) => ({ id: e, pivotal: ws.pivotal.has(e), known: ws.events.has(e) })),
    commands: sc.scm,
  };
}

const constraintRow = (c) => ({ id: get(c, "id"), kind: get(c, "kind"), text: get(c, "text") });

function subdomainLinks(ws, sc, hosts) {
  const impacts = impactHits(ws, sc);
  const deliverables = deliverableHits(ws, sc);
  return {
    goals: goalHitsOf(ws, sc, [...impacts, ...deliverables]),
    impacts,
    deliverables,
    systems: systemsOf(ws, sc, hosts),
    constraints_mentioning: ws.constraints.filter((c) => mentions(sc, get(c, "text"))).map(constraintRow),
  };
}

function subdomainRow(ws, s) {
  const sc = scopeOf(ws, s);
  const hosts = hostsOf(ws, sc.sid);
  return { ...subdomainHead(ws, s, sc, hosts), ...stormRows(ws, sc), ...subdomainLinks(ws, sc, hosts) };
}

function scaleRows(ws) {
  const scale = or(get(ws.m, "scale_target"), or(get(ws.u, "scale_target"), {}));
  const n = ws.subs.length;
  return { scale_target: scale, teams: get(scale, "teams"), subdomain_count: n, core_cap: Math.max(2, Math.floor(n / 2)) };
}

function headerOf(ws) {
  return {
    ddd_dir: ws.ddd,
    project: or(get(ws.m, "project"), get(or(get(ws.u, "system"), {}), "name")),
    mode: get(ws.m, "mode"),
    depth: get(ws.m, "depth"),
    ...scaleRows(ws),
  };
}

const goalRow = (g) => ({ id: get(g, "id"), statement: get(g, "statement"), metric: get(g, "metric"), target: get(g, "target"), horizon: get(g, "horizon") });
const existingRow = (s) => ({ name: get(s, "name"), role: get(s, "role"), will: get(s, "will"), alternative_today: get(s, "will") === "replace" });
const regulatoryRows = (ws) => ws.constraints.filter((c) => get(c, "kind") === "regulatory").map((c) => ({ id: get(c, "id"), text: get(c, "text") }));

function understandRows(ws) {
  return {
    value_propositions: get(or(get(ws.u, "business_model"), {}), "value_propositions", []),
    goals: [...ws.goals.values()].map(goalRow),
    existing_systems: ws.existing.map(existingRow),
    alternatives: get(ws.u, "alternatives"),
    regulatory_constraints: regulatoryRows(ws),
  };
}

const isForStrategize = (x) => list(or(get(x, "for"), [])).includes("strategize");
const noteRow = (step) => (x) => ({ from: step, id: get(x, "id"), kind: get(x, "kind", "other"), text: get(x, "text") });
const notesOf = (step, art) => listOf(art, "notes_for_downstream").filter(isForStrategize).map(noteRow(step));
const upstreamNotes = (ws) => [...notesOf("understand", ws.u), ...notesOf("discover", ws.d), ...notesOf("decompose", ws.dc)];

function resultOf(ws) {
  return {
    ...headerOf(ws),
    ...understandRows(ws),
    upstream_notes: upstreamNotes(ws),
    subdomains: ws.subs.map((s) => subdomainRow(ws, s)),
  };
}

const joinOr = (xs) => (xs.length ? xs.join(", ") : "none");
const teamsText = (teams, missing) => (teams !== null ? pyStr(teams) : missing);

function headerLines(r) {
  const scale = r.scale_target;
  return [
    `DDD workspace: ${r.ddd_dir} · project ${pyStr(r.project)} · mode ${pyStr(r.mode)} · depth ${pyStr(r.depth)} · ` +
      `scale ${pyStr(get(scale, "deployables_min", "?"))}–${pyStr(get(scale, "deployables_max", "?"))} deployables / ${teamsText(r.teams, "?")} team(s)`,
    `${r.subdomain_count} subdomains → core cap max(2, n // 2) = ${r.core_cap}; decisive cores (both scores ≥ 8) should not exceed teams (${teamsText(r.teams, "unknown")})`,
    `value propositions: ${joinOr(list(r.value_propositions).map(pyStr))}`,
  ];
}

const goalText = (g) => `${pyStr(g.id)} ${pyStr(g.statement)} — ${pyStr(g.metric)} → ${pyStr(g.target)} (${pyStr(g.horizon)})`;
const existingText = (s) => `${pyStr(s.name)} (${pyStr(s.role)}; ${pyStr(s.will)}${s.alternative_today ? "; ALTERNATIVE TODAY" : ""})`;
const noteText = (x) => `[${x.from} ${pyStr(x.id)}] (${pyStr(x.kind)}) ${pyStr(x.text)}`;

function alternativesLines(r) {
  return truthy(r.alternatives) ? [`alternatives (from understand): ${pyDumps(r.alternatives, { ensureAscii: false })}`] : [];
}

function contextLines(r) {
  return [
    "goals: " + joinOr(r.goals.map(goalText)),
    "existing systems: " + joinOr(r.existing_systems.map(existingText)),
    ...alternativesLines(r),
    "regulatory constraints: " + joinOr(r.regulatory_constraints.map((c) => `${pyStr(c.id)} ${pyStr(c.text)}`)),
    "upstream notes for strategize: " + joinOr(r.upstream_notes.map(noteText)),
  ];
}

const titleLine = (s) => `\n== ${pyStr(s.id)} — ${pyStr(or(s.name, s.id))}` + (truthy(s.description) ? `  (${pyStr(s.description)})` : "");
const hostText = (h) => `${pyStr(h.id)} (ISH ${pyStr(or(h.ish_verdict, "?"))}; co-hosted: ${joinOr(h.co_hosted.map(pyStr))}; wraps: ${joinOr(list(h.wraps).map(pyStr))})`;
const capText = (r) => `${pyStr(r.id)}=${pyStr(or(r.evolution, r.known ? "UNKNOWN" : "NOT IN UNDERSTAND"))}`;
const LEAST_UNKNOWN = "none — infer from existing systems / description and log it";
const capabilityLine = (s) => "   capabilities: " + joinOr(s.capabilities.map(capText)) + ` → least evolved: ${pyStr(or(s.least_evolved, LEAST_UNKNOWN))}`;
const policyText = (p) => `${pyStr(p.id)} (${pyStr(p.when)} → ${list(p.then).map(pyStr).join(", ")})`;
const hotspotText = (h) => `${pyStr(h.id)} ${pyStr(h.kind)} @${pyStr(h.near)}: ${pyStr(h.text)}`;

function eventLine(s) {
  const piv = s.events.filter((e) => e.pivotal).map((e) => pyStr(e.id));
  return `   events ${s.events.length} (pivotal: ${joinOr(piv)}) / commands ${s.commands.length}; policies on its events: `
    + joinOr(s.policies_on_its_events.map(policyText))
    + "; hotspots near: " + joinOr(s.hotspots_near.map(hotspotText));
}

const aggregateText = (g) => `${pyStr(g.id)} (handles ${list(g.handles).length}, emits ${list(g.emits).length})`;
const NO_GOALS = "none — say so in the rationale (goal_ids: [])";
const goalsText = (goals) => (Object.keys(goals).length ? joinOr(Object.entries(goals).map(([g, v]) => `${g} (${v.join("; ")})`)) : NO_GOALS);
const impactText = (i) => `${pyStr(i.id)} ${i.how} "${pyStr(i.change)}"`;
const deliverableText = (x) => `${pyStr(x.id)} ${pyStr(x.priority)} ${x.how} "${pyStr(x.description)}"`;

function goalLine(s) {
  return "   goals: " + goalsText(s.goals)
    + "; impacts: " + joinOr(s.impacts.map(impactText))
    + "; deliverables: " + joinOr(s.deliverables.map(deliverableText));
}

const systemText = (x) => `${pyStr(x.name)} (${x.via}${truthy(x.will) ? "; " + pyStr(x.will) : ""})`;
const constraintText = (c) => `${pyStr(c.id)} ${pyStr(c.kind)}: ${pyStr(c.text)}`;

function systemLine(s) {
  return "   systems touched: " + joinOr(s.systems.map(systemText))
    + "; constraints mentioning it: " + joinOr(s.constraints_mentioning.map(constraintText));
}

function subdomainLines(s) {
  return [
    titleLine(s),
    "   context: " + joinOr(s.contexts.map(hostText)),
    capabilityLine(s),
    eventLine(s),
    "   aggregate candidates: " + joinOr(s.aggregate_candidates.map(aggregateText)),
    goalLine(s),
    systemLine(s),
  ];
}

const textLines = (r) => [...headerLines(r), ...contextLines(r), ...r.subdomains.flatMap(subdomainLines)];

function printResult(ws, json) {
  const result = resultOf(ws);
  out(json ? pyDumps(result, { indent: 2, ensureAscii: false }) : textLines(result).join("\n"));
  return 0;
}

function withUpstream(ddd, dc, json) {
  const upstream = readUpstream(ddd);
  return upstream.rc ?? printResult(modelOf(ddd, dc, upstream), json);
}

function worksheet(args) {
  const ddd = path.resolve(args.dir);
  const read = readDecompose(path.join(ddd, "03-decompose", "decompose.json"));
  return read.rc ?? withUpstream(ddd, read.value, args.json);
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
