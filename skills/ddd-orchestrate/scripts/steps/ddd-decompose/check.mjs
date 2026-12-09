import fs from "node:fs";
import path from "node:path";
import { pyDumps, pyEq, pyRepr, pyStr } from "../../lib/jsonschema.mjs";
import { now } from "../../lib/manifest.mjs";

const HELP = `usage: ddd decompose check [-h] [--stamp] [--write-map] [--sync-glossary]
                          [--json]
                          ddd_dir

Pre-validation checks for a draft ddd/03-decompose/decompose.json, plus three deterministic
writers. Complements ddd validate (which owns schema and cross-step checks);
this script covers what the validator does not, and does it on a draft before you commit to it.

Usage:
  ddd decompose check <ddd-dir> [--stamp] [--write-map] [--sync-glossary] [--json]

Checks:
  ownership matrix     events / commands / aggregates per context; orphans and duplicates (aggregates too)
  aggregate candidates a candidate whose handles/emits are owned by several contexts (note: deliberate
                       split? log an assumption + a kind:boundary note for code); listed owner vs real owner
  subdomain coverage   every subdomain in >= 1 context; a subdomain's events/commands owned by its contexts
  heuristics           heuristics_applied slugs against the documented list (warning on unknown;
                       note when a subdomain lists only secondary lenses)
  relationships        endpoints are context ids (never an external system), no self-loops, no duplicate
                       ordered pairs, every context connected (or an explicit separate-ways), ids R1.. unique
  wraps                bounded_contexts[].wraps names a discover external system or an understand existing system
  ISH                  a verdict on every context; 'merge' with no own terms -> consider merging the context;
                       'unsure' / 'merge' without a notes_for_downstream entry for organise -> note
  notes / deprecated   notes_for_downstream shape {id N.., text, for[later steps], kind}; deprecated shape
                       {id, collection, reason, since} (contract section 7)
  capabilities         understand.json capabilities not assigned to any subdomain
  scale                context count vs the band derived from manifest.scale_target
  ids                  kebab-case context/subdomain ids
  timestamps           produced_at later than discover.json (otherwise ddd validate marks the step stale)
Writers (all patch the named key in place — the rest of the file's formatting is untouched):
  --stamp              set produced_at to now (UTC, ISO-8601 Z); re-run after every edit of the JSON
  --write-map          regenerate context_map_mermaid from relationships[]
  --sync-glossary      append missing '## <Context> context' sections / '**Term** — meaning' lines to
                       glossary.md; idempotent (never rewrites existing lines)
Exit 0 = no errors (warnings allowed), 1 = errors, 2 = usage / IO.

positional arguments:
  ddd_dir

options:
  -h, --help       show this help message and exit
  --stamp
  --write-map
  --sync-glossary
  --json
`;
const USAGE = HELP.split("\n\n")[0];

const KEBAB = /^[a-z0-9]+(-[a-z0-9]+)*$/;
const MUTUAL = new Set(["partnership", "shared-kernel"]);
const PRIMARY = ["language-boundary", "pivotal-event", "actor", "data-ownership", "rate-of-change", "regulatory", "external-system"];
const SECONDARY = ["capability", "coupling"];
const NOTE_KINDS = ["language", "boundary", "process", "risk", "decision", "other"];
const LATER_STEPS = ["strategize", "connect", "organise", "balance", "define", "code"];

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
const setMinus = (a, b) => [...a].filter((x) => !b.has(x));
const padR = (v, n) => pyStr(v).padEnd(n);
const escapeRe = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

function load(file) {
  return JSON.parse(fs.readFileSync(file, "utf8"));
}

function ids(items) {
  return list(items).filter((x) => isDict(x) && get(x, "id") !== null).map((x) => x.id);
}

function slug(s) {
  return pyStr(s).toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "");
}

function scaleBand(scale) {
  const lo = get(scale || {}, "deployables_min");
  const hi = get(scale || {}, "deployables_max");
  if (hi === null) return [1, 2, 6, "no scale target in manifest — assuming 1–3 deployables"];
  const aim = hi <= 3 ? [2, 6] : hi <= 9 ? [4, 10] : [6, 15];
  return [or(lo, 1), aim[0], aim[1], `deployables ${pyStr(lo)}–${pyStr(hi)}`];
}

function parseTs(s) {
  if (s === null || s === undefined) return null;
  const t = Date.parse(pyStr(s).replace("Z", "+00:00"));
  return Number.isNaN(t) ? null : t;
}

