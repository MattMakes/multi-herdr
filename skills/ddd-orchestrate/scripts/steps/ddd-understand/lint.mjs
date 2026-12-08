import fs from "node:fs";
import path from "node:path";
import { pyDumps, pyRepr, pyStr } from "../../lib/jsonschema.mjs";

const USAGE = "usage: ddd understand lint [<ddd-dir>] [--json]";

const ID_RULES = [
  ["goals", "^G[1-9]\\d*$"],
  ["impacts", "^I[1-9]\\d*$"],
  ["deliverables", "^D[1-9]\\d*$"],
  ["constraints", "^C[1-9]\\d*$"],
  ["assumptions", "^A[1-9]\\d*$"],
  ["open_questions", "^Q[1-9]\\d*$"],
  ["notes_for_downstream", "^N[1-9]\\d*$"],
  ["capabilities", "^cap-[a-z0-9]+(?:-[a-z0-9]+)*$"],
  ["alternatives", "^alt-[a-z0-9]+(?:-[a-z0-9]+)*$"],
  ["actors", "^[a-z0-9]+(?:-[a-z0-9]+)*$"],
];
const ALT_KINDS = ["competitor", "incumbent-product", "spreadsheet", "manual-process", "in-house-tool", "do-nothing"];
const ASSUMED_SUFFIX = /\s*\(assumed\)\s*$/i;
const ALT_TABLE_HEADING = /^#{2,4}\s+(?:\d+[a-z]?[.)]?\s*)?alternatives today\b/im;
const VP_TABLE_HEADING = /^#{2,4}\s+(?:\d+[a-z]?[.)]?\s*)?value propositions?\b.*beats/im;
const DOWNSTREAM_STEPS = ["discover", "decompose", "strategize", "connect", "organise", "balance", "define", "code"];
const NOTE_KINDS = ["language", "boundary", "process", "risk", "decision", "other"];
const NOTES_HEADING = /^(#{2,4})\s+(?:\d+[a-z]?[.)]?\s*)?((?:notes?\b|.*\bnotes?\s+for\b|.*\bdownstream\b)[^\n]*?)\s*$/gim;
const PLACEHOLDER = /^(?:none|n\/?a|nil|—|–|-|\(none\)|no notes?)\.?$/i;
const DEPTH_CAPS = { light: [3, 8], standard: [4, 15], deep: [6, 30] };
const H2_REQUIRED = [
  "System", "Business Model Canvas", "Goals", "Impact map", "Capabilities",
  "Constraints", "Non-goals", "Existing systems", "Scale target",
  "Assumptions and open questions",
];
const TS_RE = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z$/;
const SOLUTION_WORDS = /\b(api|apis|microservices?|database|db|endpoints?|screens?|pages?|modules?|backend|frontend|ui|app|kafka|queue|lambda|kubernetes|k8s|react|postgres|mongo)\b/i;
const DELIVERABLE_VERBS = /^\s*(build|implement|add|create|develop|deploy|ship|integrate|migrate|write|design|set up|launch|introduce)\b/i;
const LIFECYCLES = ["greenfield", "brownfield", "rewrite"];
const ROLES = ["primary", "secondary", "off-stage"];
const DEPRECATED_KEYS = ["id", "collection", "reason", "since"];

const isDict = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
const has = (o, k) => isDict(o) && Object.prototype.hasOwnProperty.call(o, k);
const get = (o, k, dflt = null) => (has(o, k) ? o[k] : dflt);
const truthy = (v) => !(v === null || v === undefined || v === false || v === 0 || v === "" ||
  (Array.isArray(v) && v.length === 0) || (isDict(v) && Object.keys(v).length === 0));
const isStr = (v) => typeof v === "string";
// isinstance(v, int): bool is an int in Python; JSON.parse cannot tell 1.0 from 1.
const isInt = (v) => typeof v === "boolean" || (typeof v === "number" && Number.isInteger(v));
const listRepr = (xs) => pyRepr(xs);
const strip = (s) => s.trim();
const includes = (set, v) => set.has(v);
const inText = (needle, hay) => hay.includes(needle);
const pyMatch = (pattern, s) => new RegExp(pattern.replace(/\$$/, "\\n?$")).test(s);
const join = (xs, sep) => xs.map(pyStr).join(sep);
function splitlines(text) {
  const parts = text.split(/\r\n|[\n\r\v\f\x1c\x1d\x1e\x85\u2028\u2029]/);
  if (parts.length && parts[parts.length - 1] === "") parts.pop();
  return parts;
}
function escapeRe(s) {
  return s.replace(/[.*+?^${}()|[\]\\\/]/g, "\\$&");
}

class Report {
  constructor() { this.errors = []; this.warnings = []; this.info = []; }
  err(m) { this.errors.push(m); }
  warn(m) { this.warnings.push(m); }
  note(m) { this.info.push(m); }
}

function idsOf(items) {
  return (Array.isArray(items) ? items : []).filter(isDict).map((x) => get(x, "id"));
}
function listOr(v) {
  if (!truthy(v)) return [];
  return Array.isArray(v) ? v : (isDict(v) ? Object.keys(v) : Array.from(String(v)));
}
const dictOr = (v) => (truthy(v) && isDict(v) ? v : {});

function checkIds(rep, u) {
  for (const [coll, pattern] of ID_RULES) {
    const seen = new Set();
    listOr(get(u, coll)).forEach((item, i) => {
      if (!isDict(item)) { rep.err(`${coll}[${i}]: not an object`); return; }
      const v = get(item, "id");
      if (!isStr(v) || !pyMatch(pattern, v)) rep.err(`${coll}[${i}].id=${pyRepr(v)} does not match ${pattern}`);
      if (seen.has(v)) rep.err(`${coll}: duplicate id ${pyRepr(v)}`);
      seen.add(v);
    });
  }
}

function checkRefs(rep, u) {
  const goals = new Set(idsOf(get(u, "goals")));
  const actors = new Set(idsOf(get(u, "actors")));
  const impacts = new Set(idsOf(get(u, "impacts")));
  for (const a of listOr(get(u, "actors"))) {
    for (const g of listOr(get(a, "goals"))) {
      if (!includes(goals, g)) rep.err(`actors[${pyStr(get(a, "id"))}].goals: unknown goal ${pyRepr(g)}`);
    }
  }
  for (const i of listOr(get(u, "impacts"))) {
    if (!includes(actors, get(i, "actor"))) rep.err(`impacts[${pyStr(get(i, "id"))}].actor: unknown actor ${pyRepr(get(i, "actor"))}`);
    if (!includes(goals, get(i, "goal"))) rep.err(`impacts[${pyStr(get(i, "id"))}].goal: unknown goal ${pyRepr(get(i, "goal"))}`);
  }
  for (const d of listOr(get(u, "deliverables"))) {
    if (!includes(impacts, get(d, "impact"))) rep.err(`deliverables[${pyStr(get(d, "id"))}].impact: unknown impact ${pyRepr(get(d, "impact"))}`);
  }
}

function checkEnvelope(rep, u) {
  if (get(u, "step") !== "understand") rep.err(`step is ${pyRepr(get(u, "step"))}, expected 'understand'`);
  if (get(u, "produced_by") !== "ddd-understand") rep.err(`produced_by is ${pyRepr(get(u, "produced_by"))}, expected 'ddd-understand'`);
  if (!TS_RE.test(pyStr(get(u, "produced_at", "")))) {
    rep.err(`produced_at ${pyRepr(get(u, "produced_at"))} is not YYYY-MM-DDTHH:MM:SSZ (use: date -u +%Y-%m-%dT%H:%M:%SZ)`);
  }
  if (!truthy(get(u, "inputs"))) rep.warn("inputs is empty — list what you actually read (README, docs, conversation notes)");
  if (get(u, "mode") === "auto" && !truthy(get(u, "assumptions"))) {
    rep.warn("auto mode with zero assumptions — every inference a domain expert could overturn belongs in assumptions[]");
  }
  for (const q of listOr(get(u, "open_questions"))) {
    if (truthy(get(q, "blocking"))) rep.note(`blocking question ${pyStr(get(q, "id"))}: ${pyStr(get(q, "text"))} (step must be marked draft, not done)`);
  }
  if (has(u, "deprecated") && !Array.isArray(u.deprecated)) rep.err("deprecated must be a list");
  listOr(get(u, "deprecated")).forEach((d, i) => {
    const missing = DEPRECATED_KEYS.filter((k) => !(isDict(d) && truthy(get(d, k))));
    if (missing.length) rep.warn(`deprecated[${i}] lacks ${missing.join(", ")} — the shape is {id, collection, reason, since} (contract §7)`);
  });
}

function checkSystem(rep, u) {
  const s = dictOr(get(u, "system"));
  const lc = get(s, "lifecycle");
  if (lc === null) rep.warn("system.lifecycle missing — record greenfield | brownfield | rewrite");
  else if (!LIFECYCLES.includes(lc)) rep.err(`system.lifecycle=${pyRepr(lc)} not in ${listRepr(LIFECYCLES)}`);
  if ((lc === "brownfield" || lc === "rewrite") && !truthy(get(u, "existing_systems"))) {
    rep.warn(`lifecycle is ${lc} but existing_systems is empty — name the systems being kept, replaced or integrated`);
  }
  if (!truthy(get(s, "why_now"))) rep.warn("system.why_now empty — say what changed (or that nothing did)");
  const actors = listOr(get(u, "actors")).filter(isDict);
  for (const a of actors) {
    if (has(a, "role") && !ROLES.includes(get(a, "role"))) {
      rep.err(`actors[${pyStr(get(a, "id"))}].role=${pyRepr(get(a, "role"))} not in ${listRepr(ROLES)}`);
    }
  }
  if (actors.length) {
    const role = get(actors[0], "role");
    if (!(role === null || role === "primary")) {
      rep.warn(`first actor ${pyStr(get(actors[0], "id"))} has role ${pyRepr(role)} — the first actor listed is the primary one`);
    }
  }
}

function checkNotes(rep, u) {
  if (!has(u, "notes_for_downstream")) {
    rep.note("no notes_for_downstream — fine only if nothing a later step depends on lacks a field of its own (Method → Pass on)");
    return;
  }
  const notes = u.notes_for_downstream;
  if (!Array.isArray(notes)) {
    rep.err("notes_for_downstream must be a list of {id, text, for, kind} (contract §3)");
    return;
  }
  notes.forEach((n, i) => {
    if (!isDict(n)) return;
    const nid = truthy(get(n, "id")) ? get(n, "id") : `[${i}]`;
    if (!(isStr(get(n, "text")) && strip(n.text))) rep.err(`note ${pyStr(nid)}: empty text — say what the later step must know`);
    let fr = get(n, "for");
    if (!Array.isArray(fr) || !fr.length) {
      rep.err(`note ${pyStr(nid)}: 'for' must be a non-empty list of step names — a note addressed to nobody never travels`);
      fr = [];
    } else {
      const bad = fr.filter((x) => !DOWNSTREAM_STEPS.includes(x));
      if (bad.length) {
        rep.err(`note ${pyStr(nid)}: unknown step(s) in 'for': ${listRepr(bad)} — use bare names from ${listRepr(DOWNSTREAM_STEPS)} ('discover', not 'ddd-discover')`);
      }
    }
    const kind = get(n, "kind");
    if (kind === null) rep.warn(`note ${pyStr(nid)}: no kind — set language|boundary|process|risk|decision|other`);
    else if (!NOTE_KINDS.includes(kind)) rep.err(`note ${pyStr(nid)}: kind=${pyRepr(kind)} not in ${listRepr(NOTE_KINDS)}`);
    rep.note(`note ${pyStr(nid)} → ${join(fr, ", ") || "?"} (${truthy(kind) ? pyStr(kind) : "other"}): ${pyStr(get(n, "text"))}`);
  });
  if (!notes.length) {
    rep.note("notes_for_downstream is empty — fine only if nothing a later step depends on lacks a field of its own (Method → Pass on)");
  }
}

function checkAlternatives(rep, u) {
  const actors = new Set(idsOf(get(u, "actors")));
  const caps = new Set(idsOf(get(u, "capabilities")));
  if (!has(u, "alternatives")) {
    rep.warn("alternatives missing — write [] explicitly when people truly use nothing instead (and say so in an assumption);" +
      " strategize scores differentiation against what each actor uses today");
    return;
  }
  const alts = u.alternatives;
  if (!Array.isArray(alts)) {
    rep.err("alternatives must be a list of {id, name, kind, used_by, strengths, weaknesses, capabilities}");
    return;
  }
  if (!alts.length) {
    const texts = listOr(get(u, "assumptions")).filter(isDict).map((a) => pyStr(get(a, "text", ""))).join(" ");
    if (!/alternativ|instead of|nothing today|do.nothing|competitor|incumbent/i.test(texts)) {
      rep.warn("alternatives is [] but no assumption says people use nothing instead — 'do-nothing' is itself an alternative; record it or the assumption");
    }
    return;
  }
  alts.forEach((a, i) => {
    if (!isDict(a)) return;
    const aid = truthy(get(a, "id")) ? pyStr(get(a, "id")) : `[${i}]`;
    if (!(isStr(get(a, "name")) && strip(a.name))) rep.err(`alternative ${aid}: no name — what do people call it?`);
    const kind = get(a, "kind");
    if (!ALT_KINDS.includes(kind)) rep.err(`alternative ${aid}: kind=${pyRepr(kind)} not in ${listRepr(ALT_KINDS)}`);
    let usedBy = get(a, "used_by");
    if (!Array.isArray(usedBy) || !usedBy.length) {
      rep.warn(`alternative ${aid}: used_by empty — which actor lives with it today?`);
      usedBy = [];
    }
    for (const x of usedBy) if (!includes(actors, x)) rep.err(`alternative ${aid}.used_by: unknown actor ${pyRepr(x)}`);
    for (const f of ["strengths", "weaknesses"]) {
      if (!(isStr(get(a, f)) && strip(a[f]))) rep.warn(`alternative ${aid}: ${f} empty — strategize needs both sides to score differentiation`);
    }
    let cps = get(a, "capabilities");
    if (!Array.isArray(cps) || !cps.length) {
      rep.warn(`alternative ${aid}: competes with no capability — name the cap-… it does instead of us, or drop it`);
      cps = [];
    }
    for (const c of cps) if (!includes(caps, c)) rep.err(`alternative ${aid}.capabilities: unknown capability ${pyRepr(c)}`);
    rep.note(`alternative ${aid} (${pyStr(kind)}) used by ${join(usedBy, ", ") || "?"} competes with ${join(cps, ", ") || "—"}`);
  });
}

function vpKey(s) {
  return strip(pyStr(s).replace(ASSUMED_SUFFIX, "")).toLowerCase();
}

const VP_LINKS_MISSING = "business_model.value_proposition_links missing — one line per value proposition:" +
  " {value_proposition: <the string>, capabilities: [cap-…], beats: [alt-…]}";
const noteEach = (rep, messages) => messages.forEach(rep.note, rep);
const vpEntry = (v) => [vpKey(v), v];
const isUnknownIn = (set) => (x) => !set.has(x);
const unknownBeat = (label) => (b) => `${label}.beats: ${pyRepr(b)} is not an alternatives[] id`;
const isUnlinked = (linked) => ([k]) => !linked.has(k);
const unlinkedWarning = ([, v]) => `value proposition '${v}' has no value_proposition_links entry — which capability does it rest on?`;
const isForStrategize = (n) => isDict(n) && listOr(get(n, "for")).includes("strategize");
const noteText = (n) => pyStr(get(n, "text", ""));
const strategizeText = (u) => listOr(get(u, "notes_for_downstream")).filter(isForStrategize).map(noteText).join(" ");
const isUnanswered = (backed, told) => ([c]) => !backed.has(c) && !inText(pyStr(c), told);
const contestedNote = ([c, who]) => `capability ${pyStr(c)} is contested by ${join(who, ", ")} and no value proposition rests on it` +
  " — if the alternative wins, say so in a notes_for_downstream entry for strategize (\"…do not build\")";

function markLinked(ctx, key) {
  ctx.linked.add(key);
  return `link '${ctx.known.get(key)}'`;
}

function unknownVp(rep, label, vp) {
  rep.err(`${label}: ${pyRepr(vp)} is not one of business_model.value_propositions — copy the canvas string verbatim`);
  return label;
}

function linkLabel(ctx, l, i) {
  const vp = get(l, "value_proposition");
  return ctx.known.has(vpKey(vp)) ? markLinked(ctx, vpKey(vp)) : unknownVp(ctx.rep, `value_proposition_links[${i}]`, vp);
}

function linkedCapabilities(ctx, label, cps) {
  const listed = Array.isArray(cps) && cps.length > 0;
  warnEach(ctx.rep, listed ? [] : [`${label}: links to no capability — strategize cannot see what this proposition rests on`]);
  return listed ? cps : [];
}

function checkLinkedCap(ctx, label, c) {
  return includes(ctx.caps, c) ? ctx.backed.add(c) : ctx.rep.err(`${label}.capabilities: unknown capability ${pyRepr(c)}`);
}

function checkBeats(ctx, label, beats) {
  const list = Array.isArray(beats) ? beats : [];
  const none = list.length ? [] : [`${label}: beats nothing — fine when no alternative competes here`];
  noteEach(ctx.rep, [...none, ...list.filter(isUnknownIn(ctx.alts)).map(unknownBeat(label))]);
}

function checkLinkFields(ctx, l, label) {
  linkedCapabilities(ctx, label, get(l, "capabilities")).forEach(checkLinkedCap.bind(null, ctx, label));
  checkBeats(ctx, label, get(l, "beats"));
}

function checkLink(ctx, l, i) {
  return isDict(l) ? checkLinkFields(ctx, l, linkLabel(ctx, l, i)) : ctx.rep.err(`value_proposition_links[${i}]: not an object`);
}

function addContest(contested, id, c) {
  contested.set(c, [...(contested.get(c) ?? []), id]);
}

function addContests(contested, caps, a) {
  listOr(get(a, "capabilities")).filter(caps.has.bind(caps)).forEach(addContest.bind(null, contested, get(a, "id")));
}

function contestedCaps(u, caps) {
  const contested = new Map();
  listOr(get(u, "alternatives")).filter(isDict).forEach(addContests.bind(null, contested, caps));
  return contested;
}

function noteContested(rep, u, ctx) {
  const told = strategizeText(u);
  noteEach(rep, [...contestedCaps(u, ctx.caps)].filter(isUnanswered(ctx.backed, told)).map(contestedNote));
}

function linkContext(rep, u, vps) {
  const caps = new Set(idsOf(get(u, "capabilities")));
  const alts = new Set(idsOf(get(u, "alternatives")));
  return { rep, caps, alts, known: new Map(vps.map(vpEntry)), linked: new Set(), backed: new Set() };
}

function checkLinkList(rep, u, vps, links) {
  const ctx = linkContext(rep, u, vps);
  links.forEach(checkLink.bind(null, ctx));
  warnEach(rep, [...ctx.known].filter(isUnlinked(ctx.linked)).map(unlinkedWarning));
  noteContested(rep, u, ctx);
}

function checkVpLinks(rep, u) {
  const bm = dictOr(get(u, "business_model"));
  const vps = listOr(get(bm, "value_propositions")).filter(isStr);
  const links = get(bm, "value_proposition_links");
  return links === null ? warnEach(rep, vps.length ? [VP_LINKS_MISSING] : [])
    : Array.isArray(links) ? checkLinkList(rep, u, vps, links)
      : rep.err("business_model.value_proposition_links must be a list of {value_proposition, capabilities, beats}");
}

const appliesTo = (x) => ([applies]) => applies(x);
const messageFor = (x) => ([, message]) => message(x);
const ruleWarnings = (rules) => (x) => rules.filter(appliesTo(x)).map(messageFor(x));
const CAP_RULES = [
  [(c) => !truthy(get(c, "evolution")),
    (c) => `capability ${pyStr(get(c, "id"))} has no evolution stage — strategize needs it (genesis|custom|product|commodity)`],
  [(c) => !truthy(get(c, "description")),
    (c) => `capability ${pyStr(get(c, "id"))} has no description — decompose uses it to form subdomains`],
  [(c) => SOLUTION_WORDS.test(pyStr(get(c, "name", ""))),
    (c) => `capability '${pyStr(get(c, "name"))}' names a solution, not what the business does — rename as a noun phrase`],
];
const WORKSPACE_RULES = [
  [(u) => !has(u, "existing_systems"), () => "existing_systems missing — write [] explicitly when there are none"],
  [(u) => !truthy(get(u, "non_goals")), () => "non_goals empty — name at least one thing this system will not do"],
  [(u) => !truthy(get(u, "constraints")),
    () => "constraints empty — regulatory, technical, organisational, budget or timeline; there is always one"],
  [(u) => get(dictOr(get(u, "scale_target")), "teams") === null, () => "scale_target.teams missing — organise needs a team count"],
];
const fieldOf = (key) => (x) => get(x, key);
const lacksIn = (set, key) => (x) => !set.has(get(x, key));
const lacksMeasure = (g) => !truthy(get(g, "metric")) || !truthy(get(g, "target"));
const unmeasuredWarning = (g) => `goal ${pyStr(get(g, "id"))} has no metric/target — a goal without a measure is a wish`;
const noImpactWarning = (g) => `goal ${pyStr(get(g, "id"))} has no impacts — a 'why' with no 'how'`;
const isOnStagePerson = (a) => ["person", "organisation"].includes(get(a, "kind")) && get(a, "role") !== "off-stage";
const idleActorWarning = (a) => `actor ${pyStr(get(a, "id"))} has no impact — whose behaviour changes? give it one, mark it role: off-stage, or record it as a constraint`;
const readsLikeDeliverable = (i) => DELIVERABLE_VERBS.test(pyStr(get(i, "change", "")));
const deliverableImpactWarning = (i) => `impact ${pyStr(get(i, "id"))} '${pyStr(get(i, "change"))}' reads like a deliverable — phrase it as a behaviour change of ${pyStr(get(i, "actor"))}`;
const isLongTechnical = (desc) => SOLUTION_WORDS.test(pyStr(desc)) && [...pyStr(desc)].length > 120;
const isLongTechnicalMust = (d) => get(d, "priority") === "must" && isLongTechnical(get(d, "description", ""));
const longDeliverableWarning = (d) => `deliverable ${pyStr(get(d, "id"))} is long and technical — deliverables are the smallest thing that could cause the impact`;

function goalWarnings(u, goals) {
  const impacted = new Set(listOr(get(u, "impacts")).map(fieldOf("goal")));
  return [...goals.filter(lacksMeasure).map(unmeasuredWarning), ...goals.filter(lacksIn(impacted, "id")).map(noImpactWarning)];
}

function actorWarnings(u, depth) {
  const impacted = new Set(listOr(get(u, "impacts")).map(fieldOf("actor")));
  const people = listOr(get(u, "actors")).filter(isOnStagePerson);
  return (depth === "light" ? people.slice(0, 1) : people).filter(lacksIn(impacted, "id")).map(idleActorWarning);
}

function deliveryWarnings(u) {
  const impacts = listOr(get(u, "impacts")).filter(readsLikeDeliverable).map(deliverableImpactWarning);
  return [...impacts, ...listOr(get(u, "deliverables")).filter(isLongTechnicalMust).map(longDeliverableWarning)];
}

function capCountWarnings(depth, caps) {
  const [lo, hi] = has(DEPTH_CAPS, depth) ? DEPTH_CAPS[depth] : [3, 30];
  return lo <= caps.length && caps.length <= hi ? []
    : [`${caps.length} capabilities at depth ${pyStr(depth)}; expected ${lo}–${hi} (merge or split, or change depth)`];
}

function checkScale(rep, st) {
  const loD = get(st, "deployables_min");
  const hiD = get(st, "deployables_max");
  const bad = isInt(loD) && isInt(hiD) && (Number(loD) < 1 || Number(hiD) < Number(loD));
  return bad && rep.err(`scale_target: need 1 <= deployables_min <= deployables_max (got ${pyStr(loD)}, ${pyStr(hiD)})`);
}

function checkMethod(rep, u) {
  const depth = get(u, "depth", "standard");
  const caps = listOr(get(u, "capabilities"));
  warnEach(rep, [...goalWarnings(u, listOr(get(u, "goals"))), ...actorWarnings(u, depth), ...deliveryWarnings(u)]);
  warnEach(rep, [...capCountWarnings(depth, caps), ...caps.flatMap(ruleWarnings(CAP_RULES)), ...ruleWarnings(WORKSPACE_RULES)(u)]);
  checkScale(rep, dictOr(get(u, "scale_target")));
}

function checkManifest(rep, u, dddDir) {
  const mp = path.join(dddDir, "manifest.json");
  if (!fs.existsSync(mp)) {
    rep.err("manifest.json missing — run ddd init from the project root first");
    return;
  }
  let m;
  try {
    m = JSON.parse(fs.readFileSync(mp, "utf8"));
  } catch (e) {
    rep.err(`manifest.json invalid JSON: ${e.message}`);
    return;
  }
  const st = dictOr(get(u, "scale_target"));
  const mt = dictOr(get(m, "scale_target"));
  const diff = ["deployables_min", "deployables_max", "teams"].filter((k) => !pyEqual(get(st, k), get(mt, k)));
  if (diff.length) {
    const rel = path.basename(dddDir);
    rep.warn("manifest.scale_target differs from understand.json on " + diff.join(", ") +
      ` — sync with: cd <project-root> && node "$(horch skills path ddd-orchestrate --script scripts/bin/ddd.mjs)" init --dir ${rel}` +
      ` --from-understand ${rel}/01-understand/understand.json`);
  }
  if (!pyEqual(get(m, "depth"), get(u, "depth"))) rep.warn(`manifest.depth=${pyRepr(get(m, "depth"))} but understand.json depth=${pyRepr(get(u, "depth"))}`);
  if (inText("..", pyStr(get(m, "ddd_dir", "")))) {
    rep.warn(`manifest.ddd_dir=${pyRepr(get(m, "ddd_dir"))} — ddd init was run from the wrong cwd; re-run it from the project root with --dir ddd`);
  }
}

function pyEqual(a, b) {
  const numLike = (v) => typeof v === "number" || typeof v === "boolean";
  if (numLike(a) && numLike(b)) return Number(a) === Number(b);
  if (typeof a !== typeof b) return false;
  if (a === null || typeof a !== "object") return a === b;
  return JSON.stringify(a) === JSON.stringify(b);
}

function checkInputsExist(rep, u, dddDir) {
  const root = path.dirname(dddDir.replace(/\/+$/, ""));
  for (const p of listOr(get(u, "inputs"))) {
    const s = pyStr(p);
    if (s.includes(" ") || s.includes("(")) continue;
    if (!fs.existsSync(path.join(root, s)) && !fs.existsSync(s)) {
      rep.warn(`inputs: '${s}' not found under ${root} — list real paths relative to the project root`);
    }
  }
}

const ID_COLLECTIONS = ["goals", "impacts", "deliverables", "capabilities", "alternatives", "constraints", "assumptions", "open_questions", "notes_for_downstream"];
const TABLE_CHECKS = [
  [(u) => truthy(get(u, "alternatives")), ALT_TABLE_HEADING,
    "understand.md: no '### 8a. Alternatives today' table — render alternatives[] from the JSON (see references/understand-template.md)"],
  [(u) => truthy(get(dictOr(get(u, "business_model")), "value_proposition_links")), VP_TABLE_HEADING,
    "understand.md: no '### 2b. Value proposition → capability → beats' table — render value_proposition_links[] from the JSON"],
];
const warnEach = (rep, messages) => messages.forEach(rep.warn, rep);
const h2Title = (m) => strip(m[1].replace(/^\s*\d+[.)]?\s*/, "")).toLowerCase();
const isMissingFrom = (h2) => (h) => !h2.includes(h.toLowerCase());
const missingH2Warning = (h) => `understand.md: missing H2 '## ${h}' (see references/understand-template.md)`;
const idPattern = (i) => new RegExp(`(?<![\\w-])${escapeRe(pyStr(i))}(?![\\w-])`);
const isUnmentioned = (text) => (i) => truthy(i) && !idPattern(i).test(text);
const collectionIds = (u) => (coll) => idsOf(get(u, coll));
const tableWarning = (u, text) => ([needed, heading, message]) => (needed(u) && !heading.test(text) ? [message] : []);
const isRealItem = (x) => !isPlaceholder(x);
const notesSection = (text) => (m) => ({ title: strip(m[2]), count: sectionItems(text, m).length });
const hasItems = (s) => s.count > 0;
const sumCounts = (sum, s) => sum + s.count;
const titleOf = (s) => s.title;

