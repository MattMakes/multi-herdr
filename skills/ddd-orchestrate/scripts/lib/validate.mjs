import fs from "node:fs";
import path from "node:path";
import { STEPS, FOLDER, pathExists } from "./workspace.mjs";
import { checkSchemaCore, loadSchema, pyDumps, pyStr, pyRepr, pyEq } from "./jsonschema.mjs";
import { ExitError, now, writeManifest } from "./manifest.mjs";
import { run1Problems } from "../own/balance.mjs";

export { STEPS, FOLDER };

export const MD_ARTIFACTS = {
  understand: ["understand.md"], discover: ["event-storm.md"], decompose: ["subdomains.md"],
  strategize: ["core-domain-chart.md"], connect: ["message-flows.md"], organise: ["team-topology.md"],
  balance: ["balance.md"], define: ["system-context.md"], code: ["implementation-plan.md"], contracts: ["contracts.md"],
};

const USAGE = "usage: ddd validate [dir] [--step <name>] [--status] [--strict] [--json] [--no-notes]";

const isDict = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
const has = (o, k) => isDict(o) && Object.prototype.hasOwnProperty.call(o, k);
const get = (o, k, d = null) => (has(o, k) ? o[k] : d);
const list = (o, k) => { const v = get(o, k, []); return Array.isArray(v) ? v : []; };
const dict = (o, k) => { const v = get(o, k, {}); return isDict(v) ? v : {}; };
const truthy = (v) => !(v === null || v === undefined || v === false || v === 0 || v === "" ||
  (Array.isArray(v) && v.length === 0) || (isDict(v) && Object.keys(v).length === 0));
const cmp = (a, b) => (a < b ? -1 : a > b ? 1 : 0);
const sorted = (arr) => [...arr].sort((a, b) => {
  if (typeof a === "number" && typeof b === "number") return a - b;
  return cmp(pyStr(a), pyStr(b));
});
function pyIn(x, coll) {
  if (Array.isArray(coll)) return coll.some((v) => pyEq(v, x));
  if (isDict(coll)) return typeof x === "string" && has(coll, x);
  if (typeof coll === "string") return typeof x === "string" && coll.includes(x);
  return false;
}
const pyLen = (v) => (Array.isArray(v) || typeof v === "string" ? v.length : isDict(v) ? Object.keys(v).length : 0);

class PySet {
  constructor(items = []) { this.items = []; for (const x of items) this.add(x); }
  has(v) { return this.items.some((x) => pyEq(x, v)); }
  add(v) { if (!this.has(v)) this.items.push(v); return this; }
  get size() { return this.items.length; }
  equals(o) { return this.size === o.size && this.items.every((x) => o.has(x)); }
}

function setdefault(obj, key, value) {
  if (!Object.prototype.hasOwnProperty.call(obj, key)) obj[key] = value;
  return obj[key];
}

function pushTo(map, key, value) {
  if (!map.has(key)) map.set(key, []);
  map.get(key).push(value);
}

class Report {
  constructor() { this.errors = []; this.warnings = []; this.info = []; }
  err(step, msg) { this.errors.push([step, msg]); }
  warn(step, msg) { this.warnings.push([step, msg]); }
  note(step, msg) { this.info.push([step, msg]); }
}

export function ids(items, key = "id") {
  return (Array.isArray(items) ? items : []).filter((x) => isDict(x) && get(x, key) !== null && get(x, key) !== undefined).map((x) => x[key]);
}

const ISO = /^(\d{4})-(\d{2})-(\d{2})(?:[T ](\d{2}):(\d{2})(?::(\d{2})(?:[.,](\d{1,6}))?)?)?(?:([+-])(\d{2}):?(\d{2})(?::?(\d{2}))?)?$/;
export function parseTs(s) {
  if (s === null || s === undefined) s = "None";
  const m = ISO.exec(pyStr(s).replace("Z", "+00:00"));
  if (!m) return null;
  const [, Y, Mo, D, h = "00", mi = "00", sec = "00", fracRaw, sign, oh, om, os = "00"] = m;
  const frac = fracRaw ? fracRaw.padEnd(6, "0") : null;
  const micro = frac ? parseInt(frac, 10) : 0;
  let epoch = Date.UTC(+Y, +Mo - 1, +D, +h, +mi, +sec) + micro / 1000;
  if (Number.isNaN(epoch) || +Mo < 1 || +Mo > 12 || +D < 1 || +D > 31 || +h > 23 || +mi > 59 || +sec > 59) return null;
  let iso = `${Y}-${Mo}-${D}T${h}:${mi}:${sec}${micro ? "." + frac : ""}`;
  if (sign) {
    const off = (sign === "-" ? -1 : 1) * ((+oh) * 3600 + (+om) * 60 + (+os));
    epoch -= off * 1000;
    iso += `${sign}${oh}:${om}${os !== "00" ? ":" + os : ""}`;
  }
  return { epoch, iso };
}

function checkRefs(rep, step, label, values, allowed, sev = "err") {
  const set = allowed instanceof PySet ? allowed : new PySet(allowed);
  for (const v of values) {
    if (v === null || v === undefined) continue;
    if (!set.has(v)) (sev === "err" ? rep.err : rep.warn).call(rep, step, `${label}: unknown reference '${pyStr(v)}'`);
  }
}

function checkDupes(rep, step, label, values) {
  const seen = new PySet();
  const dup = new PySet();
  for (const v of values) (seen.has(v) ? dup : seen).add(v);
  for (const d of sorted(dup.items)) rep.err(step, `${label}: duplicate id '${pyStr(d)}'`);
}

function checkUnderstand(rep, A) {
  const u = A.understand;
  checkDupes(rep, "understand", "goals", ids(get(u, "goals")));
  checkDupes(rep, "understand", "actors", ids(get(u, "actors")));
  const goals = ids(get(u, "goals"));
  const actors = ids(get(u, "actors"));
  const impacts = ids(get(u, "impacts"));
  for (const a of list(u, "actors")) checkRefs(rep, "understand", `actors[${pyStr(get(a, "id"))}].goals`, list(a, "goals"), goals);
  for (const i of list(u, "impacts")) {
    checkRefs(rep, "understand", `impacts[${pyStr(get(i, "id"))}].actor`, [get(i, "actor")], actors);
    checkRefs(rep, "understand", `impacts[${pyStr(get(i, "id"))}].goal`, [get(i, "goal")], goals);
  }
  for (const d of list(u, "deliverables")) checkRefs(rep, "understand", `deliverables[${pyStr(get(d, "id"))}].impact`, [get(d, "impact")], impacts);
  if (!truthy(get(u, "goals"))) rep.warn("understand", "no goals recorded — impact map has no 'why'");
}