export function renderMap(dc) {
  const node = (cid) => pyStr(cid).replace(/-/g, "_");
  const lines = ["flowchart LR"];
  for (const b of list(get(dc, "bounded_contexts", []))) {
    lines.push(`  ${node(get(b, "id"))}["${pyStr(or(get(b, "name"), get(b, "id")))}"]`);
  }
  for (const r of list(get(dc, "relationships", []))) {
    const label = `${pyStr(get(r, "id"))} ${pyStr(get(r, "pattern"))}` + (MUTUAL.has(get(r, "pattern")) ? " (mutual)" : "");
    const arrow = get(r, "pattern") === "separate-ways" ? "-.-" : "-->";
    lines.push(`  ${node(get(r, "upstream"))} ${arrow}|"${label}"| ${node(get(r, "downstream"))}`);
  }
  return lines.join("\n");
}

function patchStringKey(text, key, value) {
  const re = new RegExp('("' + escapeRe(key) + '"\\s*:\\s*)("(?:[^"\\\\]|\\\\.)*")');
  const m = re.exec(text);
  if (!m) return null;
  const start = m.index + m[1].length;
  return text.slice(0, start) + JSON.stringify(value) + text.slice(start + m[2].length);
}

function writeBack(file, text, dc, patches) {
  const expected = { ...dc, ...patches };
  let next = text;
  for (const [k, v] of Object.entries(patches)) next = next !== null ? patchStringKey(next, k, v) : null;
  let ok;
  try {
    ok = next !== null && pyEq(JSON.parse(next), expected);
  } catch {
    ok = false;
  }
  let mode = "in-place";
  if (!ok) {
    const m = /\n([ \t]+)"/.exec(text);
    next = JSON.stringify(expected, null, m ? m[1] : 2) + "\n";
    mode = "re-dumped (a key was missing or the patch did not round-trip)";
  }
  fs.writeFileSync(file, next);
  return mode;
}

function syncGlossary(gpath, dc) {
  const text = fs.existsSync(gpath) ? fs.readFileSync(gpath, "utf8") : "# Ubiquitous language\n\n## Shared\n";
  const lines = text.replace(/\n+$/, "").split("\n");
  const blocks = [[null, []]];
  for (const ln of lines) {
    if (ln.startsWith("## ")) blocks.push([ln.trim(), []]);
    else blocks[blocks.length - 1][1].push(ln);
  }
  const added = [];
  const TERM = /^\*\*(.+?)\*\*/;
  for (const b of list(get(dc, "bounded_contexts", []))) {
    const terms = list(get(b, "terms", [])).filter((t) => isDict(t) && truthy(get(t, "term")));
    if (!terms.length) continue;
    const heading = `## ${pyStr(or(get(b, "name"), get(b, "id")))} context`;
    let idx = blocks.findIndex(([h]) => h && h.toLowerCase() === heading.toLowerCase());
    if (idx < 0) {
      blocks.push([heading, []]);
      idx = blocks.length - 1;
      added.push(heading);
    }
    const existing = new Set(blocks[idx][1].map((l) => TERM.exec(l)).filter(Boolean).map((m) => m[1].trim().toLowerCase()));
    for (const t of terms) {
      if (!existing.has(pyStr(t.term).trim().toLowerCase())) {
        const line = `**${pyStr(t.term)}** — ${pyStr(get(t, "meaning_here", "") ?? "").trim()}`;
        blocks[idx][1].push(line);
        added.push(line);
      }
    }
  }
  if (added.length) {
    const result = [];
    for (const [h, body] of blocks) {
      while (body.length && body[body.length - 1] === "") body.pop();
      if (h) { result.push(""); result.push(h); }
      result.push(...body);
    }
    fs.writeFileSync(gpath, result.join("\n").replace(/^\n+|\n+$/g, "") + "\n");
  }
  return added;
}

