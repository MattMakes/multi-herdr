import fs from "node:fs";
import path from "node:path";
import { pyDumps } from "../../lib/jsonschema.mjs";
import {
  ArgError, cmpStr, get, getList, helpText, isDict, loadJson, parseArgs, plen, pyRepr, pyStr, readText, splitlines, truthy,
} from "./_py.mjs";

const STEPS = ["understand", "discover", "decompose", "strategize", "connect", "organise", "balance", "define", "code"];
const FOLDER = Object.fromEntries(STEPS.map((s, i) => [s, `${String(i + 1).padStart(2, "0")}-${s}`]));
const AGG_PATTERNS = ["domain-model", "event-sourced-domain-model"];
const DESIGN_HEADINGS = ["module layout", "application services", "ports", "adapters", "domain events", "read models", "persistence", "tests"];
const CANVAS_HEADINGS = ["description", "state transitions", "enforced invariants", "corrective policies", "handled commands", "created events", "throughput", "size"];
const PLACEHOLDERS = [/\bTODO\b/mi, /\bTBD\b/mi, /\(fixture\)/mi, /lorem ipsum/mi, /^\s*[-*]\s*…\s*$/mi, /<fill[- ]?in>/mi, /\bXXX\b/mi, /\{\{[^}]*\}\}/mi];
const PLACEHOLDER_SOURCES = ["\\bTODO\\b", "\\bTBD\\b", "\\(fixture\\)", "lorem ipsum", "^\\s*[-*]\\s*…\\s*$", "<fill[- ]?in>", "\\bXXX\\b", "\\{\\{[^}]*\\}\\}"];
const TBD_PHRASE = /payload:\s*TBD\s*[—–-]+\s*ask ddd-connect/i;
const COINED_HEADING = "coined by ddd-code";

const S = pyStr;

class Report {
  constructor() {
    this.errors = [];
    this.warnings = [];
    this.notes = [];
  }

  err(msg) { this.errors.push(msg); }

  warn(msg) { this.warnings.push(msg); }

  note(msg) { this.notes.push(msg); }
}

function ids(items, key = "id") {
  return (items ?? []).filter((x) => isDict(x) && get(x, key) !== null).map((x) => get(x, key));
}

function parseTs(s) {
  const t = pyStr(s ?? "None").replace(/Z$/, "+00:00");
  if (!/^\d{4}-\d{2}-\d{2}([T ]\d{2}:\d{2}(:\d{2}(\.\d+)?)?)?([+-]\d{2}:\d{2})?$/.test(t)) return null;
  const ms = Date.parse(/[+-]\d{2}:\d{2}$/.test(t) || !t.includes("T") ? t : t + "Z");
  return Number.isNaN(ms) ? null : ms;
}