function checkDiscover(rep, A) {
  const d = A.discover;
  const ev = ids(get(d, "events"));
  const cmd = ids(get(d, "commands"));
  const ph = ids(get(d, "phases"));
  const actors = [...ids(get(d, "actors")), ...ids(get(d, "external_systems"))];
  for (const label of ["events", "commands", "policies", "phases", "actors", "external_systems", "scenarios", "hotspots"]) {
    checkDupes(rep, "discover", label, ids(get(d, label)));
  }
  for (const e of list(d, "events")) {
    checkRefs(rep, "discover", `events[${pyStr(get(e, "id"))}].phase`, [get(e, "phase")], ph);
    checkRefs(rep, "discover", `events[${pyStr(get(e, "id"))}].triggered_by`, [get(e, "triggered_by")], cmd);
    checkRefs(rep, "discover", `events[${pyStr(get(e, "id"))}].actor`, [get(e, "actor")], actors, "warn");
  }
  for (const c of list(d, "commands")) {
    checkRefs(rep, "discover", `commands[${pyStr(get(c, "id"))}].produces`, list(c, "produces"), ev);
    checkRefs(rep, "discover", `commands[${pyStr(get(c, "id"))}].actor`, [get(c, "actor")], actors, "warn");
  }
  for (const p of list(d, "policies")) {
    checkRefs(rep, "discover", `policies[${pyStr(get(p, "id"))}].when`, [get(p, "when")], ev);
    checkRefs(rep, "discover", `policies[${pyStr(get(p, "id"))}].then`, list(p, "then"), cmd);
  }
  for (const r of list(d, "read_models")) checkRefs(rep, "discover", `read_models[${pyStr(get(r, "id"))}].informs`, [get(r, "informs")], cmd, "warn");
  checkRefs(rep, "discover", "pivotal_events", list(d, "pivotal_events"), ev);
  for (const s of list(d, "scenarios")) checkRefs(rep, "discover", `scenarios[${pyStr(get(s, "id"))}].events`, list(s, "events"), ev);
  if ("understand" in A) {
    const uActors = ids(get(A.understand, "actors"));
    for (const a of list(d, "actors")) checkRefs(rep, "discover", `actors[${pyStr(get(a, "id"))}].from_understand`, [get(a, "from_understand")], uActors, "warn");
  }
  if (!truthy(get(d, "pivotal_events"))) rep.warn("discover", "no pivotal events marked — boundaries will be harder to find in decompose");
  const flagged = new PySet(list(d, "events").filter((e) => truthy(get(e, "pivotal"))).map((e) => get(e, "id")));
  const listed = new PySet(list(d, "pivotal_events"));
  if (!flagged.equals(listed)) {
    const onlyList = sorted(listed.items.filter((x) => !flagged.has(x)));
    const onlyFlag = sorted(flagged.items.filter((x) => !listed.has(x)));
    rep.warn("discover", `pivotal_events[] and events[].pivotal disagree: only-in-list=${pyRepr(onlyList)} only-flagged=${pyRepr(onlyFlag)}`);
  }
  if (ev.length < 3) rep.warn("discover", `only ${ev.length} events — is the big-picture storm complete?`);
}

function checkSubdomainSteps(rep, ev, cmd, s) {
  const label = `subdomains[${pyStr(get(s, "id"))}]`;
  checkRefs(rep, "decompose", `${label}.events`, list(s, "events"), ev);
  checkRefs(rep, "decompose", `${label}.commands`, list(s, "commands"), cmd);
}

function checkContextOwnership(rep, d, b) {
  const label = `bounded_contexts[${pyStr(get(b, "id"))}]`;
  checkRefs(rep, "decompose", `${label}.owns_events`, list(b, "owns_events"), ids(get(d, "events")));
  checkRefs(rep, "decompose", `${label}.owns_commands`, list(b, "owns_commands"), ids(get(d, "commands")));
  checkRefs(rep, "decompose", `${label}.owns_aggregates`, list(b, "owns_aggregates"), ids(get(d, "aggregate_candidates")), "warn");
}

function addOwner(owners, owner, name) {
  pushTo(owners, name, owner);
}

function addOwners(owners, key, b) {
  list(b, key).forEach(addOwner.bind(undefined, owners, get(b, "id")));
}

function ownersOf(contexts, key) {
  const owners = new Map();
  contexts.forEach(addOwners.bind(undefined, owners, key));
  return owners;
}

function ownershipWarning(kind, owners, name) {
  const found = owners.get(name) || [];
  const several = found.length > 1 ? `${kind} '${pyStr(name)}' owned by several contexts: ${pyRepr(found)}` : null;
  return found.length === 0 ? `${kind} '${pyStr(name)}' is not owned by any bounded context` : several;
}

function warnStep(rep, step, msg) {
  rep.warn(step, msg);
}

function warnOwnership(rep, kind, names, owners) {
  names.map(ownershipWarning.bind(undefined, kind, owners)).filter(Boolean).forEach(warnStep.bind(undefined, rep, "decompose"));
}

function checkDecomposeAgainstDiscover(rep, dc, d) {
  const ev = ids(get(d, "events"));
  const cmd = ids(get(d, "commands"));
  const contexts = list(dc, "bounded_contexts");
  list(dc, "subdomains").forEach(checkSubdomainSteps.bind(undefined, rep, ev, cmd));
  contexts.forEach(checkContextOwnership.bind(undefined, rep, d));
  warnOwnership(rep, "event", ev, ownersOf(contexts, "owns_events"));
  warnOwnership(rep, "command", cmd, ownersOf(contexts, "owns_commands"));
}

function checkSubdomainCapabilities(rep, caps, s) {
  checkRefs(rep, "decompose", `subdomains[${pyStr(get(s, "id"))}].capabilities`, list(s, "capabilities"), caps, "warn");
}

function checkCapabilities(rep, dc, A) {
  const subdomains = "understand" in A ? list(dc, "subdomains") : [];
  subdomains.forEach(checkSubdomainCapabilities.bind(undefined, rep, ids(get(A.understand, "capabilities"))));
}

function checkContextSubdomains(rep, sd, b) {
  checkRefs(rep, "decompose", `bounded_contexts[${pyStr(get(b, "id"))}].subdomains`, list(b, "subdomains"), sd);
}

function checkRelationshipEnds(rep, bc, r) {
  checkRefs(rep, "decompose", `relationships[${pyStr(get(r, "id"))}]`, [get(r, "upstream"), get(r, "downstream")], bc);
}

function checkDecomposeDupes(rep, dc) {
  checkDupes(rep, "decompose", "subdomains", ids(get(dc, "subdomains")));
  checkDupes(rep, "decompose", "bounded_contexts", ids(get(dc, "bounded_contexts")));
  checkDupes(rep, "decompose", "relationships", ids(get(dc, "relationships")));
}

function checkDecomposeShape(rep, dc) {
  const bc = ids(get(dc, "bounded_contexts"));
  list(dc, "bounded_contexts").forEach(checkContextSubdomains.bind(undefined, rep, ids(get(dc, "subdomains"))));
  list(dc, "relationships").forEach(checkRelationshipEnds.bind(undefined, rep, bc));
  if (bc.length === 1) rep.note("decompose", "single bounded context — fine for a small system; connect/organise will be light");
}

function checkDecompose(rep, A) {
  const dc = A.decompose;
  checkDecomposeDupes(rep, dc);
  if ("discover" in A) checkDecomposeAgainstDiscover(rep, dc, A.discover);
  checkCapabilities(rep, dc, A);
  checkDecomposeShape(rep, dc);
}