function parseArgs(argv) {
  const flags = { "--stamp": "stamp", "--write-map": "writeMap", "--sync-glossary": "syncGlossary", "--json": "json" };
  const res = { stamp: false, writeMap: false, syncGlossary: false, json: false, dir: null };
  let onlyPositional = false;
  const positional = [];
  for (const a of argv) {
    if (!onlyPositional && a === "--") { onlyPositional = true; continue; }
    if (!onlyPositional && a.startsWith("-") && a.length > 1) {
      if (a === "-h" || a === "--help") return { help: true };
      const name = a.includes("=") ? a.slice(0, a.indexOf("=")) : a;
      const matches = Object.keys(flags).filter((f) => f.startsWith(name));
      if (matches.length !== 1) throw new UsageError(matches.length ? `ambiguous option: ${name} could match ${matches.join(", ")}` : `unrecognized arguments: ${a}`);
      if (a.includes("=")) throw new UsageError(`argument ${matches[0]}: ignored explicit argument '${a.slice(a.indexOf("=") + 1)}'`);
      res[flags[matches[0]]] = true;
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

function fail(message) {
  err(message);
  return { rc: 2 };
}

const rethrow = (e) => { throw e; };

function attempt(run, onError) { try { return run(); } catch (e) { return onError(e); } }

const usageFailure = (e) => (e instanceof UsageError ? fail(`${USAGE}\nddd decompose check: error: ${e.message}`) : rethrow(e));
const parseCli = (argv) => attempt(() => ({ args: parseArgs(argv) }), usageFailure);

function parseDraft(file) {
  const text = fs.readFileSync(file, "utf8");
  return { text, dc: JSON.parse(text) };
}

const invalidDraft = (file) => (e) => fail(`error: invalid JSON in ${file}: ${e.message}`);
const missingDraft = (file) => fail(`error: ${file} not found`);
const readDecompose = (file) => (fs.existsSync(file) ? attempt(() => parseDraft(file), invalidDraft(file)) : missingDraft(file));
const loadIfExists = (file, fallback) => (fs.existsSync(file) ? load(file) : fallback);

function loadUpstream(ddd) {
  return {
    d: loadIfExists(path.join(ddd, "02-discover", "discover.json"), null),
    u: loadIfExists(path.join(ddd, "01-understand", "understand.json"), {}),
    m: loadIfExists(path.join(ddd, "manifest.json"), {}),
  };
}

const readUpstream = (ddd) => attempt(() => loadUpstream(ddd), (e) => fail(`error: ${e.message}`));
const withUpstream = (base, upstream) => (upstream.rc === undefined ? { ...base, ...upstream } : upstream);

function readWorkspace(dir) {
  const ddd = path.resolve(dir);
  const file = path.join(ddd, "03-decompose", "decompose.json");
  const draft = readDecompose(file);
  return draft.rc === undefined ? withUpstream({ ddd, file, ...draft }, readUpstream(ddd)) : draft;
}

const issue = (cond, level, text) => (cond ? [[level, text]] : []);
const contextsOf = (dc) => list(get(dc, "bounded_contexts", []));
const subdomainsOf = (dc) => list(get(dc, "subdomains", []));
const contextVerdict = (b) => get(or(get(b, "independent_service_check"), {}), "verdict");
const eqTo = (v) => (x) => pyEq(x, v);
const hasDuplicates = (xs) => new Set(xs).size !== xs.length;
const hasName = (s) => truthy(get(s, "name"));
const nameSlug = (s) => slug(get(s, "name"));

function knownExternals(d, u) {
  const discovered = ids(get(d || {}, "external_systems")).map(slug);
  const existing = list(get(u, "existing_systems", [])).filter(hasName).map(nameSlug);
  return new Set([...discovered, ...existing]);
}

const kebabIssues = (cid) => issue(!KEBAB.test(pyStr(cid)), "warnings", `id '${pyStr(cid)}' is not kebab-case`);

const idIssues = (subIds, ctxIds) => [
  ...[...subIds, ...ctxIds].flatMap(kebabIssues),
  ...issue(hasDuplicates(ctxIds), "errors", "duplicate bounded context ids"),
  ...issue(hasDuplicates(subIds), "errors", "duplicate subdomain ids"),
];

function emptyContextIssues(b, cid) {
  const empty = !list(get(b, "owns_events", [])).length && !list(get(b, "owns_commands", [])).length;
  return issue(empty, "warnings", `context '${cid}' owns no events and no commands — is it a context or a note?`);
}

const mergeNote = (cid) => `context '${cid}' verdict=merge and no terms of its own — consider merging it into its neighbour (fewer, coarser contexts)`;

const verdictIssues = (b, cid, verdict) => (truthy(verdict)
  ? issue(verdict === "merge" && !truthy(get(b, "terms")), "notes", mergeNote(cid))
  : [["errors", `context '${cid}' has no independent_service_check.verdict`]]);

const subdomainRefIssues = (cid, subIds) => (s) =>
  issue(!subIds.some(eqTo(s)), "errors", `context '${cid}' references unknown subdomain '${pyStr(s)}'`);

const wrapIssues = (cid, extKnown) => (w) => issue(extKnown.size > 0 && !extKnown.has(slug(w)), "warnings",
  `context '${cid}' wraps '${pyStr(w)}' — not a discover external system id or an understand existing system name`);

function contextIssues(subIds, extKnown, b) {
  const cid = pyStr(get(b, "id"));
  return [
    ...emptyContextIssues(b, cid),
    ...verdictIssues(b, cid, contextVerdict(b)),
    ...list(get(b, "subdomains", [])).flatMap(subdomainRefIssues(cid, subIds)),
    ...list(or(get(b, "wraps", []), [])).flatMap(wrapIssues(cid, extKnown)),
  ];
}

const matrixRow = (b) => ({
  context: get(b, "id"),
  events: list(get(b, "owns_events", [])).length,
  commands: list(get(b, "owns_commands", [])).length,
  aggregates: list(get(b, "owns_aggregates", [])).length,
  subdomains: get(b, "subdomains", []),
  verdict: contextVerdict(b),
  wraps: get(b, "wraps", []),
});

const KINDS = ["events", "commands", "aggregates"];
const OWNS_KEY = { events: "owns_events", commands: "owns_commands", aggregates: "owns_aggregates" };
const DISCOVER_KEY = { events: "events", commands: "commands", aggregates: "aggregate_candidates" };
const byKind = (fn) => Object.fromEntries(KINDS.map(fn));

function addOwner(owners, cid, x) {
  owners.set(x, [...(owners.get(x) ?? []), cid]);
}

const addContextOwners = (owners, kind) => (b) => list(get(b, OWNS_KEY[kind], [])).forEach(addOwner.bind(null, owners, get(b, "id")));

function ownersOf(ctxs, kind) {
  const owners = new Map();
  ctxs.forEach(addContextOwners(owners, kind));
  return owners;
}

const ownership = (ctxs) => byKind((k) => [k, ownersOf(ctxs, k)]);
const discoveredIds = (d, hasD) => byKind((k) => [k, new Set(hasD ? ids(get(d, DISCOVER_KEY[k])) : [])]);
const ownedTwice = ([, o]) => o.length > 1;
const sharedOf = (owners) => Object.fromEntries([...owners].filter(ownedTwice));
const orphansOf = (all, owners) => sorted(setMinus(all, new Set(owners.keys())));
const unknownOf = (all, owners) => sorted(setMinus(new Set(owners.keys()), all));

function ownershipGaps(own, discovered, hasD) {
  return {
    orphans: byKind((k) => [k, orphansOf(discovered[k], own[k])]),
    dupes: byKind((k) => [k, sharedOf(own[k])]),
    unknown: hasD ? byKind((k) => [k, unknownOf(discovered[k], own[k])]) : {},
  };
}

const orphanIssue = (one) => (x) => ["warnings", `${one} '${pyStr(x)}' is not owned by any context`];
const sharedIssue = (one) => ([x, o]) => ["warnings", `${one} '${x}' owned by several contexts: ${pyRepr(o)}`];
const unknownStepIssue = (one) => (x) => ["errors", `${one} '${pyStr(x)}' is not in discover.json`];
const unknownAggregateIssue = (x) => ["warnings", `aggregate '${pyStr(x)}' is not in discover.json aggregate_candidates`];

const stepGapIssues = (gaps, kind, one) => [
  ...gaps.orphans[kind].map(orphanIssue(one)),
  ...Object.entries(gaps.dupes[kind]).map(sharedIssue(one)),
  ...(gaps.unknown[kind] ?? []).map(unknownStepIssue(one)),
];

const aggregateGapIssues = (gaps) => [
  ...gaps.orphans.aggregates.map(orphanIssue("aggregate candidate")),
  ...Object.entries(gaps.dupes.aggregates).map(sharedIssue("aggregate")),
  ...(gaps.unknown.aggregates ?? []).map(unknownAggregateIssue),
];

const homeOf = (where, x) => (o) => (where[o] ??= []).push(x);
const addHome = (where, owners, x) => (owners.get(x) ?? []).forEach(homeOf(where, x));

function aggregateHomes(own, ag) {
  const where = {};
  list(get(ag, "handles", [])).forEach(addHome.bind(null, where, own.commands));
  list(get(ag, "emits", [])).forEach(addHome.bind(null, where, own.events));
  return { ag, where, homes: Object.keys(where) };
}

const straddles = (placed) => placed.homes.length > 1;

const straddleNote = (ag, where) => `aggregate candidate '${pyStr(get(ag, "id"))}' straddles contexts ${pyRepr(where)} — deliberate split (language/data ownership win)? ` +
  "log an assumption and a kind:boundary note for code; otherwise move the boundary";

const listedNote = (ag, homes, listed) => `aggregate '${pyStr(get(ag, "id"))}' is listed under ${pyRepr(listed)} but its commands/events are owned by ${pyRepr(homes)}`;

function aggregateIssues(own, placed) {
  const listed = own.aggregates.get(get(placed.ag, "id")) ?? [];
  const misplaced = placed.homes.length === 1 && listed.length > 0 && !pyEq(listed, placed.homes);
  return [
    ...issue(straddles(placed), "notes", straddleNote(placed.ag, placed.where)),
    ...issue(misplaced, "notes", listedNote(placed.ag, placed.homes, listed)),
  ];
}

const ownershipIssues = (own, gaps, placed) => [
  ...stepGapIssues(gaps, "events", "event"),
  ...stepGapIssues(gaps, "commands", "command"),
  ...aggregateGapIssues(gaps),
  ...placed.flatMap(aggregateIssues.bind(null, own)),
];

function checkOwnership(dc, d) {
  const hasD = truthy(d);
  const own = ownership(contextsOf(dc));
  const gaps = ownershipGaps(own, discoveredIds(d, hasD), hasD);
  const placed = list(get(d || {}, "aggregate_candidates", [])).map(aggregateHomes.bind(null, own));
  return { gaps, straddling: placed.filter(straddles).map((p) => get(p.ag, "id")), issues: ownershipIssues(own, gaps, placed) };
}

const hostsSubdomain = (sid) => (b) => list(get(b, "subdomains", [])).some(eqTo(sid));
const ownedBy = (owners, key) => new Set(owners.flatMap((b) => list(get(b, key, []))));
const isSecondary = (h) => SECONDARY.includes(h);
const isKnownHeuristic = (h) => PRIMARY.includes(h) || isSecondary(h);

const unownedIssues = (sid, what, owned) => (x) =>
  issue(!owned.has(x), "warnings", `subdomain '${pyStr(sid)}' lists ${what} '${pyStr(x)}' but none of its contexts owns it`);

const unknownHeuristicIssues = (sid) => (h) => issue(!isKnownHeuristic(h), "warnings",
  `subdomain '${pyStr(sid)}' heuristics_applied has unknown slug '${pyStr(h)}' — use one of ${pyRepr([...PRIMARY, ...SECONDARY])}`);

const secondaryNote = (sid, hs) => `subdomain '${pyStr(sid)}' lists only secondary lenses ${pyRepr(hs)} — they confirm a boundary; name the primary heuristic that decided it`;

const heuristicIssues = (sid, hs) => (hs.length
  ? [...hs.flatMap(unknownHeuristicIssues(sid)), ...issue(hs.every(isSecondary), "notes", secondaryNote(sid, hs))]
  : [["warnings", `subdomain '${pyStr(sid)}' has no heuristics_applied — which heuristic decided this boundary?`]]);

const spreadNote = (sid, owners) => `subdomain '${pyStr(sid)}' spans ${owners.length} contexts ${pyRepr(owners.map((b) => get(b, "id")))} — deliberate? log an assumption`;

const listedItemIssues = (s, sid, owners) => [
  ...list(get(s, "events", [])).flatMap(unownedIssues(sid, "event", ownedBy(owners, "owns_events"))),
  ...list(get(s, "commands", [])).flatMap(unownedIssues(sid, "command", ownedBy(owners, "owns_commands"))),
];

function subdomainIssues(ctxs, covered, s) {
  const sid = get(s, "id");
  const owners = ctxs.filter(hostsSubdomain(sid));
  return [
    ...issue(!covered.has(sid), "errors", `subdomain '${pyStr(sid)}' is not covered by any bounded context`),
    ...listedItemIssues(s, sid, owners),
    ...issue(owners.length > 1, "notes", spreadNote(sid, owners)),
    ...heuristicIssues(sid, list(or(get(s, "heuristics_applied"), []))),
  ];
}

function allSubdomainIssues(dc) {
  const ctxs = contextsOf(dc);
  const covered = new Set(ctxs.flatMap((b) => list(get(b, "subdomains", []))));
  return subdomainsOf(dc).flatMap(subdomainIssues.bind(null, ctxs, covered));
}

const EXTERNAL_HINT = " (an external system is never an endpoint — the context that wraps or adapts it is)";

const endpointIssues = (known, rid, end) => issue(!known.ctxIds.some(eqTo(end)), "errors",
  `relationship '${pyStr(rid)}': '${pyStr(end)}' is not a bounded context id${known.extKnown.has(slug(end)) ? EXTERNAL_HINT : ""}`);

const isUndirected = (pattern) => MUTUAL.has(pattern) || pattern === "separate-ways";

function pairKey(r) {
  const ends = [get(r, "upstream"), get(r, "downstream")];
  return isUndirected(get(r, "pattern")) ? JSON.stringify(sorted(ends.map(pyStr))) : JSON.stringify(ends);
}

const relationshipIdIssues = (seen, rid) => [
  ...issue(seen.ids.has(rid), "errors", `duplicate relationship id '${pyStr(rid)}'`),
  ...issue(!/^R\d+$/.test(pyStr(rid)), "warnings", `relationship id '${pyStr(rid)}' should look like R1, R2, …`),
];

function relationshipLinkIssues(known, seen, r) {
  const rid = get(r, "id");
  const up = get(r, "upstream");
  const down = get(r, "downstream");
  return [
    ...endpointIssues(known, rid, up),
    ...endpointIssues(known, rid, down),
    ...issue(pyEq(up, down), "errors", `relationship '${pyStr(rid)}' is a self-loop`),
    ...issue(seen.pairs.has(pairKey(r)), "warnings", `relationship '${pyStr(rid)}' duplicates an earlier one between ${pyStr(up)} and ${pyStr(down)}`),
    ...issue(!truthy(get(r, "description")), "warnings", `relationship '${pyStr(rid)}' has no description — say what crosses and why this direction/pattern`),
  ];
}

function remember(seen, r) {
  seen.ids.add(get(r, "id"));
  seen.pairs.add(pairKey(r));
  seen.connected.add(get(r, "upstream"));
  seen.connected.add(get(r, "downstream"));
}

function relationshipIssues(known, seen, r) {
  const issues = [...relationshipIdIssues(seen, get(r, "id")), ...relationshipLinkIssues(known, seen, r)];
  remember(seen, r);
  return issues;
}

const unconnectedIssues = (ctxIds, connected) => (ctxIds.length > 1
  ? ctxIds.flatMap((cid) => issue(!connected.has(cid), "warnings", `context '${pyStr(cid)}' has no relationship — add one or an explicit separate-ways`))
  : []);

function allRelationshipIssues(dc, extKnown) {
  const known = { ctxIds: ids(contextsOf(dc)), extKnown };
  const seen = { pairs: new Set(), ids: new Set(), connected: new Set() };
  const issues = list(get(dc, "relationships", [])).flatMap(relationshipIssues.bind(null, known, seen));
  return [...issues, ...unconnectedIssues(known.ctxIds, seen.connected)];
}

const noteTargets = (n) => list(or(get(n, "for"), []));

const noteTargetIssues = (n, nid) => (s) => issue(get(n, "from") !== "balance" && !LATER_STEPS.includes(s), "warnings",
  `note '${nid}': 'for' entry '${pyStr(s)}' is not a later step name ${pyRepr(LATER_STEPS)} (bare names, no 'ddd-' prefix)`);

function noteIssues(n) {
  const nid = pyStr(get(n, "id"));
  return [
    ...issue(!/^N\d+$/.test(nid), "warnings", `note '${nid}': id should look like N1, N2, …`),
    ...issue(!noteTargets(n).length, "warnings", `note '${nid}': 'for' is empty — name the later step(s) it is addressed to`),
    ...noteTargets(n).flatMap(noteTargetIssues(n, nid)),
    ...issue(!NOTE_KINDS.includes(get(n, "kind")), "warnings", `note '${nid}': kind '${pyStr(get(n, "kind"))}' is not one of ${pyRepr(sorted(NOTE_KINDS))}`),
    ...issue(!truthy(get(n, "text")), "warnings", `note '${nid}' has no text`),
  ];
}

const isModuleVerdict = (b) => ["unsure", "merge"].includes(contextVerdict(b));

const verdictNote = (b) => `context '${pyStr(get(b, "id"))}' ISH verdict=${contextVerdict(b)} (a module, not a deployable) — no notes_for_downstream entry addressed to organise carries that decision`;

function unhandedVerdictIssues(ctxs, notes) {
  const b = ctxs.find(isModuleVerdict);
  const forOrganise = notes.flatMap(noteTargets).includes("organise");
  return issue(b !== undefined && !forOrganise, "notes", verdictNote(b));
}

const DEPRECATED_SHAPE = "use the contract shape {id, collection, reason, since} — collection names the list it left (open_questions, assumptions, relationships, …)";

const deprecatedIssues = (x) => issue(!has(x, "collection") || has(x, "kind"), "warnings", `deprecated '${pyStr(get(x, "id"))}': ${DEPRECATED_SHAPE}`);

function allNoteIssues(dc) {
  const notes = list(or(get(dc, "notes_for_downstream", []), []));
  return [
    ...notes.flatMap(noteIssues),
    ...unhandedVerdictIssues(contextsOf(dc), notes),
    ...list(or(get(dc, "deprecated", []), [])).flatMap(deprecatedIssues),
  ];
}

const capabilityIssue = (c) => ["warnings", `capability '${pyStr(c)}' (understand) is not assigned to any subdomain`];

function capabilityIssues(dc, u) {
  const caps = new Set(ids(get(u, "capabilities")));
  const used = new Set(subdomainsOf(dc).flatMap((s) => list(get(s, "capabilities", []))));
  return sorted(setMinus(caps, used)).map(capabilityIssue);
}

const floorWarning = (n, floor) => `${n} contexts but the scale target needs at least ${pyStr(floor)} deployables — a deployable cannot be half a context`;
const bandNote = (n, [, aimLo, aimHi, label]) => `${n} contexts; band for ${label} is ${aimLo}–${aimHi} — fine if deliberate, say why in subdomains.md §1`;
const inBand = (n, [, aimLo, aimHi]) => aimLo <= n && n <= aimHi;

const scaleIssues = (n, band) => (n < band[0]
  ? [["warnings", floorWarning(n, band[0])]]
  : issue(!inBand(n, band), "notes", bandNote(n, band)));

const staleWarning = (dc, d) => `produced_at ${pyStr(get(dc, "produced_at"))} is not later than discover's ${pyStr(get(d, "produced_at"))} — run with --stamp (ddd validate will mark decompose stale)`;

function timestampIssues(dc, d) {
  const td = parseTs(get(d, "produced_at"));
  const tc = parseTs(get(dc, "produced_at"));
  return issue(truthy(d) && td !== null && tc !== null && tc <= td, "warnings", staleWarning(dc, d));
}

function shapeIssues(ws) {
  const subIds = ids(subdomainsOf(ws.dc));
  const extKnown = knownExternals(ws.d, ws.u);
  return [
    ...idIssues(subIds, ids(contextsOf(ws.dc))),
    ...contextsOf(ws.dc).flatMap(contextIssues.bind(null, subIds, extKnown)),
  ];
}

const coverageIssues = (ws, band) => [
  ...allNoteIssues(ws.dc),
  ...capabilityIssues(ws.dc, ws.u),
  ...scaleIssues(ids(contextsOf(ws.dc)).length, band),
  ...timestampIssues(ws.dc, ws.d),
];

const decomposeIssues = (ws, owned, band) => [
  ...shapeIssues(ws),
  ...owned.issues,
  ...allSubdomainIssues(ws.dc),
  ...allRelationshipIssues(ws.dc, knownExternals(ws.d, ws.u)),
  ...coverageIssues(ws, band),
];

const LEVELS = ["errors", "warnings", "notes"];
const textsAt = (issues, level) => issues.filter((i) => i[0] === level).map((i) => i[1]);
const toReport = (issues) => Object.fromEntries(LEVELS.map((level) => [level, textsAt(issues, level)]));

const stampPatch = (a) => (a.stamp ? { produced_at: now() } : {});
const mapPatch = (a, dc) => (a.writeMap ? { context_map_mermaid: renderMap(dc) } : {});
const writerPatches = (a, dc) => ({ ...stampPatch(a), ...mapPatch(a, dc) });
const patchWrite = (ws, patches) => (Object.keys(patches).length ? { write_mode: writeBack(ws.file, ws.text, ws.dc, patches), ...patches } : {});
const glossaryWrite = (a, ws) => (a.syncGlossary ? { glossary_added: syncGlossary(path.join(ws.ddd, "glossary.md"), ws.dc) } : {});
const applyWriters = (a, ws, patches) => ({ ...patchWrite(ws, patches), ...glossaryWrite(a, ws) });

function jsonLines(report, owned, ws, written) {
  const result = {
    ok: report.errors.length === 0, ...report, matrix: contextsOf(ws.dc).map(matrixRow), orphans: owned.gaps.orphans,
    duplicates: owned.gaps.dupes, straddling_aggregates: owned.straddling, written,
  };
  return [pyDumps(result, { indent: 2, ensureAscii: false })];
}

const MATRIX_COLUMNS = [["context", 24], ["events", 8], ["commands", 10], ["aggregates", 12], ["verdict", 11], ["wraps", 18]];
const padColumn = (v, i) => padR(v, MATRIX_COLUMNS[i][1]);

function matrixLine(row) {
  const wraps = or(list(row.wraps).map(pyStr).join(","), "-");
  const cells = [row.context, row.events, row.commands, row.aggregates, row.verdict, wraps];
  return cells.map(padColumn).join("") + list(row.subdomains).map(pyStr).join(", ");
}

function countsLine(dc, band) {
  const [floor, aimLo, aimHi, label] = band;
  const counts = `contexts=${contextsOf(dc).length} subdomains=${ids(subdomainsOf(dc)).length} relationships=${list(get(dc, "relationships", [])).length}`;
  return `${counts}   band for ${label}: ${aimLo}–${aimHi} (floor ${pyStr(floor)})`;
}

function matrixLines(ws, band) {
  const matrix = contextsOf(ws.dc).map(matrixRow);
  return [
    `DECOMPOSE CHECK — ${ws.file}`,
    countsLine(ws.dc, band),
    MATRIX_COLUMNS.map(([name, width]) => name.padEnd(width)).join("") + "subdomains",
    ...matrix.map(matrixLine),
  ];
}

const orphanLines = (d, orphans) => (truthy(d)
  ? [`orphans: events=${pyRepr(orphans.events)} commands=${pyRepr(orphans.commands)} aggregates=${pyRepr(orphans.aggregates)}`]
  : []);

const patchLines = (patches, written) => (Object.keys(patches).length
  ? [`\nwrote ${Object.keys(patches).join(", ")} (${written.write_mode})`,
    ...(has(patches, "produced_at") ? [`produced_at = ${patches.produced_at}`] : []),
    ...(has(patches, "context_map_mermaid") ? ["context_map_mermaid:\n" + patches.context_map_mermaid] : [])]
  : []);

const addedLine = (l) => `  + ${l}`;
const glossaryHeading = (added) => `\nglossary: ${added.length ? `added ${added.length} line(s)` : "nothing to add"}`;
const glossaryLines = (written) => (has(written, "glossary_added")
  ? [glossaryHeading(written.glossary_added), ...written.glossary_added.map(addedLine)]
  : []);

const findingLines = (items, noun, tag) => (items.length
  ? [`\n${items.length} ${noun}(s):`, ...items.map((x) => `  [${tag}] ${x}`)]
  : []);

const reportLines = (report) => [
  ...findingLines(report.errors, "error", "error"),
  ...findingLines(report.warnings, "warning", "warn"),
  ...report.notes.map((x) => `  (note) ${x}`),
  "\nRESULT: " + (report.errors.length === 0 ? "OK" : "FAIL"),
];

const textLines = (ws, owned, band, writes, report) => [
  ...matrixLines(ws, band),
  ...orphanLines(ws.d, owned.gaps.orphans),
  ...patchLines(writes.patches, writes.written),
  ...glossaryLines(writes.written),
  ...reportLines(report),
];

function evaluate(ws) {
  const owned = checkOwnership(ws.dc, ws.d);
  const band = scaleBand(or(get(ws.m, "scale_target"), get(ws.u, "scale_target")));
  return { owned, band, report: toReport(decomposeIssues(ws, owned, band)) };
}

const resultLines = (a, ws, result, writes) => (a.json
  ? jsonLines(result.report, result.owned, ws, writes.written)
  : textLines(ws, result.owned, result.band, writes, result.report));

function runCheck(a, ws) {
  const patches = writerPatches(a, ws.dc);
  Object.assign(ws.dc, patches);
  const result = evaluate(ws);
  const written = applyWriters(a, ws, patches);
  resultLines(a, ws, result, { patches, written }).forEach(out);
  return result.report.errors.length === 0 ? 0 : 1;
}

function printHelp() {
  process.stdout.write(HELP);
  return 0;
}

function checkWorkspace(a) {
  const ws = readWorkspace(a.dir);
  return ws.rc ?? runCheck(a, ws);
}

export function main(argv) {
  const cli = parseCli(argv);
  return cli.rc ?? (cli.args.help ? printHelp() : checkWorkspace(cli.args));
}

export default main;