function missingH2(text) {
  const h2 = [...text.matchAll(/^##\s+(.+?)\s*$/gm)].map(h2Title);
  return H2_REQUIRED.filter(isMissingFrom(h2)).map(missingH2Warning);
}

function missingIdsWarning(u, text) {
  const missing = ID_COLLECTIONS.flatMap(collectionIds(u)).filter(isUnmentioned(text));
  const shown = join(missing.slice(0, 12), ", ") + (missing.length > 12 ? " …" : "");
  return missing.length ? [`understand.md does not mention ids: ${shown} — put ids in the tables so readers can move between md and json`] : [];
}

function sectionItems(text, m) {
  const body = text.slice(m.index + m[0].length);
  const nxt = new RegExp(`^#{1,${m[1].length}}\\s`, "m").exec(body);
  return mdItems(nxt ? body.slice(0, nxt.index) : body).filter(isRealItem);
}

function listedNotes(text) {
  const sections = [...text.matchAll(NOTES_HEADING)].map(notesSection(text)).filter(hasItems);
  return { items: sections.reduce(sumCounts, 0), titles: sections.map(titleOf).join("; ") };
}

function notesWarning(listed, notes) {
  const where = `understand.md '${listed.titles}' lists ${listed.items} item(s) but `;
  return listed.items && !notes.length
    ? [`${where}understand.json has no notes_for_downstream — prose does not reach ddd-discover; write each as {id: N<n>, text, for: [steps], kind} in the JSON and render the table from it`]
    : listed.items > notes.length
      ? [`${where}the JSON has ${notes.length} note(s) — the Markdown mirrors the JSON; add the missing ones to notes_for_downstream[]`]
      : [];
}

function lintMarkdown(rep, u, text) {
  warnEach(rep, missingH2(text));
  warnEach(rep, missingIdsWarning(u, text));
  warnEach(rep, TABLE_CHECKS.flatMap(tableWarning(u, text)));
  warnEach(rep, notesWarning(listedNotes(text), listOr(get(u, "notes_for_downstream"))));
}

function checkMarkdown(rep, u, mdPath) {
  return fs.existsSync(mdPath) ? lintMarkdown(rep, u, fs.readFileSync(mdPath, "utf8")) : rep.err(`${mdPath} missing — the human artifact is required`);
}

function mdItems(body) {
  const items = [];
  let inTable = false;
  for (const line of splitlines(body)) {
    const s = strip(line);
    if (s.startsWith("|")) {
      if (/^\|?\s*:?-{2,}/.test(s)) continue;
      if (!inTable) { inTable = true; continue; }
      items.push(s);
    } else {
      inTable = false;
      const m = /^(?:[-*+]|\d+[.)])\s+(\S.*)$/.exec(s);
      if (m) items.push(m[1]);
    }
  }
  return items;
}

function isPlaceholder(item) {
  const cells = item.replace(/^\|+|\|+$/g, "").split("|").map(strip).filter(Boolean);
  return cells.length > 0 && cells.every((c) => PLACEHOLDER.test(c));
}

function parseArgs(argv) {
  const a = { dddDir: "ddd", json: false };
  let positional = 0;
  let onlyPositional = false;
  for (const x of argv) {
    if (!onlyPositional && x === "--") { onlyPositional = true; continue; }
    if (!onlyPositional && x.startsWith("-") && x.length > 1) {
      if (x === "-h" || x === "--help") return { help: true };
      if ("--json".startsWith(x) && x.length >= 3) { a.json = true; continue; }
      throw new Error(`unrecognized arguments: ${x}`);
    }
    if (positional++ > 0) throw new Error(`unrecognized arguments: ${x}`);
    a.dddDir = x;
  }
  return a;
}

const HELP = `${USAGE}\n\n  <ddd-dir>   workspace folder (default ./ddd); understand.json is read from\n              <ddd-dir>/01-understand/\n  --json      machine-readable report\n`;
const JSON_CHECKS = [checkEnvelope, checkIds, checkRefs, checkSystem, checkNotes, checkAlternatives, checkVpLinks, checkMethod];
const runCheck = (rep, u) => (fn) => fn(rep, u);
const readJsonFile = (file) => JSON.parse(fs.readFileSync(file, "utf8"));
const tagged = (tag) => (m) => `  ${tag} ${m}`;
const jsonReport = (ok, rep) => pyDumps({ ok, errors: rep.errors, warnings: rep.warnings, info: rep.info }, { indent: 2 }) + "\n";

function attempt(action) {
  const result = {};
  try {
    result.value = action();
  } catch (e) {
    result.error = e.message;
  }
  return result;
}

function fail(message) {
  process.stderr.write(message);
  return 2;
}

function printText(text) {
  process.stdout.write(text);
  return 0;
}

function textReport(ok, jp, rep) {
  const lines = [`lint: ${jp}`, ...rep.errors.map(tagged("[error]")), ...rep.warnings.map(tagged("[warn] ")), ...rep.info.map(tagged("(info) "))];
  return [...lines, `${rep.errors.length} error(s), ${rep.warnings.length} warning(s)`, "RESULT: " + (ok ? "OK" : "FAIL")].join("\n") + "\n";
}

function printReport(asJson, jp, rep) {
  const ok = rep.errors.length === 0;
  process.stdout.write(asJson ? jsonReport(ok, rep) : textReport(ok, jp, rep));
  return ok ? 0 : 1;
}

function runChecks(u, dddDir) {
  const rep = new Report();
  JSON_CHECKS.forEach(runCheck(rep, u));
  checkManifest(rep, u, dddDir);
  checkInputsExist(rep, u, dddDir);
  checkMarkdown(rep, u, path.join(dddDir, "01-understand", "understand.md"));
  return rep;
}

function lintJson(a, dddDir, jp) {
  const read = attempt(readJsonFile.bind(null, jp));
  return read.error === undefined ? printReport(a.json, jp, runChecks(read.value, dddDir)) : fail(`error: ${jp} invalid JSON: ${read.error}\n`);
}

function lintWorkspace(a) {
  const dddDir = path.resolve(a.dddDir);
  const jp = path.join(dddDir, "01-understand", "understand.json");
  return fs.existsSync(jp) ? lintJson(a, dddDir, jp) : fail(`error: ${jp} not found\n`);
}

export async function main(argv) {
  const parsed = attempt(parseArgs.bind(null, argv));
  return parsed.error !== undefined ? fail(`${USAGE}\nddd understand lint: error: ${parsed.error}\n`)
    : parsed.value.help ? printText(HELP) : lintWorkspace(parsed.value);
}

export default main;