function checkStrategize(rep, A) {
  const st = A.strategize;
  const classified = list(st, "classifications").map((c) => get(c, "subdomain"));
  checkDupes(rep, "strategize", "classifications", classified);
  if ("decompose" in A) {
    const sd = ids(get(A.decompose, "subdomains"));
    checkRefs(rep, "strategize", "classifications[].subdomain", classified, sd);
    const cl = new PySet(classified);
    for (const s of sd) if (!cl.has(s)) rep.err("strategize", `subdomain '${pyStr(s)}' is not classified`);
  }
  const cores = list(st, "classifications").filter((c) => get(c, "type") === "core").map((c) => get(c, "subdomain"));
  checkRefs(rep, "strategize", "core_domains", list(st, "core_domains"), classified);
  const coreDomains = new PySet(list(st, "core_domains"));
  for (const c of cores) if (!coreDomains.has(c)) rep.warn("strategize", `'${pyStr(c)}' is typed core but missing from core_domains`);
  if (cores.length === 0) rep.warn("strategize", "no core subdomain — every system has one; if nothing differentiates, say so explicitly");
  if (cores.length > Math.max(2, Math.floor(classified.length / 2))) {
    rep.warn("strategize", `${cores.length} of ${classified.length} subdomains marked core — core should be the minority`);
  }
}

function parties(A) {
  const p = new PySet();
  if ("decompose" in A) for (const x of ids(get(A.decompose, "bounded_contexts"))) p.add(x);
  if ("discover" in A) {
    for (const x of ids(get(A.discover, "actors"))) p.add(x);
    for (const x of ids(get(A.discover, "external_systems"))) p.add(x);
  }
  if ("understand" in A) for (const x of ids(get(A.understand, "actors"))) p.add(x);
  if ("connect" in A) for (const x of ids(get(A.connect, "parties"))) p.add(x);
  return p;
}

function checkConnect(rep, A) {
  const cn = A.connect;
  const pts = parties(A);
  const contexts = new PySet("decompose" in A ? ids(get(A.decompose, "bounded_contexts")) : []);
  checkDupes(rep, "connect", "flows", ids(get(cn, "flows")));
  checkDupes(rep, "connect", "messages", ids(get(cn, "messages")));
  const msgIds = ids(get(cn, "messages"));
  const knownMsgs = new PySet(msgIds);
  if ("discover" in A) {
    for (const x of ids(get(A.discover, "events"))) knownMsgs.add(x);
    for (const x of ids(get(A.discover, "commands"))) knownMsgs.add(x);
  }
  for (const f of list(cn, "flows")) {
    for (const s of list(f, "steps")) {
      if (pts.size) checkRefs(rep, "connect", `flows[${pyStr(get(f, "id"))}].steps[${pyStr(get(s, "seq"))}].from/to`, [get(s, "from"), get(s, "to")], pts);
      checkRefs(rep, "connect", `flows[${pyStr(get(f, "id"))}].steps[${pyStr(get(s, "seq"))}].message`, [get(s, "message")], knownMsgs, "warn");
    }
    if ("discover" in A) checkRefs(rep, "connect", `flows[${pyStr(get(f, "id"))}].scenario`, [get(f, "scenario")], ids(get(A.discover, "scenarios")), "warn");
  }
  for (const m of list(cn, "messages")) {
    if (pts.size) {
      checkRefs(rep, "connect", `messages[${pyStr(get(m, "id"))}].producer`, [get(m, "producer")], pts);
      checkRefs(rep, "connect", `messages[${pyStr(get(m, "id"))}].consumers`, list(m, "consumers"), pts);
    }
    if ("discover" in A && ["command", "event"].includes(get(m, "kind"))) {
      const dIds = new PySet([...ids(get(A.discover, "events")), ...ids(get(A.discover, "commands"))]);
      if (!dIds.has(get(m, "id"))) rep.warn("connect", `messages[${pyStr(get(m, "id"))}] is a ${pyStr(get(m, "kind"))} not present in discover — new message or renamed id?`);
    }
  }
  if ("decompose" in A) {
    const rels = ids(get(A.decompose, "relationships"));
    checkRefs(rep, "connect", "integration_patterns[].relationship", list(cn, "integration_patterns").map((p) => get(p, "relationship")), rels);
    const covered = new PySet(list(cn, "integration_patterns").map((p) => get(p, "relationship")));
    for (const r of rels) if (!covered.has(r)) rep.warn("connect", `relationship '${pyStr(r)}' has no integration pattern decided`);
  }
  for (const c of list(cn, "coupling_concerns")) {
    if (contexts.size) checkRefs(rep, "connect", `coupling_concerns[${pyStr(get(c, "id"))}].contexts`, list(c, "contexts"), contexts);
  }
  for (const pty of list(cn, "parties")) {
    rep.warn("connect", `parties[${pyStr(get(pty, "id"))}] declared here — ask ddd-discover to adopt it as an ${pyStr(get(pty, "kind"))} on the next re-run`);
  }
}

function checkOrganise(rep, A, manifest) {
  const org = A.organise;
  const teams = ids(get(org, "teams"));
  const deps = ids(get(org, "deployables"));
  checkDupes(rep, "organise", "teams", teams);
  checkDupes(rep, "organise", "deployables", deps);
  const contexts = "decompose" in A ? ids(get(A.decompose, "bounded_contexts")) : [];
  const ownT = new Map();
  const ownD = new Map();
  for (const t of list(org, "teams")) {
    if (contexts.length) checkRefs(rep, "organise", `teams[${pyStr(get(t, "id"))}].owns_contexts`, list(t, "owns_contexts"), contexts);
    for (const c of list(t, "owns_contexts")) pushTo(ownT, c, get(t, "id"));
  }
  for (const d of list(org, "deployables")) {
    if (contexts.length) checkRefs(rep, "organise", `deployables[${pyStr(get(d, "id"))}].contexts`, list(d, "contexts"), contexts);
    checkRefs(rep, "organise", `deployables[${pyStr(get(d, "id"))}].team`, [get(d, "team")], teams);
    for (const c of list(d, "contexts")) pushTo(ownD, c, get(d, "id"));
  }
  for (const c of contexts) {
    if ((ownT.get(c) || []).length !== 1) rep.err("organise", `context '${pyStr(c)}' must be owned by exactly one team (found ${pyRepr(ownT.get(c) || [])})`);
    if ((ownD.get(c) || []).length !== 1) rep.err("organise", `context '${pyStr(c)}' must be in exactly one deployable (found ${pyRepr(ownD.get(c) || [])})`);
  }
  for (const i of list(org, "interactions")) checkRefs(rep, "organise", "interactions[].from/to", [get(i, "from"), get(i, "to")], teams);
  if (!pyEq(get(org, "deployable_count"), deps.length)) {
    rep.err("organise", `deployable_count=${pyStr(get(org, "deployable_count"))} but ${deps.length} deployables listed`);
  }
  const sc = dict(org, "scale_check");
  const tgt = dict(manifest, "scale_target");
  if (truthy(tgt)) {
    const lo = get(tgt, "deployables_min");
    const hi = get(tgt, "deployables_max");
    const within = lo !== null && lo !== undefined && hi !== null && hi !== undefined && lo <= deps.length && deps.length <= hi;
    if (!pyEq(get(sc, "within_target"), within)) {
      rep.warn("organise", `scale_check.within_target=${pyStr(get(sc, "within_target"))} but manifest target is ${pyStr(lo)}–${pyStr(hi)} and there are ${deps.length} deployables`);
    }
    if (!within) rep.warn("organise", `${deps.length} deployables is outside the target ${pyStr(lo)}–${pyStr(hi)} — deliberate? note it in scale_check.note`);
  }
  for (const t of list(org, "teams")) {
    if (get(t, "cognitive_load") === "high") rep.warn("organise", `team '${pyStr(get(t, "id"))}' has high cognitive load — consider splitting or a platform team`);
  }
}