function headings(md) {
  const out = [];
  for (const m of md.matchAll(/^#{1,4}\s+(.+)$/gm)) out.push(m[1].toLowerCase().replace(/[^a-z0-9 ]/g, " ").trim());
  return out;
}

function placeholderIn(text) {
  const scan = text.replace(new RegExp(TBD_PHRASE.source, "gi"), "payload pending ddd-connect");
  for (let i = 0; i < PLACEHOLDERS.length; i++) {
    if (PLACEHOLDERS[i].test(scan)) return PLACEHOLDER_SOURCES[i];
  }
  return null;
}

function checkMd(rep, label, p, required, projectRoot) {
  const md = readText(path.join(projectRoot, p));
  if (md === null) {
    rep.err(`${label}: file not found: ${p}`);
    return;
  }
  const hs = headings(md);
  for (const h of required) {
    if (!hs.some((x) => x.includes(h))) rep.warn(`${label}: no '${h}' heading in ${p}`);
  }
  const pat = placeholderIn(md);
  if (pat) rep.warn(`${label}: placeholder text (${pat}) left in ${p}`);
  const n = plen(md.trim());
  if (n < 200) rep.warn(`${label}: ${p} is only ${n} characters — is it a real design?`);
}

function escapeRe(s) {
  return s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

function checkGlossary(rep, code, dddDir) {
  const coined = getList(code, "coined_terms");
  const gl = readText(path.join(dddDir, "glossary.md"));
  if (gl === null) {
    if (coined.length) rep.warn("code.json lists coined_terms but glossary.md does not exist");
    return;
  }
  const sections = [];
  let cur = null;
  let buf = [];
  for (const line of splitlines(gl)) {
    if (line.startsWith("## ")) {
      if (cur !== null) sections.push([cur, buf.join("\n")]);
      cur = line.slice(3).trim();
      buf = [];
    } else {
      buf.push(line);
    }
  }
  if (cur !== null) sections.push([cur, buf.join("\n")]);
  const generated = sections.filter(([h]) => h.toLowerCase().endsWith(" context"));
  const coinedSec = sections.filter(([h]) => h.toLowerCase().startsWith(COINED_HEADING)).map(([, b]) => b).join("\n");
  const hasSec = sections.some(([h]) => h.toLowerCase().startsWith(COINED_HEADING));
  const hasTerm = (body, term) => new RegExp(`^\\*\\*${escapeRe(term)}\\*\\*`, "m").test(body);

  for (const t of coined) {
    const term = get(t, "term") || "";
    const where = generated.filter(([, b]) => hasTerm(b, term)).map(([h]) => h);
    if (where.length) {
      rep.warn(`coined term '${term}' is written inside the generated glossary section(s) ${pyRepr(where)} — define's renderer regenerates them; move it under '## Coined by ddd-code' (contract §5)`);
    }
    if (!hasTerm(coinedSec, term)) rep.warn(`coined term '${term}' (code.json coined_terms[]) is not under '## Coined by ddd-code' in glossary.md`);
    if (!truthy(get(t, "definition")) || !truthy(get(t, "context"))) rep.warn(`coined term '${term}' needs term, definition and context (contract §5)`);
  }
  if (hasSec) {
    const listed = new Set(coined.map((t) => get(t, "term")));
    for (const m of coinedSec.matchAll(/^\*\*(.+?)\*\*/gm)) {
      if (!listed.has(m[1])) rep.warn(`glossary.md '## Coined by ddd-code' has '${m[1]}' but code.json coined_terms[] does not — keep them in sync`);
    }
  }
}

const SPEC = {
  usage: "ddd code check [ddd_dir] [--strict] [--json] [--keep-prefill]",
  description: "deliverable lint for ddd-code, stricter than validate",
  options: {
    "--strict": { dest: "strict", action: "store_true" },
    "--json": { dest: "json", action: "store_true" },
    "--keep-prefill": { dest: "keep_prefill", action: "store_true", help: "do not remove 09-code/.prefill/ on success" },
  },
  positional: { dest: "ddd_dir", default: "ddd" },
};

const UPSTREAM = ["discover", "decompose", "strategize", "connect", "organise"];

function rethrow(e) {
  throw e;
}

function usageError(spec, e) {
  process.stderr.write(`usage: ${spec.usage}\nddd code check: error: ${e.message}\n`);
  return 2;
}

function parseCli(spec, argv) {
  let parsed;
  try {
    parsed = { args: parseArgs(spec, argv) };
  } catch (e) {
    parsed = e instanceof ArgError ? { code: usageError(spec, e) } : rethrow(e);
  }
  return parsed;
}

function refuse(message) {
  process.stderr.write(message);
  return 2;
}

function printHelp(spec) {
  process.stdout.write(helpText(spec));
  return 0;
}

function emit(rule, subject, item) {
  rule.act(subject, item);
}

function applyRule(subject, rule) {
  const items = rule.items ? rule.items(subject) : [subject];
  items.filter(rule.when.bind(undefined, subject)).forEach(emit.bind(undefined, rule, subject));
}

function applyRules(subject, rules) {
  rules.forEach(applyRule.bind(undefined, subject));
}

function always() {
  return true;
}

function loadStep(dddDir, step) {
  return [step, loadJson(path.join(dddDir, FOLDER[step], `${step}.json`))];
}

function workspaceOf(dddDir) {
  const projectRoot = path.dirname(dddDir);
  const A = Object.fromEntries(STEPS.map(loadStep.bind(undefined, dddDir)));
  return { dddDir, projectRoot, rel: path.relative(projectRoot, dddDir) || ".", A, code: A.code };
}

function dictStep(A, step) {
  return isDict(A[step]) ? A[step] : {};
}

function idOf(item) {
  return get(item, "id");
}

function idEntry(item) {
  return [get(item, "id"), item];
}

function ownedEntry(key, bc) {
  return [get(bc, "id"), new Set(getList(bc, key))];
}

function ownedSets(bcs, key) {
  return new Map(bcs.map(ownedEntry.bind(undefined, key)));
}

function ownedBy(bc, item) {
  return [item, bc];
}

function ownerPairs([bc, items]) {
  return [...items].map(ownedBy.bind(undefined, bc));
}

function ownerIndex(owns) {
  return new Map([...owns].flatMap(ownerPairs));
}

function ownerOf(owners, key) {
  return owners.has(key) ? owners.get(key) : null;
}

function subdomainEntry(classification) {
  return [get(classification, "subdomain"), classification];
}

function isCoreSubdomain(classes, subdomain) {
  return get(classes.get(subdomain) ?? {}, "type") === "core";
}

function hasCoreSubdomain(classes, bc) {
  return getList(bc, "subdomains").some(isCoreSubdomain.bind(undefined, classes));
}

function coreContexts(bcs, strat) {
  const classes = new Map(getList(strat, "classifications").map(subdomainEntry));
  return bcs.filter(hasCoreSubdomain.bind(undefined, classes)).map(idOf);
}

function hostPairs(d) {
  return [...(get(d, "hosts_runtime_of") ?? [])].map(ownedBy.bind(undefined, get(d, "id")));
}

function groupPair(groups, [key, value]) {
  return groups.set(key, [...(groups.get(key) ?? []), value]);
}

function hostIndex(deployables) {
  return deployables.flatMap(hostPairs).reduce(groupPair, new Map());
}

function discoverIndex(disc) {
  return {
    cmdIds: new Set(ids(get(disc, "commands"))),
    evIds: new Set(ids(get(disc, "events"))),
    candidates: new Set(ids(get(disc, "aggregate_candidates"))),
  };
}

function decomposeIndex(dec) {
  const bcs = getList(dec, "bounded_contexts");
  const ownsCmd = ownedSets(bcs, "owns_commands");
  return {
    bcs, bcIds: ids(bcs), ownsCmd, ownsAgg: ownedSets(bcs, "owns_aggregates"),
    cmdOwner: ownerIndex(ownsCmd), evOwner: ownerIndex(ownedSets(bcs, "owns_events")),
  };
}

function organiseIndex(org) {
  const deployables = getList(org, "deployables");
  return { depsById: new Map(deployables.map(idEntry)), hosts: hostIndex(deployables) };
}

function upstreamIndex(A) {
  const [disc, dec, strat, conn, org] = UPSTREAM.map(dictStep.bind(undefined, A));
  const decomposed = decomposeIndex(dec);
  return {
    ...discoverIndex(disc), ...decomposed, ...organiseIndex(org),
    coreCtx: coreContexts(decomposed.bcs, strat), msgs: getList(conn, "messages"),
  };
}

function hasCommand(s) {
  return truthy(get(s, "command"));
}

function commandEntry(s) {
  return [get(s, "command"), s];
}

function nameEntry(p) {
  return [get(p, "name"), p];
}

function isEventFrom(cid, m) {
  return get(m, "producer") === cid && get(m, "kind") === "event";
}

function deployableOf(depsById, c) {
  return depsById.has(get(c, "deployable")) ? depsById.get(get(c, "deployable")) : null;
}

function invariantOf(t) {
  return get(t, "invariant");
}

function sourceEvent(rm, e) {
  return [rm, e];
}

function readModelEvents(rm) {
  return getList(rm, "source_events").map(sourceEvent.bind(undefined, rm));
}

function serviceLists(idx, cid, c) {
  const ports = new Map(getList(c, "ports").map(nameEntry));
  return {
    svcByCmd: new Map(getList(c, "application_services").filter(hasCommand).map(commandEntry)),
    ownedCmds: [...(idx.ownsCmd.get(cid) ?? new Set())].sort(cmpStr),
    ports: [...ports.values()], portNames: new Set(ports.keys()), adapters: getList(c, "adapters"),
  };
}

function testLists(idx, cid, c) {
  const tests = getList(c, "tests");
  return {
    tests, tInv: new Set(tests.map(invariantOf)), producedHere: idx.msgs.filter(isEventFrom.bind(undefined, cid)),
    readModelEvents: getList(c, "read_models").flatMap(readModelEvents),
  };
}

function contextView(run, cid, c) {
  return {
    ...run, cid, c, tag: `[${S(cid)}]`, pat: get(c, "implementation_pattern"), aggs: getList(c, "aggregates"),
    mp: get(c, "module_path") || "", dep: deployableOf(run.idx.depsById, c), aci: get(c, "also_compiled_into") ?? [],
    ...serviceLists(run.idx, cid, c), ...testLists(run.idx, cid, c),
  };
}

function expectedDesignPath(v) {
  return `${v.ws.rel}/09-code/${S(v.cid)}/design.md`;
}

function modulePathError(v) {
  const used = v.modulePaths.has(v.mp) ? `${v.tag} module_path '${S(v.mp)}' is also used by '${S(v.modulePaths.get(v.mp))}' — one module per context` : null;
  return truthy(v.mp) ? used : `${v.tag} module_path is empty`;
}

function hostsContext(deployable, cid) {
  return (get(deployable, "hosts_runtime_of") ?? []).includes(cid);
}

function startsWithPrefix(text, prefix) {
  return text.startsWith(prefix);
}

function insideDeployable(v) {
  const depId = S(get(v.dep ?? {}, "id"));
  const inside = [`apps/${depId}/`, `services/${depId}/`, `${depId}/`].some(startsWithPrefix.bind(undefined, S(v.mp)));
  return truthy(v.aci) && truthy(v.dep) && truthy(v.mp) && inside;
}

function ownedElsewhere(owners, key, cid) {
  return ![null, cid].includes(ownerOf(owners, key));
}

function notDiscoverCommand(v, sc) {
  return v.idx.cmdIds.size > 0 && !v.idx.cmdIds.has(sc);
}

function serviceCommandError(v, sc) {
  return notDiscoverCommand(v, sc)
    ? `${v.tag} application service command '${S(sc)}' is not a discover command id`
    : `${v.tag} application service handles '${S(sc)}' which decompose gave to '${S(ownerOf(v.idx.cmdOwner, sc))}'`;
}

function isKind(kind, port) {
  return get(port, "kind") === kind;
}

function implementsPort(name, adapter) {
  return get(adapter, "port") === name;
}

function drivenPortNamed(test, port) {
  return get(port, "kind") === "driven" && test(S(get(port, "name") ?? "").toLowerCase());
}

function isPublisherName(name) {
  return name.includes("publish");
}

function isRepositoryName(name) {
  return name.endsWith("repository");
}

function needsIdempotency(cid, m) {
  return getList(m, "consumers").includes(cid) && get(m, "kind") === "event" && get(m, "delivery") === "at-least-once";
}

function tbdEventId(t) {
  return S(get(t, "invariant") || "").split("contract: ").join("");
}

function namesEvent(eid, q) {
  return truthy(eid) && S(get(q, "text") || "").includes(eid);
}

function tbdQuestions(v, t) {
  return getList(v.ws.code, "open_questions").filter(namesEvent.bind(undefined, tbdEventId(t)));
}

function hasTbdPayload(t) {
  return TBD_PHRASE.test(get(t, "test") || "");
}

function handlesCommand(oc, ag) {
  return getList(ag, "commands").includes(oc);
}

function unhandledByAggregate(v, oc) {
  return AGG_PATTERNS.includes(v.pat) && v.aggs.length > 0 && !v.aggs.some(handlesCommand.bind(undefined, oc));
}

function handledBy(v, oc) {
  return get(v.svcByCmd.get(oc) ?? {}, "handled_by");
}

function isDroppedCandidate(candidates, d) {
  return get(d, "collection") === "aggregate_candidates" && candidates.has(get(d, "id"));
}

function hasId(id, item) {
  return get(item, "id") === id;
}

function droppedCandidates(v) {
  return getList(v.ws.code, "deprecated").filter(isDroppedCandidate.bind(undefined, v.idx.candidates));
}

function droppedHere(v, d) {
  return (v.idx.ownsAgg.get(v.cid) ?? new Set()).has(get(d, "id")) && !v.aggs.some(hasId.bind(undefined, get(d, "id")));
}

function aggregateView(v, ag, i) {
  const aid = get(ag, "id");
  return { ...v, ag, aid, dup: v.aggs.slice(0, i).map(idOf).includes(aid) };
}

function aggregateViews(v) {
  return v.aggs.map(aggregateView.bind(undefined, v));
}

function expectedCanvasPath(a) {
  return `${a.ws.rel}/09-code/${S(a.cid)}/aggregate-canvas-${S(a.aid)}.md`;
}

function unownedCommand(a, cm) {
  return !ownedElsewhere(a.idx.cmdOwner, cm, a.cid) && ownerOf(a.idx.cmdOwner, cm) === null && a.idx.cmdIds.size > 0;
}

function notCandidate(a) {
  return !a.idx.candidates.has(a.aid) && !(a.idx.ownsAgg.get(a.cid) ?? new Set()).has(a.aid);
}

const AGGREGATE_RULES = [
  { when: (a) => a.dup, act: (a) => a.rep.err(`${a.tag} duplicate aggregate id '${S(a.aid)}'`) },
  {
    when: (a) => get(a.ag, "canvas_path") !== expectedCanvasPath(a),
    act: (a) => a.rep.err(`${a.tag} aggregate '${S(a.aid)}' canvas_path must be '${expectedCanvasPath(a)}' (got ${pyRepr(get(a.ag, "canvas_path"))})`),
  },
  {
    when: (a) => get(a.ag, "canvas_path") === expectedCanvasPath(a),
    act: (a) => checkMd(a.rep, `${a.tag} canvas ${S(a.aid)}`, expectedCanvasPath(a), CANVAS_HEADINGS, a.ws.projectRoot),
  },
  { when: (a) => !truthy(get(a.ag, "invariants")), act: (a) => a.rep.err(`${a.tag} aggregate '${S(a.aid)}' has no invariants — protect something or drop the aggregate`) },
  { when: (a) => !truthy(get(a.ag, "commands")), act: (a) => a.rep.err(`${a.tag} aggregate '${S(a.aid)}' handles no commands`) },
  {
    when: (a) => !truthy(get(a.ag, "state_transitions")),
    act: (a) => a.rep.warn(`${a.tag} aggregate '${S(a.aid)}' has no state_transitions — even 'created→active→closed' makes the lifecycle explicit`),
  },
  {
    when: notCandidate,
    act: (a) => a.rep.warn(`${a.tag} aggregate '${S(a.aid)}' was not a discover candidate nor in decompose.owns_aggregates — fine if justified in the canvas`),
  },
  {
    items: (a) => getList(a.ag, "commands"), when: (a, cm) => ownedElsewhere(a.idx.cmdOwner, cm, a.cid),
    act: (a, cm) => a.rep.err(`${a.tag} aggregate '${S(a.aid)}' handles '${S(cm)}', which decompose gave to '${S(ownerOf(a.idx.cmdOwner, cm))}' — fix the boundary upstream, not here`),
  },
  {
    items: (a) => getList(a.ag, "commands"), when: unownedCommand,
    act: (a, cm) => a.rep.warn(`${a.tag} aggregate '${S(a.aid)}' handles '${S(cm)}', which no context owns in decompose`),
  },
  {
    items: (a) => getList(a.ag, "events"), when: (a, e) => ownedElsewhere(a.idx.evOwner, e, a.cid),
    act: (a, e) => a.rep.err(`${a.tag} aggregate '${S(a.aid)}' emits '${S(e)}', which decompose gave to '${S(ownerOf(a.idx.evOwner, e))}'`),
  },
  {
    items: (a) => getList(a.ag, "invariants"), when: (a, inv) => !a.tInv.has(inv),
    act: (a, inv) => a.rep.warn(`${a.tag} invariant '${S(inv)}' of '${S(a.aid)}' has no test with the same wording in tests[]`),
  },
  {
    when: (a) => !a.ports.some(drivenPortNamed.bind(undefined, isRepositoryName)),
    act: (a) => a.rep.warn(`${a.tag} aggregate '${S(a.aid)}' but no driven *Repository port`),
  },
];

const PLACEMENT_RULES = [
  {
    when: (v) => get(v.c, "design_path") !== expectedDesignPath(v),
    act: (v) => v.rep.err(`${v.tag} design_path must be '${expectedDesignPath(v)}' (got ${pyRepr(get(v.c, "design_path"))})`),
  },
  {
    when: (v) => get(v.c, "design_path") === expectedDesignPath(v),
    act: (v) => checkMd(v.rep, `${v.tag} design.md`, get(v.c, "design_path"), DESIGN_HEADINGS, v.ws.projectRoot),
  },
  { when: (v) => modulePathError(v) !== null, act: (v) => v.rep.err(modulePathError(v)) },
  { when: always, act: (v) => v.modulePaths.set(v.mp, v.cid) },
  {
    when: (v) => truthy(v.dep) && get(v.dep, "kind") === "frontend",
    act: (v) => v.rep.err(`${v.tag} deployable '${S(get(v.dep, "id"))}' is a frontend — \`deployable\` stays the server-side owner; a frontend that runs the model goes in also_compiled_into (contract §4.8)`),
  },
  {
    items: (v) => [...v.aci], when: (v, x) => !v.idx.depsById.has(x),
    act: (v, x) => v.rep.err(`${v.tag} also_compiled_into '${S(x)}' is not an organise deployable`),
  },
  {
    items: (v) => [...v.aci], when: (v, x) => v.idx.depsById.has(x) && !hostsContext(v.idx.depsById.get(x), v.cid),
    act: (v, x) => v.rep.warn(`${v.tag} also_compiled_into '${S(x)}' but organise does not list '${S(v.cid)}' in that deployable's hosts_runtime_of — fix one side`),
  },
  {
    items: (v) => v.idx.hosts.get(v.cid) ?? [], when: (v, x) => !v.aci.includes(x),
    act: (v, x) => v.rep.warn(`${v.tag} organise says '${S(x)}' hosts this context's runtime — set also_compiled_into: ["${S(x)}"] and make module_path the shared domain package (contract §4.8)`),
  },
  {
    when: insideDeployable,
    act: (v) => v.rep.warn(`${v.tag} module_path '${S(v.mp)}' sits inside deployable '${S(get(v.dep ?? {}, "id"))}' although ${pyRepr(v.aci)} also compile it — use a shared domain package (e.g. packages/${S(v.cid)}/src)`),
  },
  {
    when: (v) => !insideDeployable(v) && truthy(v.aci),
    act: (v) => v.rep.note(`${v.tag} shared domain package '${S(v.mp)}', deployable '${S(get(v.c, "deployable"))}', also compiled into ${pyRepr(v.aci)} — accepted (contract §4.8)`),
  },
];

const SERVICE_RULES = [
  { when: (v) => AGG_PATTERNS.includes(v.pat) && !v.aggs.length, act: (v) => v.rep.err(`${v.tag} is a ${S(v.pat)} context but has no aggregates`) },
  {
    when: (v) => !AGG_PATTERNS.includes(v.pat) && v.aggs.length > 0,
    act: (v) => v.rep.err(`${v.tag} is a ${S(v.pat)} context but lists aggregates — transaction-script/active-record contexts get use cases + persistence, not aggregates (or change the pattern upstream in strategize)`),
  },
  {
    items: (v) => [...v.svcByCmd.keys()], when: (v, sc) => notDiscoverCommand(v, sc) || ownedElsewhere(v.idx.cmdOwner, sc, v.cid),
    act: (v, sc) => v.rep.err(serviceCommandError(v, sc)),
  },
  {
    items: (v) => v.ownedCmds, when: (v, oc) => !v.svcByCmd.has(oc),
    act: (v, oc) => v.rep.warn(`${v.tag} owned command '${S(oc)}' has no application service`),
  },
  {
    when: (v) => !v.ports.some(isKind.bind(undefined, "driving")),
    act: (v) => v.rep.warn(`${v.tag} no driving port — how does anything call this context (HTTP, message handler, CLI, test)?`),
  },
  {
    items: (v) => v.adapters, when: (v, ad) => !v.portNames.has(get(ad, "port")),
    act: (v, ad) => v.rep.err(`${v.tag} adapter '${S(get(ad, "implementation"))}' implements unknown port '${S(get(ad, "port"))}'`),
  },
  {
    items: (v) => v.ports.filter(isKind.bind(undefined, "driven")), when: (v, p) => !v.adapters.some(implementsPort.bind(undefined, get(p, "name"))),
    act: (v, p) => v.rep.warn(`${v.tag} driven port '${S(get(p, "name"))}' has no adapter (at least an in-memory/fake one for tests)`),
  },
  {
    when: (v) => v.producedHere.length > 0 && !v.ports.some(drivenPortNamed.bind(undefined, isPublisherName)),
    act: (v) => v.rep.warn(`${v.tag} publishes ${pyRepr(v.producedHere.map(idOf))} but has no driven publisher port`),
  },
];

const TEST_RULES = [
  {
    items: (v) => v.producedHere, when: (v, m) => !v.tInv.has(`contract: ${S(get(m, "id"))}`),
    act: (v, m) => v.rep.warn(`${v.tag} published event '${S(get(m, "id"))}' has no contract test (tests[].invariant = 'contract: ${S(get(m, "id"))}')`),
  },
  {
    items: (v) => v.idx.msgs.filter(needsIdempotency.bind(undefined, v.cid)), when: (v, m) => !v.tInv.has(`idempotent: ${S(get(m, "id"))}`),
    act: (v, m) => v.rep.warn(`${v.tag} consumes '${S(get(m, "id"))}' at-least-once but has no idempotency test (tests[].invariant = 'idempotent: ${S(get(m, "id"))}')`),
  },
  {
    items: (v) => v.tests.filter(hasTbdPayload), when: (v, t) => tbdQuestions(v, t).length > 0,
    act: (v, t) => v.rep.note(`${v.tag} contract test for '${tbdEventId(t)}' waits on ddd-connect for the payload — open question ${S(get(tbdQuestions(v, t)[0], "id"))} (not a placeholder)`),
  },
  {
    items: (v) => v.tests.filter(hasTbdPayload), when: (v, t) => !tbdQuestions(v, t).length,
    act: (v, t) => v.rep.warn(`${v.tag} contract test for '${tbdEventId(t)}' says payload TBD but no open question names '${tbdEventId(t)}' for ddd-connect — add one`),
  },
  {
    items: (v) => v.readModelEvents, when: (v, [, e]) => v.idx.evIds.size > 0 && !v.idx.evIds.has(e),
    act: (v, [rm, e]) => v.rep.err(`${v.tag} read model '${S(get(rm, "name"))}' sources unknown event '${S(e)}'`),
  },
];

const AGGREGATE_LOOP_RULES = [
  { items: aggregateViews, when: always, act: (v, a) => applyRules(a, AGGREGATE_RULES) },
  {
    items: (v) => v.ownedCmds, when: (v, oc) => unhandledByAggregate(v, oc) && truthy(handledBy(v, oc)),
    act: (v, oc) => v.rep.note(`${v.tag} '${S(oc)}' is handled by a ${S(handledBy(v, oc))} application service, not an aggregate (upstream decision) — accepted (contract §4.8)`),
  },
  {
    items: (v) => v.ownedCmds, when: (v, oc) => unhandledByAggregate(v, oc) && !truthy(handledBy(v, oc)),
    act: (v, oc) => v.rep.warn(`${v.tag} owned command '${S(oc)}' is handled by no aggregate — assign it to one, or when an upstream decision note vetoes an aggregate set handled_by: "transaction-script" on its application service (contract §4.8)`),
  },
  {
    items: droppedCandidates, when: droppedHere,
    act: (v, d) => v.rep.note(`${v.tag} candidate '${S(get(d, "id"))}' dropped: ${S(get(d, "reason"))}`),
  },
];

const CONTEXT_RULES = [...PLACEMENT_RULES, ...SERVICE_RULES, ...TEST_RULES, ...AGGREGATE_LOOP_RULES];

function checkContext(run, [cid, c]) {
  applyRules(contextView(run, cid, c), CONTEXT_RULES);
}

function mentionedIn(low, cc) {
  return low.includes(S(cc).toLowerCase());
}

function namesCore(text, coreCtx) {
  return coreCtx.some(mentionedIn.bind(undefined, text.toLowerCase()));
}

function sliceOneSkipsCore(plan, coreCtx) {
  const firstSlice = /^#{2,3}\s+slice\s*1\b.*$/mi.exec(plan);
  const checked = coreCtx.length > 0 && firstSlice !== null && !namesCore(firstSlice[0], coreCtx);
  const end = checked ? firstSlice.index + firstSlice[0].length : 0;
  return checked && !namesCore(plan.slice(end, end + 600), coreCtx);
}

function isStale(code, define) {
  const tCode = parseTs(get(code, "produced_at"));
  const tDef = parseTs(get(define ?? {}, "produced_at"));
  return tCode !== null && tDef !== null && tCode < tDef;
}

function scaffoldFileMissing(run, fpath) {
  return !fs.existsSync(path.resolve(run.ws.projectRoot, S(fpath)));
}

function hasPlan(run) {
  return run.plan !== null;
}

const ENVELOPE_RULES = [
  {
    items: () => ["assumptions", "open_questions"], when: (run, k) => !Array.isArray(get(run.ws.code, k)),
    act: (run, k) => run.rep.err(`envelope: '${k}' must be a list`),
  },
  {
    when: (run) => isStale(run.ws.code, run.ws.A.define),
    act: (run) => run.rep.warn(`produced_at ${S(get(run.ws.code, "produced_at"))} is older than define.json — run ddd stamp after the last edit or the step will be marked stale`),
  },
  { when: (run) => !truthy(get(run.ws.code, "inputs")), act: (run) => run.rep.warn("envelope.inputs is empty — list the artifacts actually read") },
  {
    when: (run) => get(run.ws.code, "mode") === "auto" && !truthy(get(run.ws.code, "assumptions")),
    act: (run) => run.rep.warn("auto mode with zero assumptions — an auto run always guesses something (language, invariants, sizes); record it"),
  },
  { when: always, act: (run) => checkGlossary(run.rep, run.ws.code, run.ws.dddDir) },
  {
    items: (run) => run.idx.bcIds, when: (run, bc) => !run.designed.has(bc),
    act: (run, bc) => run.rep.err(`context '${S(bc)}' has no entry in code.json — every bounded context needs a design.md (ACL/adapter-only for bought/generic ones)`),
  },
  { items: (run) => [...run.designed], when: always, act: checkContext },
];

const SCAFFOLD_RULES = [
  {
    when: (run) => truthy(get(run.sc, "generated")) && !getList(run.sc, "files").length,
    act: (run) => run.rep.err("scaffold.generated is true but scaffold.files is empty"),
  },
  {
    when: (run) => !truthy(get(run.sc, "generated")) && getList(run.sc, "files").length > 0,
    act: (run) => run.rep.warn("scaffold.generated is false but scaffold.files lists files — which is it?"),
  },
  { items: (run) => getList(run.sc, "files"), when: scaffoldFileMissing, act: (run, f) => run.rep.warn(`scaffold file listed but not on disk: ${S(f)}`) },
];

const PLAN_RULES = [
  {
    when: (run) => get(get(run.ws.code, "handoff") ?? {}, "plan_path") !== run.expectedHp,
    act: (run) => run.rep.err(`handoff.plan_path must be '${run.expectedHp}' (got ${pyRepr(get(get(run.ws.code, "handoff") ?? {}, "plan_path"))})`),
  },
  { when: (run) => !hasPlan(run), act: (run) => run.rep.err(`implementation plan missing: ${run.expectedHp}`) },
  {
    items: (run) => (hasPlan(run) ? [...run.designed.keys()] : []), when: (run, cid) => !run.plan.toLowerCase().includes(S(cid).toLowerCase()),
    act: (run, cid) => run.rep.warn(`implementation-plan.md never mentions context '${S(cid)}'`),
  },
  {
    when: (run) => hasPlan(run) && !/hand-?off/.test(run.plan.toLowerCase()),
    act: (run) => run.rep.warn("implementation-plan.md has no hand-off section (software:create-plan / TDD)"),
  },
  {
    when: (run) => hasPlan(run) && sliceOneSkipsCore(run.plan, run.idx.coreCtx),
    act: (run) => run.rep.warn(`Slice 1 does not name a core context (${pyRepr(run.idx.coreCtx)}) — core first`),
  },
  {
    when: (run) => hasPlan(run) && placeholderIn(run.plan) !== null,
    act: (run) => run.rep.warn(`implementation-plan.md: placeholder text (${placeholderIn(run.plan)}) left in`),
  },
];

const DELIVERABLE_RULES = [...ENVELOPE_RULES, ...SCAFFOLD_RULES, ...PLAN_RULES];

function contextEntry(c) {
  return [get(c, "context"), c];
}

function runOf(ws) {
  const expectedHp = `${ws.rel}/09-code/implementation-plan.md`;
  return {
    ws, rep: new Report(), idx: upstreamIndex(ws.A), modulePaths: new Map(),
    designed: new Map(getList(ws.code, "contexts").map(contextEntry)), sc: get(ws.code, "scaffold") ?? {},
    expectedHp, plan: readText(path.join(ws.projectRoot, expectedHp)),
  };
}

function deleteFolder(folder) {
  fs.rmSync(folder, { recursive: true, force: true });
  return folder;
}

function removePrefill(ok, keep, dddDir) {
  const pre = path.join(dddDir, "09-code", ".prefill");
  return ok && !keep && isDirectory(pre) ? deleteFolder(pre) : null;
}

function prefixed(mark, message) {
  return `${mark}${message}`;
}

function section(list, title, mark) {
  return list.length ? [`\n${list.length} ${title}:`, ...list.map(prefixed.bind(undefined, mark))] : [];
}

function aggregateCount(n, c) {
  return n + getList(c, "aggregates").length;
}

function summaryLine(run) {
  const nAggs = [...run.designed.values()].reduce(aggregateCount, 0);
  return `contexts designed: ${run.designed.size}/${run.idx.bcIds.length}  aggregates: ${nAggs}  scaffold.generated=${S(get(run.sc, "generated"))}`;
}

function textReport(run, removed, ok) {
  const rep = run.rep;
  return [
    `ddd-code deliverable check: ${run.ws.dddDir}`, summaryLine(run),
    ...section(rep.errors, "error(s)", "  E "), ...section(rep.warnings, "warning(s)", "  W "),
    ...section(rep.notes, "accepted exception(s)", "  i "),
    ...(removed ? [`\nremoved ${removed} (pre-fill briefs are scaffolding; ddd code prefill regenerates them)`] : []),
    "\nRESULT: " + (ok ? "OK" : "FAIL"),
  ].join("\n");
}

function jsonReport(rep, ok, removed) {
  return pyDumps({ ok, errors: rep.errors, warnings: rep.warnings, notes: rep.notes, removed_prefill: removed }, { indent: 2 });
}

function finishRun(run, a) {
  const ok = !run.rep.errors.length && !(a.strict && run.rep.warnings.length);
  const removed = removePrefill(ok, a.keep_prefill, run.ws.dddDir);
  process.stdout.write((a.json ? jsonReport(run.rep, ok, removed) : textReport(run, removed, ok)) + "\n");
  return ok ? 0 : 1;
}

function lintLoaded(ws, a) {
  const run = runOf(ws);
  applyRules(run, DELIVERABLE_RULES);
  return finishRun(run, a);
}

function checkLoaded(ws, a) {
  const valid = truthy(ws.code) && isDict(ws.code);
  return valid ? lintLoaded(ws, a) : refuse(`error: ${ws.rel}/09-code/code.json missing or invalid JSON\n`);
}

function checkWorkspace(a) {
  const dddDir = path.resolve(a.ddd_dir);
  return isDirectory(dddDir) ? checkLoaded(workspaceOf(dddDir), a) : refuse(`error: ${dddDir} does not exist\n`);
}

export async function main(argv) {
  const parsed = parseCli(SPEC, argv);
  if (parsed.code !== undefined) return parsed.code;
  const args = parsed.args;
  const help = args.help === true;
  return help ? printHelp(SPEC) : checkWorkspace(args);
}

function isDirectory(p) {
  try { return fs.statSync(p).isDirectory(); } catch { return false; }
}