function checkDefine(rep, A, dddDir) {
  const df = A.define;
  const canvases = list(df, "canvases").map((c) => get(c, "context"));
  checkDupes(rep, "define", "canvases", canvases);
  const contexts = "decompose" in A ? ids(get(A.decompose, "bounded_contexts")) : [];
  if (contexts.length) {
    checkRefs(rep, "define", "canvases[].context", canvases, contexts);
    const cv = new PySet(canvases);
    for (const c of contexts) if (!cv.has(c)) rep.err("define", `no bounded context canvas for '${pyStr(c)}'`);
  }
  const pts = parties(A);
  const knownMsgs = new PySet();
  if ("connect" in A) for (const x of ids(get(A.connect, "messages"))) knownMsgs.add(x);
  if ("discover" in A) {
    for (const x of ids(get(A.discover, "events"))) knownMsgs.add(x);
    for (const x of ids(get(A.discover, "commands"))) knownMsgs.add(x);
  }
  for (const c of list(df, "canvases")) {
    for (const side of ["inbound", "outbound"]) {
      for (const coll of list(c, side)) {
        if (pts.size) checkRefs(rep, "define", `canvases[${pyStr(get(c, "context"))}].${side}[].collaborator`, [get(coll, "collaborator")], pts, "warn");
        if (knownMsgs.size) checkRefs(rep, "define", `canvases[${pyStr(get(c, "context"))}].${side}[].messages`, list(coll, "messages").map((m) => get(m, "id")), knownMsgs);
      }
    }
    const p = get(c, "canvas_path");
    if (!pathExists(p, dddDir, A.__manifest__)) rep.warn("define", `canvas_path '${pyStr(p)}' not found on disk`);
    if ("strategize" in A && "decompose" in A) {
      const subTypes = new Map();
      for (const x of list(A.strategize, "classifications")) subTypes.set(get(x, "subdomain"), get(x, "type"));
      const bc = list(A.decompose, "bounded_contexts").find((b) => pyEq(get(b, "id"), get(c, "context"))) || null;
      if (bc) {
        const types = new PySet(list(bc, "subdomains").map((s) => (subTypes.has(s) ? subTypes.get(s) : null)).filter((t) => t !== null && t !== undefined));
        const dom = get(dict(c, "strategic_classification"), "domain");
        if (types.size && !types.has(dom)) {
          rep.warn("define", `canvas '${pyStr(get(c, "context"))}' says ${pyStr(dom)} but strategize classified its subdomains as ${pyRepr(sorted(types.items))}`);
        }
      }
    }
  }
  for (const q of list(df, "quality_attributes")) {
    if (contexts.length) checkRefs(rep, "define", "quality_attributes[].context", [get(q, "context")], [...contexts, "system"], "warn");
  }
}

function checkBalance(rep, A) {
  const found = run1Problems(A.balance, A);
  for (const e of found.errors) rep.err("balance", e);
  for (const w of found.warnings) rep.warn("balance", w);
}

const idOf = (x) => get(x, "id");
const idEntry = (x) => [idOf(x), x];
const isExternalParty = (p) => get(p, "kind") === "external-system";
const isActorParty = (p) => !isExternalParty(p);

function errStep(rep, step, msg) {
  rep.err(step, msg);
}

function checkEntryParties(rep, pts, label, e) {
  const domain = pts.size ? [get(e, "domain")] : [];
  const consumers = pts.size ? list(e, "consumers") : [];
  checkRefs(rep, "contracts", `${label}.domain`, domain, pts, "warn");
  checkRefs(rep, "contracts", `${label}.consumers`, consumers, pts);
}

function entryFileMissing(dddDir, manifest, e, key) {
  return !pathExists(get(e, key), dddDir, manifest);
}

function entryFileError(e, key) {
  return `entries[${pyStr(idOf(e))}].${key} '${pyStr(get(e, key))}' not found on disk`;
}

function entryFileErrors(dddDir, manifest, e) {
  return ["schema", "example"].filter(entryFileMissing.bind(undefined, dddDir, manifest, e)).map(entryFileError.bind(undefined, e));
}

function strayEntryWarnings(msgs, label, e) {
  return msgs.size && !msgs.has(idOf(e)) ? [`${label} is not a connect message — new contract or renamed id?`] : [];
}

function semanticsWarnings(label, e) {
  return truthy(get(e, "semantics")) ? [] : [`${label} has no semantics — which business rule constrains this message?`];
}

function checkContractEntry(rep, A, dddDir, msgs, e) {
  const label = `entries[${pyStr(idOf(e))}]`;
  strayEntryWarnings(msgs, label, e).forEach(warnStep.bind(undefined, rep, "contracts"));
  checkEntryParties(rep, parties(A), label, e);
  entryFileErrors(dddDir, A.__manifest__, e).forEach(errStep.bind(undefined, rep, "contracts"));
  semanticsWarnings(label, e).forEach(warnStep.bind(undefined, rep, "contracts"));
}

function actorIds(A) {
  const fromParties = list(A.connect, "parties").filter(isActorParty).map(idOf);
  return new PySet([...knownIds(A, "discover", "actors"), ...knownIds(A, "understand", "actors"), ...fromParties]);
}

function externalIds(A) {
  const fromParties = list(A.connect, "parties").filter(isExternalParty).map(idOf);
  return new PySet([...knownIds(A, "discover", "external_systems"), ...fromParties]);
}

function addPlacement(placed, deployable, ctx) {
  placed.set(ctx, (placed.get(ctx) || new PySet()).add(deployable));
}

function placeDeployable(placed, d) {
  list(d, "contexts").filter(truthy).forEach(addPlacement.bind(undefined, placed, idOf(d)));
}

function placementsOf(organise) {
  const placed = new Map();
  list(organise, "deployables").forEach(placeDeployable.bind(undefined, placed));
  return placed;
}

const isPartyEnd = (actors, externals, x) => !truthy(x) || actors.has(x) || externals.has(x);
const unitOf = (placed, x) => placed.get(x) || new PySet();
const isSingle = (u) => u.size === 1;

function sameUnit(units) {
  return units.every(isSingle) && units.every(units[0].equals.bind(units[0]));
}

function inOneDeployable(placed, actors, externals, m) {
  const ends = [get(m, "producer"), ...list(m, "consumers")];
  const internal = placed.size > 0 && !ends.some(isPartyEnd.bind(undefined, actors, externals));
  return internal && sameUnit(ends.map(unitOf.bind(undefined, placed)));
}

function needsContract(actors, m) {
  const consumers = list(m, "consumers");
  const exempt = !consumers.length || get(m, "kind") === "response" || new PySet(consumers).has(get(m, "producer"));
  return !exempt && !(actors.has(get(m, "producer")) && consumers.every(actors.has.bind(actors)));
}

const isRemote = (isLocal, m) => !isLocal(m);
const isUncovered = (covered, mid) => !covered.has(mid);
const uncoveredError = (mid) => `connect message '${pyStr(mid)}' crosses a party boundary but has no contract entry`;
const inProcessWarning = (mid) => `entries[${pyStr(mid)}] is an in-process call (organise co-locates its ` +
  "parties in one deployable) — a wire contract invents a seam the " +
  "build does not have; cover it with a code-level test instead";

function warnInProcess(rep, open, isLocal, covered) {
  const contracted = open.filter(isLocal).map(idOf).filter(covered.has.bind(covered));
  contracted.map(inProcessWarning).forEach(warnStep.bind(undefined, rep, "contracts"));
}

function errUncovered(rep, open, isLocal, covered) {
  const missing = open.filter(isRemote.bind(undefined, isLocal)).map(idOf).filter(isUncovered.bind(undefined, covered));
  missing.map(uncoveredError).forEach(errStep.bind(undefined, rep, "contracts"));
}

function checkMessageCoverage(rep, A, msgs, covered) {
  const actors = actorIds(A);
  const isLocal = inOneDeployable.bind(undefined, placementsOf(A.organise), actors, externalIds(A));
  const open = [...msgs.values()].filter(needsContract.bind(undefined, actors));
  warnInProcess(rep, open, isLocal, covered);
  errUncovered(rep, open, isLocal, covered);
}

function checkContracts(rep, A, dddDir) {
  const entries = list(A.contracts, "entries");
  const msgs = new Map(list(A.connect, "messages").map(idEntry));
  checkDupes(rep, "contracts", "entries", ids(entries));
  entries.forEach(checkContractEntry.bind(undefined, rep, A, dddDir, msgs));
  checkMessageCoverage(rep, A, msgs, new PySet(entries.map(idOf)));
}

const DOMAIN_MODELS = ["domain-model", "event-sourced-domain-model"];
const contextOf = (c) => get(c, "context");
const patternOf = (c) => get(c, "implementation_pattern");
const isCore = (c) => get(c, "type") === "core";
const subdomainEntry = (x) => [get(x, "subdomain"), x];
const knownIds = (A, step, key) => (step in A ? ids(get(A[step], key)) : []);

function checkKnownRefs(rep, step, label, values, allowed) {
  checkRefs(rep, step, label, allowed.length ? values : [], allowed);
}

function contextClasses(subCls, b) {
  return list(b, "subdomains").filter(subCls.has.bind(subCls)).map(subCls.get.bind(subCls));
}

function undesignedCore(subCls, designedSet, b) {
  return contextClasses(subCls, b).some(isCore) && !designedSet.has(get(b, "id"));
}

function errUndesignedCore(rep, b) {
  rep.err("code", `core context '${pyStr(get(b, "id"))}' has no tactical design`);
}

function singlePattern(subCls, b) {
  const pats = new PySet(contextClasses(subCls, b).map(patternOf));
  return pats.size === 1 ? [[get(b, "id"), pats.items[0]]] : [];
}

function checkCodeStrategy(rep, A, designed) {
  const both = "strategize" in A && "decompose" in A;
  const subCls = new Map(list(both ? A.strategize : null, "classifications").map(subdomainEntry));
  const contexts = both ? list(A.decompose, "bounded_contexts") : [];
  contexts.filter(undesignedCore.bind(undefined, subCls, new PySet(designed))).forEach(errUndesignedCore.bind(undefined, rep));
  return new Map(contexts.flatMap(singlePattern.bind(undefined, subCls)));
}

function contextPatternWarnings(patternByCtx, c) {
  const cid = pyStr(contextOf(c));
  const exp = patternByCtx.has(contextOf(c)) ? patternByCtx.get(contextOf(c)) : null;
  const drift = truthy(exp) && !pyEq(patternOf(c), exp) ? [`contexts[${cid}] uses ${pyStr(patternOf(c))} but strategize chose ${pyStr(exp)}`] : [];
  const bare = DOMAIN_MODELS.includes(patternOf(c)) && !truthy(get(c, "aggregates")) ? [`contexts[${cid}] is a domain model but has no aggregates designed`] : [];
  return [...drift, ...bare];
}

function aggregateWarnings(dddDir, manifest, a) {
  const p = get(a, "canvas_path");
  const loose = truthy(get(a, "invariants")) ? [] : [`aggregate '${pyStr(get(a, "id"))}' has no invariants — if nothing must be protected, it may not need to be an aggregate`];
  const lost = pathExists(p, dddDir, manifest) ? [] : [`canvas_path '${pyStr(p)}' not found on disk`];
  return [...loose, ...lost];
}

function checkAggregate(rep, A, dddDir, cid, a) {
  const label = `contexts[${pyStr(cid)}].aggregates[${pyStr(get(a, "id"))}]`;
  checkKnownRefs(rep, "code", `${label}.commands`, list(a, "commands"), knownIds(A, "discover", "commands"));
  checkKnownRefs(rep, "code", `${label}.events`, list(a, "events"), knownIds(A, "discover", "events"));
  aggregateWarnings(dddDir, A.__manifest__, a).forEach(warnStep.bind(undefined, rep, "code"));
}

function checkCodeContext(rep, A, dddDir, patternByCtx, c) {
  const cid = contextOf(c);
  checkKnownRefs(rep, "code", `contexts[${pyStr(cid)}].deployable`, [get(c, "deployable")], knownIds(A, "organise", "deployables"));
  contextPatternWarnings(patternByCtx, c).forEach(warnStep.bind(undefined, rep, "code"));
  list(c, "aggregates").forEach(checkAggregate.bind(undefined, rep, A, dddDir, cid));
}

function designMissing(dddDir, manifest, c) {
  return !pathExists(get(c, "design_path"), dddDir, manifest);
}

function designWarning(c) {
  return `contexts[${pyStr(contextOf(c))}].design_path '${pyStr(get(c, "design_path"))}' not found on disk`;
}

function codePathWarnings(cd, dddDir, manifest) {
  const hp = get(dict(cd, "handoff"), "plan_path");
  const plan = pathExists(hp, dddDir, manifest) ? [] : [`handoff.plan_path '${pyStr(hp)}' not found on disk`];
  const designs = list(cd, "contexts").filter(designMissing.bind(undefined, dddDir, manifest)).map(designWarning);
  return [...plan, ...designs];
}

function checkCode(rep, A, dddDir) {
  const cd = A.code;
  const designed = list(cd, "contexts").map(contextOf);
  checkDupes(rep, "code", "contexts", designed);
  checkKnownRefs(rep, "code", "contexts[].context", designed, knownIds(A, "decompose", "bounded_contexts"));
  list(cd, "contexts").forEach(checkCodeContext.bind(undefined, rep, A, dddDir, checkCodeStrategy(rep, A, designed)));
  codePathWarnings(cd, dddDir, A.__manifest__).forEach(warnStep.bind(undefined, rep, "code"));
}

function checkDecisions(rep, s, A, dddDir) {
  const doc = A[s];
  const decisions = list(doc, "decisions");
  checkDupes(rep, s, "decisions", ids(decisions));
  const assumptions = ids(get(doc, "assumptions"));
  const questions = ids(get(doc, "open_questions"));
  for (const d of decisions) {
    const did = get(d, "id");
    const label = `decisions[${pyStr(did)}]`;
    checkRefs(rep, s, `${label}.chosen`, [get(d, "chosen")], ids(get(d, "options")));
    const records = dict(d, "records");
    checkRefs(rep, s, `${label}.records.assumption`, [get(records, "assumption")], assumptions);
    checkRefs(rep, s, `${label}.records.open_question`, [get(records, "open_question")], questions);
    const sup = get(d, "supersedes");
    if (sup !== null && sup !== undefined && !supersedesResolves(sup, A)) rep.err(s, `${label}.supersedes: unknown reference '${pyStr(sup)}'`);
    for (const o of list(d, "options")) {
      const p = get(o, "diagram");
      if (!pathExists(p, dddDir, A.__manifest__)) rep.warn(s, `${label}.options[${pyStr(get(o, "id"))}].diagram '${pyStr(p)}' not found on disk`);
    }
    if (get(d, "made_by") === "strategist" && !truthy(get(records, "assumption")) && !truthy(get(records, "open_question"))) {
      rep.warn(s, `${label} was made by the strategist but records no assumption or open question: downstream steps key off those and will not see this call`);
    }
  }
}

function supersedesResolves(sup, A) {
  if (typeof sup !== "string") return false;
  const i = sup.indexOf(":");
  if (i < 0) return false;
  const step = sup.slice(0, i);
  const did = sup.slice(i + 1);
  if (!STEPS.includes(step) || !(step in A)) return false;
  return new PySet(ids(get(A[step], "decisions"))).has(did);
}

function checkOrganiseStep(rep, A) {
  checkOrganise(rep, A, A.__manifest__);
}

const CHECKS = {
  understand: checkUnderstand, discover: checkDiscover, decompose: checkDecompose,
  strategize: checkStrategize, connect: checkConnect, organise: checkOrganiseStep, balance: checkBalance, define: checkDefine, code: checkCode,
  contracts: checkContracts,
};

const LIVE_STATUSES = ["done", "draft", "stale"];
const RUN_STATUSES = ["pending", "stale", "draft"];
const PLAIN_WORD_KEYS = ["what", "decided", "assumed", "riskiest"];
const NO_PLAIN_WORDS = "no plain_words — the artifact has no 'In plain words' section, so the only " +
  "reviewers who can catch its mistakes are the ones who can read it (modes.md §4)";
const hasStep = (A, s) => s in A;
const stepEntry = (manifest, s) => dict(dict(manifest, "steps"), s);
const artifactPath = (dddDir, s) => path.join(dddDir, FOLDER[s], `${s}.json`);
const artifactExists = (dddDir, s) => fs.existsSync(artifactPath(dddDir, s));
const isFor = (s, finding) => finding[0] === s;
const countFor = (findings, s) => findings.filter(isFor.bind(undefined, s)).length;

function warnPair(rep, [step, msg]) {
  rep.warn(step, msg);
}

function folderError(dddDir) {
  const ok = fs.existsSync(dddDir) && fs.statSync(dddDir).isDirectory();
  return ok ? null : new ExitError(`error: ${dddDir} does not exist (run ddd init or ddd-understand first)`, 2);
}

function optionsOf({ step = null, strict = false, notes = true, persist = true }) {
  return { step, strict, notes, persist };
}

function schemaProblems(doc, name) {
  const sch = loadSchema(name);
  const probs = [];
  if (sch) checkSchemaCore(doc, sch, name, probs);
  return probs;
}

function invalidManifest(rep, e) {
  rep.err("manifest", `invalid JSON: ${e.message}`);
}

function readManifest(rep, holder, mpath) {
  holder.manifest = JSON.parse(fs.readFileSync(mpath, "utf8"));
  schemaProblems(holder.manifest, "manifest").forEach(errStep.bind(undefined, rep, "manifest"));
}

function loadManifest(rep, mpath) {
  const holder = { manifest: null };
  const fail = invalidManifest.bind(undefined, rep);
  try { readManifest(rep, holder, mpath); } catch (e) { fail(e); }
  return holder.manifest;
}

function missingManifest(rep) {
  rep.warn("manifest", "manifest.json missing — run ddd init");
  return null;
}

function invalidArtifact(rep, s, p, e) {
  rep.err(s, `invalid JSON in ${p}: ${e.message}`);
}

function loadArtifact(rep, dddDir, A, s) {
  const p = artifactPath(dddDir, s);
  const fail = invalidArtifact.bind(undefined, rep, s, p);
  try { A[s] = JSON.parse(fs.readFileSync(p, "utf8")); } catch (e) { fail(e); }
  return A;
}

function lostArtifact(manifest, A, s) {
  return LIVE_STATUSES.includes(get(stepEntry(manifest, s), "status")) && !(s in A);
}

function errLostArtifact(rep, manifest, s) {
  rep.err(s, `manifest says '${get(stepEntry(manifest, s), "status")}' but ${FOLDER[s]}/${s}.json is missing — re-run ddd-${s} or mark it pending`);
}

function loadArtifacts(rep, dddDir) {
  const mpath = path.join(dddDir, "manifest.json");
  const manifest = fs.existsSync(mpath) ? loadManifest(rep, mpath) : missingManifest(rep);
  const A = STEPS.filter(artifactExists.bind(undefined, dddDir)).reduce(loadArtifact.bind(undefined, rep, dddDir), {});
  STEPS.filter(lostArtifact.bind(undefined, manifest, A)).forEach(errLostArtifact.bind(undefined, rep, manifest));
  return Object.assign(A, { __manifest__: manifest });
}

function markdownMissing(dddDir, s, md) {
  return !fs.existsSync(path.join(dddDir, FOLDER[s], md));
}

function markdownWarning(s, md) {
  return `human artifact ${FOLDER[s]}/${md} is missing (the JSON is the chain, but people review the Markdown)`;
}

function checkEnvelope(rep, A, dddDir, s) {
  const probs = schemaProblems(A[s], s);
  probs.forEach(errStep.bind(undefined, rep, s));
  if (!pyEq(get(A[s], "step"), s)) rep.err(s, `envelope.step is '${pyStr(get(A[s], "step"))}', expected '${s}'`);
  (MD_ARTIFACTS[s] || []).filter(markdownMissing.bind(undefined, dddDir, s)).map(markdownWarning.bind(undefined, s)).forEach(warnStep.bind(undefined, rep, s));
  return probs.length;
}

function predecessorWarnings(A, s) {
  const prev = STEPS[STEPS.indexOf(s) - 1];
  return prev !== undefined && !(prev in A) ? [`predecessor '${prev}' artifact missing — step was bootstrapped without it?`] : [];
}

function isThin(pw, k) {
  const v = get(pw, k);
  return !pyStr(truthy(v) ? v : "").trim() || pyStr(v).includes("TODO");
}

function plainWordsWarnings(doc) {
  const pw = get(doc, "plain_words");
  const thin = PLAIN_WORD_KEYS.filter(isThin.bind(undefined, pw));
  if (!isDict(pw)) return [NO_PLAIN_WORDS];
  return thin.length ? [`plain_words is unfinished: ${thin.join(", ")}`] : [];
}

const isBlocking = (q) => truthy(get(q, "blocking"));

function errBlockingDone(rep, s, q) {
  rep.err(s, `marked 'done' while blocking open question ${pyStr(get(q, "id"))} is unanswered ` +
    `(${pyStr(get(q, "text"))}) — set the step to 'draft' (ddd mark) or clear the blocking flag`);
}

function warnBlocking(rep, s, q) {
  rep.warn(s, `blocking open question ${pyStr(get(q, "id"))}: ${pyStr(get(q, "text"))}`);
}

function checkBlockingQuestions(rep, A, s) {
  const done = get(stepEntry(A.__manifest__, s), "status", "pending") === "done";
  list(A[s], "open_questions").filter(isBlocking).forEach((done ? errBlockingDone : warnBlocking).bind(undefined, rep, s));
}

function checkContent(rep, A, dddDir, s) {
  predecessorWarnings(A, s).forEach(warnStep.bind(undefined, rep, s));
  if (s in CHECKS) CHECKS[s](rep, A, dddDir);
  checkDecisions(rep, s, A, dddDir);
  plainWordsWarnings(A[s]).forEach(warnStep.bind(undefined, rep, s));
  checkBlockingQuestions(rep, A, s);
}

function checkTarget(rep, A, dddDir, s) {
  const missing = s in A ? [] : [`artifact ${FOLDER[s]}/${s}.json not found`];
  missing.forEach(errStep.bind(undefined, rep, s));
  const clean = s in A && checkEnvelope(rep, A, dddDir, s) === 0;
  if (clean) checkContent(rep, A, dddDir, s);
}

const stepTimestamp = (A, s) => [s, parseTs(get(A[s], "produced_at"))];
const isDated = (ts, s) => Boolean(ts[s]);
const newer = (ts, best, s) => (best === null || ts[s].epoch > ts[best].epoch ? s : best);

function newestBefore(ts, dated, k) {
  return dated.slice(0, k).reduce(newer.bind(undefined, ts), null);
}

function isStaleAt(ts, dated, s, k) {
  const prev = newestBefore(ts, dated, k);
  return prev !== null && ts[s].epoch < ts[prev].epoch;
}

function warnStale(rep, ts, dated, s) {
  const prev = newestBefore(ts, dated, dated.indexOf(s));
  rep.warn(s, `stale: produced ${ts[s].iso} but '${prev}' was re-produced ${ts[prev].iso} — re-run ddd-${s} (hand edits: bump produced_at with ddd stamp)`);
}

function staleSteps(rep, A) {
  const ts = Object.fromEntries(STEPS.filter(hasStep.bind(undefined, A)).map(stepTimestamp.bind(undefined, A)));
  const dated = STEPS.filter(isDated.bind(undefined, ts));
  const stale = dated.filter(isStaleAt.bind(undefined, ts, dated));
  stale.forEach(warnStale.bind(undefined, rep, ts, dated));
  return stale;
}

function markStale(manifest, s) {
  const e = setdefault(setdefault(manifest, "steps", {}), s, {});
  const live = ["done", "draft"].includes(get(e, "status"));
  if (live) e.status = "stale";
  return live;
}

function writeStale(manifest, stale, mpath, persist) {
  const changed = stale.map(markStale.bind(undefined, manifest)).some(Boolean);
  const written = changed && persist;
  Object.assign(manifest, changed ? { updated: now() } : {});
  if (written) writeManifest(mpath, manifest);
  return written;
}

function recordStale(manifest, stale, dddDir, persist) {
  const live = truthy(manifest) && stale.length > 0;
  return live && writeStale(manifest, stale, path.join(dddDir, "manifest.json"), persist);
}

const lacksCoinedTerms = (A, st) => st in A && !truthy(get(A[st], "coined_terms"));
const coinedStep = (m) => m[1];
const coinedWarning = (st) => [st, `glossary.md has a 'Coined by ddd-${st}' section but ${st}.json has no coined_terms[] — define cannot fold them in on re-run`];

function glossaryWarnings(dddDir, A) {
  const gpath = path.join(dddDir, "glossary.md");
  const text = fs.existsSync(gpath) ? fs.readFileSync(gpath, "utf8") : "";
  return [...text.matchAll(/^## Coined by ddd-([a-z]+)/gm)].map(coinedStep).filter(lacksCoinedTerms.bind(undefined, A)).map(coinedWarning);
}

function openQuestions(A, st, s) {
  return s in A ? pyLen(get(A[s], "open_questions", [])) : get(st, "open_questions", 0);
}

function stepRow(rep, A, s) {
  const st = stepEntry(A.__manifest__, s);
  const counts = { errors: countFor(rep.errors, s), warnings: countFor(rep.warnings, s) };
  return { step: s, status: get(st, "status", "pending"), artifact: s in A, updated: get(st, "updated", ""), open_questions: openQuestions(A, st, s), ...counts };
}

function needsRun(A, s) {
  const st = get(stepEntry(A.__manifest__, s), "status", "pending");
  return RUN_STATUSES.includes(st) || (st === "done" && !(s in A));
}

const isAddressed = (tgt, n) => pyIn(tgt, truthy(get(n, "for")) ? get(n, "for") : []);
const tagNote = (s, n) => [s, n];

function stepNotes(A, tgt, s) {
  return list(A[s], "notes_for_downstream").filter(isAddressed.bind(undefined, tgt)).map(tagNote.bind(undefined, s));
}

function noteBlock(A, tgt) {
  const found = STEPS.filter(hasStep.bind(undefined, A)).flatMap(stepNotes.bind(undefined, A, tgt));
  return found.length ? [{ step: tgt, notes: found }] : [];
}

function nextStep(A) {
  return A.__manifest__ ? (STEPS.find(needsRun.bind(undefined, A)) ?? null) : null;
}

function noteBlocks(A, next, notes) {
  return next && notes ? STEPS.filter(needsRun.bind(undefined, A)).flatMap(noteBlock.bind(undefined, A)) : [];
}

function findingsOf(rep, A) {
  return { errors: rep.errors, warnings: rep.warnings, info: rep.info, steps: STEPS.map(stepRow.bind(undefined, rep, A)) };
}

function runOf(A, options) {
  const next = nextStep(A);
  return { step: options.step, strict: options.strict, manifest: A.__manifest__, artifacts: A, next, notes: noteBlocks(A, next, options.notes) };
}

function reportOf(rep, A, dddDir, options, staleness) {
  const ok = rep.errors.length === 0 && !(options.strict && rep.warnings.length > 0);
  return { ddd_dir: dddDir, ok, ...findingsOf(rep, A), ...runOf(A, options), ...staleness, exitCode: ok ? 0 : 1 };
}

function checkStaleness(rep, A, dddDir, persist) {
  const stale = staleSteps(rep, A);
  return { stale, staleWritten: recordStale(A.__manifest__, stale, dddDir, persist) };
}

function checkWorkspace(rep, dddDir, step) {
  const A = loadArtifacts(rep, dddDir);
  const targets = step ? [step] : STEPS.filter(hasStep.bind(undefined, A));
  targets.forEach(checkTarget.bind(undefined, rep, A, dddDir));
  return A;
}

export function validate(dddDirIn, opts = {}) {
  const options = optionsOf(opts);
  const dddDir = path.resolve(dddDirIn ?? "ddd");
  const missing = folderError(dddDir);
  if (missing) throw missing;
  const rep = new Report();
  const A = checkWorkspace(rep, dddDir, options.step);
  const staleness = checkStaleness(rep, A, dddDir, options.persist);
  glossaryWarnings(dddDir, A).forEach(warnPair.bind(undefined, rep));
  return reportOf(rep, A, dddDir, options, staleness);
}

export function renderJson(report) {
  return pyDumps({
    ddd_dir: report.ddd_dir, ok: report.ok, errors: report.errors, warnings: report.warnings,
    info: report.info, steps: report.steps,
  }, { indent: 2 }) + "\n";
}

const pad = (v, n) => pyStr(v).padEnd(n);

export function renderText(report) {
  const { manifest } = report;
  const out = [];
  out.push(`DDD workspace: ${report.ddd_dir}`);
  if (report.step) {
    const s = report.step;
    if (s in report.artifacts) {
      const nE = report.errors.filter((x) => x[0] === s).length;
      const nW = report.warnings.filter((x) => x[0] === s).length;
      out.push(`validated ${s}: ${nE} error(s), ${nW} warning(s)`);
    } else {
      out.push(`validated ${s}: artifact missing`);
    }
  }
  if (truthy(manifest)) {
    out.push(`project=${pyStr(get(manifest, "project"))} mode=${pyStr(get(manifest, "mode"))} depth=${pyStr(get(manifest, "depth"))} scale_target=${pyDumps(get(manifest, "scale_target"))}`);
  }
  out.push(`${pad("step", 12)}${pad("status", 10)}${pad("json", 6)}${pad("open Q", 8)}${pad("err", 5)}${pad("warn", 6)}updated`);
  for (const r of report.steps) {
    out.push(`${pad(r.step, 12)}${pad(r.status, 10)}${pad(r.artifact ? "yes" : "-", 6)}${pad(r.open_questions, 8)}${pad(r.errors, 5)}${pad(r.warnings, 6)}${pyStr(r.updated)}`);
  }
  if (report.next) {
    out.push(`next: ddd-${report.next}`);
    for (const block of report.notes) {
      out.push(`notes addressed to ddd-${block.step} from upstream:`);
      for (const [s, n] of block.notes) out.push(`  [${s} ${pyStr(get(n, "id"))}] (${pyStr(get(n, "kind", "other"))}) ${pyStr(get(n, "text"))}`);
    }
  }
  if (report.errors.length) {
    out.push(`\n${report.errors.length} error(s):`);
    for (const [s, m] of report.errors) out.push(`  [${s}] ${m}`);
  }
  if (report.warnings.length) {
    out.push(`\n${report.warnings.length} warning(s):`);
    for (const [s, m] of report.warnings) out.push(`  [${s}] ${m}`);
  }
  for (const [s, m] of report.info) out.push(`  (${s}) ${m}`);
  out.push("\nRESULT: " + (report.ok ? "OK" : "FAIL"));
  return out.join("\n") + "\n";
}

const FLAG_NAMES = ["--status", "--strict", "--json", "--no-notes", "--step"];
const FLAG_SETTINGS = { "--status": ["status", true], "--strict": ["strict", true], "--json": ["json", true], "--no-notes": ["notes", false] };
const quoted = (s) => `'${s}'`;
const hasPrefix = (prefix, flag) => flag.startsWith(prefix);

function splitInline(tok) {
  const at = tok.indexOf("=");
  return at < 0 ? [tok, undefined] : [tok.slice(0, at), tok.slice(at + 1)];
}

function flagError(name, tok, matches) {
  return new UsageError(matches.length > 1 ? `ambiguous option: ${name} could match ${matches.join(", ")}` : `unrecognized arguments: ${tok}`);
}

function resolveFlag(name, tok) {
  const exact = FLAG_NAMES.includes(name) ? [name] : [];
  const matches = exact.length ? exact : FLAG_NAMES.filter(hasPrefix.bind(undefined, name));
  if (matches.length !== 1) throw flagError(name, tok, matches);
  return matches[0];
}

function stepValue(argv, i, inline) {
  const explicit = inline !== undefined;
  const value = explicit ? inline : argv[i + 1];
  if (!explicit && i + 1 >= argv.length) throw new UsageError("argument --step: expected one argument");
  return value;
}

function readStep(args, argv, i, inline) {
  const value = stepValue(argv, i, inline);
  if (!STEPS.includes(value)) throw new UsageError(`argument --step: invalid choice: '${value}' (choose from ${STEPS.map(quoted).join(", ")})`);
  args.step = value;
  return inline === undefined ? i + 2 : i + 1;
}

function setFlag(args, name, inline, i) {
  if (inline !== undefined) throw new UsageError(`argument ${name}: ignored explicit argument '${inline}'`);
  const [field, value] = FLAG_SETTINGS[name];
  args[field] = value;
  return i + 1;
}

function readFlag(state, argv, i) {
  const [given, inline] = splitInline(argv[i]);
  const name = resolveFlag(given, argv[i]);
  return name === "--step" ? readStep(state.args, argv, i, inline) : setFlag(state.args, name, inline, i);
}

function readSeparator(state, argv, i) {
  state.onlyPositional = true;
  return i + 1;
}

function readPositional(state, argv, i) {
  state.positional.push(argv[i]);
  return i + 1;
}

function readHelp(state, argv, i) {
  state.args.help = true;
  return i + 1;
}

const TOKEN_READERS = { separator: readSeparator, positional: readPositional, help: readHelp, flag: readFlag };

function tokenKind(onlyPositional, tok) {
  const separator = !onlyPositional && tok === "--";
  const positional = onlyPositional || !tok.startsWith("-") || tok === "-";
  const help = tok === "-h" || tok === "--help";
  return separator ? "separator" : positional ? "positional" : help ? "help" : "flag";
}

function readToken(state, argv, i) {
  return TOKEN_READERS[tokenKind(state.onlyPositional, argv[i])](state, argv, i);
}

function finishArgs(args, positional) {
  const [dir, ...extra] = positional;
  if (extra.length) throw new UsageError(`unrecognized arguments: ${extra.join(" ")}`);
  args.dddDir = dir === undefined ? args.dddDir : dir;
  return args;
}

export function parseArgs(argv) {
  const state = { args: { dddDir: "ddd", step: null, status: false, strict: false, json: false, notes: true, help: false }, positional: [], onlyPositional: false };
  let i = 0;
  while (i < argv.length) i = readToken(state, argv, i);
  return finishArgs(state.args, state.positional);
}

class UsageError extends Error {}

export async function main(argv, ctx = {}) {
  void ctx;
  let a;
  try {
    a = parseArgs(argv);
  } catch (e) {
    if (e instanceof UsageError) {
      process.stderr.write(`${USAGE}\nddd validate: error: ${e.message}\n`);
      return 2;
    }
    throw e;
  }
  if (a.help) {
    process.stdout.write(`${USAGE}\n\n  dir         workspace folder (default ./ddd)\n  --step      only validate this step's artifact (+ the references it makes upstream)\n  --no-notes  omit the "notes addressed to the next step" block\n  --status    print the step status table (also printed after validation)\n  --strict    treat warnings as errors (exit 1)\n  --json      machine-readable output\n\nExit code 0 = no errors, 1 = errors (or warnings with --strict), 2 = usage/IO problem.\n`);
    return 0;
  }
  let report;
  try {
    report = validate(a.dddDir, { step: a.step, strict: a.strict, notes: a.notes, persist: true });
  } catch (e) {
    if (e instanceof ExitError) {
      process.stderr.write(e.message + "\n");
      return e.exitCode;
    }
    throw e;
  }
  process.stdout.write(a.json ? renderJson(report) : renderText(report));
  return report.exitCode;
}

export default main;
