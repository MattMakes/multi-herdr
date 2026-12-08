import fs from "node:fs";
import path from "node:path";
import { pyDumps, pyRepr, pyStr } from "../../lib/jsonschema.mjs";

const DOC = `Render and lint ddd/05-connect/connect.json: mermaid sequence diagrams, message-flows.md, coupling checks.

Usage:
  ddd connect render [<ddd-dir>] [--write-mermaid] [--write-md] [--check] [--quiet]

  (no flags)        print the rendered message-flows.md to stdout
  --write-mermaid   fill/overwrite flows[].mermaid in connect.json from flows[].steps (keeps every other key)
  --write-md        write <ddd-dir>/05-connect/message-flows.md (overwrites — reconcile hand edits first, contract §7)
  --check           lint: things ddd validate does not check (seq contiguity, sync/via consistency, sync chains,
                    chatty flows, uncovered cross-context policies, mechanism vs steps, shared db, payload size)
  --quiet           with --check: only print findings and RESULT

Reads <ddd-dir>/05-connect/connect.json (required) plus manifest, understand, discover, decompose, strategize
when present (for display names, party kinds, ownership and relationships). Zero dependencies.
Exit 0 = ok, 1 = lint errors (with --check), 2 = usage/IO problem.

Conventions rendered (see SKILL.md "Output rules"):
  arrows: sync command/query  ->>   async command/event  -)   response  -->> (or --) if async)
  labels: "<message-id> (<kind> via <via>)"; step.note -> "Note over from,to"; consecutive steps sharing
  step.when are wrapped in "opt <when> … end"; participant ids are sanitised, display names come from
  decompose/discover (or connect.json parties[] for a party discover never named); actors use the \`actor\`
  keyword; external systems are suffixed "(external)". Labels, notes and \`when\` are plain text — the renderer
  escapes \`;\` and \`#\` itself. messages[].channels[] (a secondary channel) is listed in the catalogue notes.
`;

const out = (s) => process.stdout.write(s);
const err = (s) => process.stderr.write(s);

const SAFE = /[^A-Za-z0-9_]/g;
const RESERVED = new Set(["end", "participant", "actor", "note", "loop", "alt", "else", "opt", "par", "and", "rect", "activate",
  "deactivate", "box", "critical", "option", "break", "autonumber", "title", "links", "link",
  "properties", "details", "create", "destroy", "sequencediagram"]);
const FOLDER = { understand: "01-understand", discover: "02-discover", decompose: "03-decompose", strategize: "04-strategize", connect: "05-connect" };
const VIAS = new Set(["http", "grpc", "message-bus", "in-process", "file", "db", "other"]);
const DELIVERIES = new Set(["sync", "at-most-once", "at-least-once", "exactly-once"]);

const isDict = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
const has = (o, k) => isDict(o) && Object.prototype.hasOwnProperty.call(o, k);
const get = (o, k, d = null) => (has(o, k) ? o[k] : d);
const list = (v) => (Array.isArray(v) ? v : []);
const truthy = (v) => {
  if (v === null || v === undefined || v === false || v === 0 || v === "") return false;
  if (Array.isArray(v)) return v.length > 0;
  if (isDict(v)) return Object.keys(v).length > 0;
  return Boolean(v);
};
const or = (v, d) => (truthy(v) ? v : d);
const dictOr = (v) => (isDict(v) ? v : {});
const pyLen = (v) => (typeof v === "string" ? [...v].length : Array.isArray(v) ? v.length : isDict(v) ? Object.keys(v).length : 0);
const cmp = (a, b) => (a < b ? -1 : a > b ? 1 : 0);
const sortedStr = (it) => [...it].sort((a, b) => cmp(pyStr(a), pyStr(b)));
const setEq = (s, arr) => s.size === arr.length && arr.every((x) => s.has(x));
const setSub = (s, arr) => [...s].every((x) => arr.includes(x));
const setAnd = (s, arr) => [...s].some((x) => arr.includes(x));
const pairKey = (a, b) => [a, b].map(pyRepr).sort().join(" ");
const bySeq = (steps) => [...list(steps)].sort((a, b) => Number(get(a, "seq", 0)) - Number(get(b, "seq", 0)));

function load(p) {
  if (!fs.existsSync(p)) return null;
  return JSON.parse(fs.readFileSync(p, "utf8"));
}

function byId(items) {
  const m = new Map();
  for (const x of list(items)) {
    if (isDict(x) && get(x, "id") !== null) m.set(x.id, x);
  }
  return m;
}

function esc(text) {
  return pyStr(text).replace(/\n/g, " ").replace(/[;#]/g, (m) => (m === ";" ? "#59;" : "#35;"));
}

class World {
  constructor(dddDir) {
    this.dir = dddDir;
    this.manifest = or(load(path.join(dddDir, "manifest.json")), {});
    this.und = or(load(path.join(dddDir, FOLDER.understand, "understand.json")), {});
    this.dis = or(load(path.join(dddDir, FOLDER.discover, "discover.json")), {});
    this.dec = or(load(path.join(dddDir, FOLDER.decompose, "decompose.json")), {});
    this.st = or(load(path.join(dddDir, FOLDER.strategize, "strategize.json")), {});
    this.connectPath = path.join(dddDir, FOLDER.connect, "connect.json");
    this.cn = load(this.connectPath);
    this.contexts = byId(get(this.dec, "bounded_contexts"));
    this.actors = byId(get(this.dis, "actors"));
    for (const a of list(get(this.und, "actors", []))) {
      if (!this.actors.has(get(a, "id"))) this.actors.set(get(a, "id"), a);
    }
    this.externals = byId(get(this.dis, "external_systems"));
    this.events = byId(get(this.dis, "events"));
    this.commands = byId(get(this.dis, "commands"));
    this.scenarios = byId(get(this.dis, "scenarios"));
    this.rels = byId(get(this.dec, "relationships"));
    this.ownerE = new Map();
    this.ownerC = new Map();
    for (const c of this.contexts.values()) {
      for (const e of list(get(c, "owns_events", []))) if (!this.ownerE.has(e)) this.ownerE.set(e, c.id);
      for (const k of list(get(c, "owns_commands", []))) if (!this.ownerC.has(k)) this.ownerC.set(k, c.id);
    }
    this.messages = byId(get(dictOr(this.cn), "messages"));
    this.parties = byId(get(dictOr(this.cn), "parties"));
  }

  kindOf(pid) {
    if (this.contexts.has(pid)) return "context";
    if (this.actors.has(pid)) return "actor";
    if (this.externals.has(pid)) return "external";
    if (this.parties.has(pid)) return get(this.parties.get(pid), "kind") === "actor" ? "actor" : "external";
    return "unknown";
  }

  nameOf(pid) {
    for (const src of [this.contexts, this.actors, this.externals, this.parties]) {
      if (src.has(pid) && truthy(get(src.get(pid), "name"))) return src.get(pid).name;
    }
    return pid;
  }

  knownParty(pid) { return this.kindOf(pid) !== "unknown"; }

  hasUpstream() { return this.contexts.size > 0; }
}

function aliasMap(pids) {
  const used = new Map();
  const outMap = new Map();
  for (const pid of pids) {
    let base = pyStr(pid).replace(SAFE, "_") || "p";
    if (/^[0-9]/.test(base)) base = "p_" + base;
    if (RESERVED.has(base.toLowerCase())) base = base + "_";
    let cand = base;
    let n = 2;
    while (used.has(cand) && used.get(cand) !== pid) { cand = `${base}${n}`; n += 1; }
    used.set(cand, pid);
    outMap.set(pid, cand);
  }
  return outMap;
}

function arrowFor(step) {
  const kind = get(step, "kind");
  const sync = truthy(get(step, "sync"));
  if (kind === "response") return sync ? "-->>" : "--)";
  if (kind === "event") return sync ? "->>" : "-)";
  return sync ? "->>" : "-)";
}

const stepParties = (s) => [get(s, "from"), get(s, "to")];
const participantOrder = (steps) => [...new Set(steps.flatMap(stepParties).filter((p) => p !== null))];
const partyKeyword = (world, p) => (world.kindOf(p) === "actor" ? "actor" : "participant");
const partyName = (world, p) => (world.kindOf(p) === "external" ? pyStr(world.nameOf(p)) + " (external)" : world.nameOf(p));
const participantLine = (world, al) => (p) => `  ${partyKeyword(world, p)} ${al.get(p)} as ${esc(partyName(world, p))}`;

const openOf = (when) => (truthy(when) ? when : null);
const stepLabel = (s) => `${pyStr(get(s, "message"))} (${pyStr(get(s, "kind"))} via ${pyStr(or(get(s, "via"), "?"))})`;
const messageLine = (c) => `${c.ind}${c.al.get(get(c.s, "from"))}${arrowFor(c.s)}${c.al.get(get(c.s, "to"))}: ${esc(stepLabel(c.s))}`;
const noteLine = (c) => `${c.ind}Note over ${c.al.get(get(c.s, "from"))},${c.al.get(get(c.s, "to"))}: ${esc(c.s.note)}`;

const STEP_LINES = [
  { when: (c) => truthy(c.prev) && c.when !== c.prev, line: () => "  end" },
  { when: (c) => truthy(c.when) && c.when !== c.prev, line: (c) => `  opt ${esc(c.when)}` },
  { when: () => true, line: messageLine },
  { when: (c) => truthy(get(c.s, "note")), line: noteLine },
];

function mermaidStep(al, steps, s, i) {
  const when = get(s, "when");
  return { al, s, when, prev: openOf(get(steps[i - 1], "when")), ind: truthy(when) ? "    " : "  " };
}

const stepLines = (c) => STEP_LINES.filter((r) => r.when(c)).map((r) => r.line(c));
const closingEnd = (steps) => (truthy(get(steps.at(-1), "when")) ? ["  end"] : []);

export function renderMermaid(flow, world) {
  const steps = bySeq(get(flow, "steps", []));
  const order = participantOrder(steps);
  const al = aliasMap(order);
  return [
    "sequenceDiagram",
    "  autonumber",
    ...order.map(participantLine(world, al)),
    ...steps.flatMap((s, i) => stepLines(mermaidStep(al, steps, s, i))),
    ...closingEnd(steps),
  ].join("\n");
}

const j = (items, sep = ", ") => list(items).map(pyStr).join(sep) || "-";

function plainWordsBlock(doc) {
  const pw = get(dictOr(doc), "plain_words");
  if (!isDict(pw)) return [];
  const [what, decided, assumed, riskiest] = ["what", "decided", "assumed", "riskiest"].map((k) => pyStr(or(get(pw, k), "")).trim());
  if (!(what || decided || assumed || riskiest)) return [];
  const block = ["## In plain words", ""];
  if (what) block.push(what, "");
  for (const [label, value] of [["Decided", decided], ["Assumed", assumed], ["Riskiest", riskiest]]) {
    if (value) block.push(`**${label}:** ${value}`, "");
  }
  return [...block, "---", ""];
}

const linesIf = (cond, make) => (cond ? make() : []);
const suffix = (cond, make) => (cond ? make() : "");
const keyedTexts = (table, item) => table.filter((n) => truthy(get(item, n.key))).map((n) => n.text(item));

function titleLines(world) {
  const m = world.manifest;
  return [`# Message flows — ${pyStr(or(get(m, "title"), or(get(m, "project"), "project")))}`, ""];
}

const introLines = ({ cn }) => [
  `_Step 5 of the DDD chain (connect) · produced ${pyStr(get(cn, "produced_at"))} · mode ${pyStr(get(cn, "mode"))} · depth ${pyStr(get(cn, "depth"))} · ` +
  `inputs: ${j(get(cn, "inputs"))}_`, "",
  "Rendered from `connect.json` by `ddd connect render`. The JSON is the chain " +
  "(contract §7): edit it and re-render rather than editing tables here.", "",
];

const scaleLine = (scale) => `**Scale target:** ${pyStr(get(scale, "deployables_min"))}–${pyStr(get(scale, "deployables_max"))} deployables, ` +
  `${pyStr(get(scale, "teams"))} team(s)${suffix(truthy(get(scale, "notes")), () => " — " + pyStr(scale.notes))}. ` +
  "Mechanisms below assume the distances recorded per relationship; `ddd-organise` confirms or flips them.";

function scaleLines(world) {
  const scale = or(get(world.manifest, "scale_target"), {});
  return linesIf(truthy(scale), () => [scaleLine(scale), ""]);
}

const READ_GUIDE = ["## How to read the diagrams", "",
  "| Arrow | Meaning |", "|---|---|",
  "| `->>` solid, filled head | synchronous command or query — the sender waits for the answer |",
  "| `-)` solid, open head | asynchronous message — an event published (or a command queued); sender continues |",
  "| `-->>` dotted | response to a query or command |",
  "| `opt …` | steps that only happen under that condition |", "",
  "Labels read `message-id (kind via mechanism)`. `via in-process` means both parties live in the same deployable " +
  "(in-memory event or direct call); `message-bus` means an outbox-published event; `http`/`grpc` a network call.", ""];

const partyLine = (p) => `- \`${pyStr(get(p, "id"))}\` ${pyStr(get(p, "name"))} (${pyStr(get(p, "kind"))})` +
  suffix(truthy(get(p, "description")), () => ` — ${pyStr(p.description)}`);

const partyBlock = (cn) => [
  "## Parties declared in this step (discover never named them — ddd-discover should adopt them)", "",
  ...list(cn.parties).map(partyLine), "",
];

const partyLines = ({ cn }) => linesIf(truthy(get(cn, "parties")), () => partyBlock(cn));

function scenarioText(world, f) {
  const sc = get(f, "scenario");
  return truthy(sc) ? ` (scenario ${pyStr(sc)}: ${pyStr(get(dictOr(world.scenarios.get(sc)), "name", ""))})` : " (no discover scenario — derived flow)";
}

const flowHeader = (world, f) => [
  `### ${pyStr(get(f, "id"))} — ${pyStr(get(f, "name"))}${scenarioText(world, f)}`, "",
  ...linesIf(truthy(get(f, "summary")), () => [pyStr(f.summary), ""]),
  ...linesIf(truthy(get(f, "policies")), () => [`Policies realised: ${j(f.policies)}`, ""]),
];

const flowDiagram = (world, f) => ["```mermaid", pyStr(or(get(f, "mermaid"), null) ?? renderMermaid(f, world)), "```", ""];

const stepRow = (s) => `| ${pyStr(get(s, "seq"))} | ${pyStr(get(s, "from"))} | ${pyStr(get(s, "to"))} | \`${pyStr(get(s, "message"))}\` | ` +
  `${pyStr(get(s, "kind"))} | ${truthy(get(s, "sync")) ? "yes" : "no"} | ${pyStr(get(s, "via"))} |`;

const flowTable = (f) => [
  "| # | From | To | Message | Kind | Sync | Via |", "|---|---|---|---|---|---|---|",
  ...bySeq(get(f, "steps", [])).map(stepRow), "",
];

const flowFooter = (f) => [
  ...linesIf(truthy(get(f, "failure_paths")), () => ["Failure paths:", ...list(f.failure_paths).map((fp) => `- ${pyStr(fp)}`), ""]),
  ...linesIf(truthy(get(f, "notes")), () => [pyStr(f.notes), ""]),
];

const flowLines = (world) => (f) => [...flowHeader(world, f), ...flowDiagram(world, f), ...flowTable(f), ...flowFooter(f)];
const flowSection = (world) => ["## Flows", "", ...list(get(world.cn, "flows", [])).flatMap(flowLines(world))];

const MESSAGE_NOTES = [
  { key: "version", text: (msg) => `v${pyStr(msg.version)}` },
  { key: "idempotency", text: (msg) => `idempotency: ${pyStr(msg.idempotency)}` },
  { key: "response_payload", text: (msg) => `response: ${j(msg.response_payload)}` },
];

const channelNote = (ch) => `also via ${pyStr(get(ch, "via"))} (${truthy(get(ch, "sync")) ? "sync" : "async"}, ${pyStr(get(ch, "delivery", "?"))})` +
  suffix(truthy(get(ch, "note")), () => `: ${pyStr(ch.note)}`);

const messageNotes = (msg) => [
  ...keyedTexts(MESSAGE_NOTES, msg),
  ...list(or(get(msg, "channels"), [])).map(channelNote),
  ...linesIf(truthy(get(msg, "description")), () => [pyStr(msg.description)]),
];

const messageRow = (msg) => `| \`${pyStr(get(msg, "id"))}\` | ${pyStr(get(msg, "kind"))} | ${pyStr(get(msg, "producer"))} | ${j(get(msg, "consumers"))} | ` +
  `${j(get(msg, "payload"))} | ${pyStr(get(msg, "delivery", "-"))} | ${pyStr(get(msg, "contract", "-"))} | ${messageNotes(msg).join("; ") || "-"} |`;

const catalogueLines = ({ cn }) => [
  "## Message catalogue", "",
  "| Message | Kind | Producer | Consumers | Payload | Delivery | Contract type | Notes |",
  "|---|---|---|---|---|---|---|---|",
  ...list(get(cn, "messages", [])).map(messageRow), "",
];

function integrationRow(world, ip) {
  const r = dictOr(world.rels.get(get(ip, "relationship")));
  return `| ${pyStr(get(ip, "relationship"))} | ${pyStr(get(r, "upstream", "?"))} → ${pyStr(get(r, "downstream", "?"))} | ${pyStr(get(r, "pattern", "?"))} | ` +
    `${pyStr(get(ip, "mechanism"))} | ${pyStr(get(ip, "assumed_distance", "-"))} | ${pyStr(get(ip, "rationale", ""))} |`;
}

const integrationLines = (world) => [
  "## Integration decisions (one per context-map relationship)", "",
  "| Relationship | Upstream → downstream | Pattern | Mechanism | Assumed distance | Rationale |",
  "|---|---|---|---|---|---|",
  ...list(get(world.cn, "integration_patterns", [])).map((ip) => integrationRow(world, ip)), "",
];

const bullet = (x) => `- ${pyStr(x)}`;

const sagaHeading = (sg) => `### ${pyStr(get(sg, "id"))} — ${pyStr(get(sg, "name"))} (${pyStr(get(sg, "style", "?"))}, owner: ${pyStr(get(sg, "owner", "?"))})`;

const sagaLines = (sg) => [
  sagaHeading(sg),
  ...linesIf(truthy(get(sg, "trigger")), () => [`Trigger: \`${pyStr(sg.trigger)}\``]),
  ...list(get(sg, "steps", [])).map(bullet),
  ...linesIf(truthy(get(sg, "compensations")), () => ["Compensations:", ...list(sg.compensations).map(bullet)]),
  ...linesIf(truthy(get(sg, "timeouts")), () => [`Timeouts: ${pyStr(sg.timeouts)}`]),
  "",
];

const sagaBlock = (cn) => ["## Long-running processes (sagas / process managers)", "", ...list(cn.sagas).flatMap(sagaLines)];
const sagaSection = ({ cn }) => linesIf(truthy(get(cn, "sagas")), () => sagaBlock(cn));

const CONCERN_EXTRAS = [
  { key: "smell", text: (c) => `smell: ${pyStr(c.smell)}` },
  { key: "flows", text: (c) => `flows: ${j(c.flows)}` },
  { key: "mitigation", text: (c) => `mitigation: ${pyStr(c.mitigation)}` },
  { key: "saga_candidate", text: () => "saga / process-manager candidate — design it at deep depth" },
];

function concernLine(c) {
  const extra = keyedTexts(CONCERN_EXTRAS, c);
  return `- **${pyStr(get(c, "id"))}** (${pyStr(get(c, "severity"))}) — ${pyStr(get(c, "text"))} — contexts: ${j(get(c, "contexts"))}` +
    suffix(extra.length > 0, () => ` — ${extra.join("; ")}`);
}

const concernSection = ({ cn }) => [
  "## Coupling concerns", "",
  ...linesIf(!truthy(get(cn, "coupling_concerns")), () => ["None recorded."]),
  ...list(get(cn, "coupling_concerns", [])).map(concernLine), "",
];

const deprecatedLine = (dp) => `- \`${pyStr(get(dp, "id"))}\` (${pyStr(get(dp, "collection", "?"))}) — ${pyStr(get(dp, "reason", ""))}` +
  suffix(truthy(get(dp, "since")), () => ` — since ${pyStr(dp.since)}`);

const deprecatedBlock = (cn) => ["## Deprecated (removed on a re-run; ids are never reused)", "", ...list(cn.deprecated).map(deprecatedLine), ""];
const deprecatedSection = ({ cn }) => linesIf(truthy(get(cn, "deprecated")), () => deprecatedBlock(cn));

const assumptionLine = (a) => `- **${pyStr(get(a, "id"))}** (${pyStr(get(a, "confidence"))}) ${pyStr(get(a, "text"))}`;

const assumptionSection = ({ cn }) => [
  "## Assumptions", "",
  ...list(get(cn, "assumptions", [])).map(assumptionLine),
  ...linesIf(!truthy(get(cn, "assumptions")), () => ["None."]),
];

const questionLine = (q) => `- **${pyStr(get(q, "id"))}**${truthy(get(q, "blocking")) ? " (blocking)" : ""} ${pyStr(get(q, "text"))}` +
  suffix(truthy(get(q, "owner")), () => ` — owner: ${pyStr(q.owner)}`);

const questionSection = ({ cn }) => [
  "", "## Open questions", "",
  ...list(get(cn, "open_questions", [])).map(questionLine),
  ...linesIf(!truthy(get(cn, "open_questions")), () => ["None."]),
  "", "---", "Next step: `/ddd-organise` groups contexts into teams and deployables using the coupling concerns and sync chains above.", "",
];

const MD_SECTIONS = [
  introLines, scaleLines, () => READ_GUIDE, partyLines, flowSection, catalogueLines, integrationLines,
  sagaSection, concernSection, deprecatedSection, assumptionSection, questionSection,
];

export function renderMd(world) {
  return [...titleLines(world), ...plainWordsBlock(world.cn), ...MD_SECTIONS.flatMap((section) => section(world))].join("\n");
}

class Lint {
  constructor() { this.errors = []; this.warnings = []; this.info = []; }
  err(m) { this.errors.push(m); }
  warn(m) { this.warnings.push(m); }
  note(m) { this.info.push(m); }
}

function dependency(step) {
  const k = get(step, "kind");
  if (k === "event") return [get(step, "to"), get(step, "from")];
  if (k === "command" || k === "query") return [get(step, "from"), get(step, "to")];
  return null;
}

const reprList = (arr) => pyRepr(arr);

const isContext = (world, p) => world.kindOf(p) === "context";
const bothContexts = (world, a, b) => isContext(world, a) && isContext(world, b);
const isCommandOrQuery = (kind) => kind === "command" || kind === "query";
const isRequestStep = ([, s]) => get(s, "kind") !== "response";
const ownerOf = (map, key) => (map.has(key) ? map.get(key) : null);
const hasDuplicates = (ids) => ids.length !== new Set(ids.map(pyRepr)).size;
const samePair = (r, a, b) => pairKey(get(r, "upstream"), get(r, "downstream")) === pairKey(a, b);
const hasRelationship = (world, a, b) => [...world.rels.values()].some((r) => samePair(r, a, b));
const edgeKey = (a, b) => `${pyRepr(a)} ${pyRepr(b)}`;

const rule = (level, when, text) => ({ level, texts: (facts) => (when(facts) ? [text(facts)] : []) });
const toRule = ({ level, when, text }) => rule(level, when, text);

function applyRules(L, rules, facts) {
  rules.forEach((r) => r.texts(facts).forEach((text) => L[r.level](text)));
}

function pushTo(map, key, value) {
  const bucket = map.get(key) ?? [];
  map.set(key, bucket);
  bucket.push(value);
}

function addTo(map, key, value) {
  const bucket = map.get(key) ?? new Set();
  map.set(key, bucket);
  bucket.add(value);
}

const badFlowId = (fid) => !/^F\d+$/.test(pyStr(fid));
const badConcernId = (cid) => !/^CC\d+$/.test(pyStr(cid));

const ID_RULES = [
  rule("err", (c) => hasDuplicates(c.flowIds), () => "flows: duplicate ids"),
  { level: "warn", texts: (c) => c.flowIds.filter(badFlowId).map((fid) => `flows[${pyStr(fid)}]: id should look like F1, F2 …`) },
  rule("err", (c) => hasDuplicates(c.messageIds), () => "messages: duplicate ids"),
  { level: "warn", texts: (c) => c.concernIds.filter(badConcernId).map((cid) => `coupling_concerns[${pyStr(cid)}]: id should look like CC1, CC2 …`) },
];

function idFacts(cn, flows, msgs) {
  return {
    flowIds: flows.map((f) => get(f, "id")), messageIds: msgs.map((m) => get(m, "id")),
    concernIds: list(get(cn, "coupling_concerns", [])).map((c) => get(c, "id")),
  };
}

function stepFacts(world, fid, s, seen) {
  return {
    world, seen, fr: get(s, "from"), to: get(s, "to"), kind: get(s, "kind"), via: get(s, "via"),
    sync: truthy(get(s, "sync")), message: get(s, "message"), tag: `flows[${pyStr(fid)}].steps[${pyStr(get(s, "seq"))}]`,
  };
}

const unknownParty = (c, p) => c.world.hasUpstream() && !c.world.knownParty(p);
const unknownPartyText = (c, p) => `${c.tag}: '${pyStr(p)}' is not a bounded context, actor or external-system id`;
const hiddenIntegration = (c) => c.kind !== "response" && bothContexts(c.world, c.fr, c.to) && c.fr !== c.to &&
  c.world.rels.size > 0 && !hasRelationship(c.world, c.fr, c.to);

const STEP_RULES = [
  { level: "err", when: (c) => unknownParty(c, c.fr), text: (c) => unknownPartyText(c, c.fr) },
  { level: "err", when: (c) => unknownParty(c, c.to), text: (c) => unknownPartyText(c, c.to) },
  { level: "warn", when: (c) => c.fr === c.to, text: (c) => `${c.tag}: from == to ('${pyStr(c.fr)}') — internal step; flows show messages between parties` },
  {
    level: "warn", when: (c) => !c.world.messages.has(c.message),
    text: (c) => `${c.tag}: message '${pyStr(c.message)}' has no catalogue entry in messages[] (define/code build ports from the catalogue)`,
  },
  {
    level: "err", when: (c) => c.sync && c.via === "message-bus",
    text: (c) => `${c.tag}: sync=true via message-bus — a bus is not synchronous; use http/grpc/in-process or sync=false`,
  },
  {
    level: "warn", when: (c) => c.kind === "event" && c.sync,
    text: (c) => `${c.tag}: an event marked sync — events are one-way notifications; make it async or model a command/query`,
  },
  {
    level: "note", when: (c) => c.kind === "query" && !c.sync,
    text: (c) => `${c.tag}: async query — fine only if the answer is a replicated read model; otherwise make it sync`,
  },
  {
    level: "note", when: (c) => c.kind === "command" && !c.sync && c.via === "in-process",
    text: (c) => `${c.tag}: async in-process command = background job; make sure something persists it`,
  },
  {
    level: "err", when: (c) => c.via === "db" && bothContexts(c.world, c.fr, c.to),
    text: (c) => `${c.tag}: via db between two bounded contexts — never share a database between contexts (use events or an API)`,
  },
  {
    level: "warn", when: (c) => c.kind === "response" && !c.seen.has(c.message),
    text: (c) => `${c.tag}: response '${pyStr(c.message)}' has no preceding query/command with that id in this flow`,
  },
  {
    level: "warn", when: hiddenIntegration,
    text: (c) => `${c.tag}: message between '${pyStr(c.fr)}' and '${pyStr(c.to)}' but the context map has no relationship for that pair — hidden integration; add it in decompose or record a concern`,
  },
].map(toRule);

const requestsBefore = (steps, i) => new Set(steps.slice(0, i).filter((s) => get(s, "kind") !== "response").map((s) => get(s, "message")));

function lintSteps(L, world, fid, steps) {
  steps.forEach((s, i) => applyRules(L, STEP_RULES, stepFacts(world, fid, s, requestsBefore(steps, i))));
}

const isSyncRequest = (s) => isCommandOrQuery(get(s, "kind")) && truthy(get(s, "sync"));
const extendsChain = (chain, s) => chain.length > 0 && get(chain[chain.length - 1], "to") === get(s, "from");
const syncChainAfter = (chain, s) => (extendsChain(chain, s) ? [...chain, s] : [s]);
const otherChainAfter = (chain, s) => (get(s, "kind") === "response" ? chain : []);
const nextChain = (chain, s) => (isSyncRequest(s) ? syncChainAfter(chain, s) : otherChainAfter(chain, s));

function chainStep(acc, s) {
  const chain = nextChain(acc.chain, s);
  return { chain, best: chain.length > acc.best.length ? chain : acc.best };
}

const longestSyncChain = (steps) => steps.reduce(chainStep, { chain: [], best: [] }).best;

const contextsTouched = (world, steps) => new Set(steps.flatMap((s) => [get(s, "from"), get(s, "to")]).filter((p) => isContext(world, p)));
const isContiguous = (seqs) => seqs.every((v, i) => typeof v === "number" && v === i + 1);
const chainPath = (best) => [get(best[0], "from"), ...best.map((s) => get(s, "to"))].map(pyStr).join(" → ");

function flowFacts(world, f) {
  const steps = bySeq(get(f, "steps", []));
  return {
    world, f, steps, tag: `flows[${pyStr(get(f, "id"))}]`, seqs: steps.map((s) => get(s, "seq")),
    messages: steps.filter((s) => get(s, "kind") !== "response").length, contexts: contextsTouched(world, steps),
    best: longestSyncChain(steps),
  };
}

const unknownScenario = (c) => truthy(get(c.f, "scenario")) && c.world.scenarios.size > 0 && !c.world.scenarios.has(c.f.scenario);

const FLOW_RULES = [
  {
    level: "err", when: (c) => !isContiguous(c.seqs),
    text: (c) => `${c.tag}: seq must be contiguous 1..${c.steps.length} (got ${reprList(c.seqs)}) — autonumber relies on it`,
  },
  {
    level: "warn", when: unknownScenario,
    text: (c) => `${c.tag}.scenario '${pyStr(c.f.scenario)}' is not a discover scenario id (use null for derived flows)`,
  },
  {
    level: "warn", when: (c) => c.messages > 9,
    text: (c) => `${c.tag}: ${c.messages} messages — ddd-crew advises 5–9 per diagram; split the scenario or collapse chatty round trips`,
  },
  {
    level: "warn", when: (c) => c.contexts.size > 5,
    text: (c) => `${c.tag}: touches ${c.contexts.size} contexts — chatty; is a boundary wrong or is this two scenarios?`,
  },
].map(toRule);

const CHAIN_RULES = [
  rule("warn", (c) => c.best.length >= 3,
    (c) => `${c.tag}: synchronous chain of ${c.best.length} hops (${chainPath(c.best)}) — the first caller waits on every hop; break it with an event or a read model`),
];

function lintFlowSteps(L, world, facts) {
  applyRules(L, FLOW_RULES, facts);
  lintSteps(L, world, get(facts.f, "id"), facts.steps);
  applyRules(L, CHAIN_RULES, facts);
}

const reportEmptyFlow = (L, world, facts) => L.err(`${facts.tag}: no steps`);

function lintFlow(L, world, f) {
  const facts = flowFacts(world, f);
  const check = facts.steps.length ? lintFlowSteps : reportEmptyFlow;
  check(L, world, facts);
}

const flowSteps = (flows) => flows.flatMap((f) => bySeq(get(f, "steps", [])).map((s) => [get(f, "id"), s]));

function syncUses(allSteps) {
  const uses = new Map();
  allSteps.forEach(([, s]) => addTo(uses, get(s, "message"), truthy(get(s, "sync"))));
  return uses;
}

const contextStep = (world) => ([, s]) => bothContexts(world, get(s, "from"), get(s, "to"));

function pairSteps(world, allSteps) {
  const pairs = new Map();
  allSteps.filter(isRequestStep).filter(contextStep(world)).forEach(([, s]) => pushTo(pairs, pairKey(get(s, "from"), get(s, "to")), s));
  return pairs;
}

function contextDependency(world, s) {
  const d = dependency(s);
  return d && bothContexts(world, d[0], d[1]) && d[0] !== d[1] ? d : null;
}

function edgesOf(world, [fid, s]) {
  const d = contextDependency(world, s);
  return d ? [{ a: d[0], b: d[1], fid, kind: get(s, "kind") }] : [];
}

function addEdge(edges, dep) {
  const k = edgeKey(dep.a, dep.b);
  const edge = edges.get(k) ?? { a: dep.a, b: dep.b, flows: new Set(), kinds: new Set() };
  edges.set(k, edge);
  edge.flows.add(dep.fid);
  edge.kinds.add(dep.kind);
}

function dependencyEdges(world, allSteps) {
  const edges = new Map();
  allSteps.filter(isRequestStep).flatMap((step) => edgesOf(world, step)).forEach((dep) => addEdge(edges, dep));
  return edges;
}

function messageFacts(world, m, discIds, uses) {
  const mid = get(m, "id");
  const channels = list(or(get(m, "channels"), []));
  return {
    world, m, mid, discIds, kind: get(m, "kind"), tag: `messages[${pyStr(mid)}]`, delivery: get(m, "delivery"), channels,
    deliveries: new Set([get(m, "delivery"), ...channels.map((ch) => get(ch, "delivery"))]), used: uses.get(mid),
  };
}

const PRODUCER_RULES = [
  {
    level: "err", when: (c) => c.world.hasUpstream() && !c.world.knownParty(get(c.m, "producer")),
    text: (c) => `${c.tag}.producer '${pyStr(get(c.m, "producer"))}' unknown`,
  },
].map(toRule);

const unknownConsumers = (c) => (c.world.hasUpstream() ? list(get(c.m, "consumers", [])).filter((x) => !c.world.knownParty(x)) : []);
const CONSUMER_RULE = { level: "err", texts: (c) => unknownConsumers(c).map((x) => `${c.tag}.consumers '${pyStr(x)}' unknown`) };

const CATALOGUE_RULES = [
  { level: "warn", when: (c) => !truthy(get(c.m, "consumers")), text: (c) => `${c.tag}: no consumers — who reacts to it? (drop it or name the consumer)` },
  {
    level: "warn", when: (c) => (c.kind === "command" || c.kind === "event") && c.discIds.size > 0 && !c.discIds.has(c.mid),
    text: (c) => `${c.tag}: ${pyStr(c.kind)} not in discover — reuse the discover id, or add it upstream and record an assumption`,
  },
  {
    level: "err", when: (c) => (c.kind === "query" || c.kind === "response") && c.discIds.has(c.mid),
    text: (c) => `${c.tag}: query id collides with a discover command/event id — queries get new kebab-case ids`,
  },
  { level: "warn", when: (c) => !truthy(c.delivery), text: (c) => `${c.tag}: delivery not set (sync | at-most-once | at-least-once | exactly-once)` },
  { level: "warn", when: (c) => c.kind === "event" && c.delivery === "sync", text: (c) => `${c.tag}: event with delivery=sync — events are asynchronous notifications` },
  {
    level: "note", when: (c) => c.delivery === "exactly-once",
    text: (c) => `${c.tag}: exactly-once is a platform+idempotency claim; at-least-once + idempotent consumer is the honest default`,
  },
  {
    level: "note", when: (c) => c.delivery === "at-least-once" && !truthy(get(c.m, "idempotency")),
    text: (c) => `${c.tag}: at-least-once without an \`idempotency\` note — say how consumers de-duplicate`,
  },
].map(toRule);

const CHANNEL_WARNINGS = [
  {
    level: "warn", when: (c) => !VIAS.has(get(c.ch, "via")),
    text: (c) => `${c.tag}.channels[${c.i}]: via '${pyStr(get(c.ch, "via"))}' is not one of ${reprList(sortedStr(VIAS))}`,
  },
  {
    level: "warn", when: (c) => !DELIVERIES.has(get(c.ch, "delivery")),
    text: (c) => `${c.tag}.channels[${c.i}]: delivery '${pyStr(get(c.ch, "delivery"))}' is not one of ${reprList(sortedStr(DELIVERIES))}`,
  },
].map(toRule);

const CHANNEL_ERRORS = [
  rule("err", (c) => truthy(get(c.ch, "sync")) && get(c.ch, "via") === "message-bus", (c) => `${c.tag}.channels[${c.i}]: sync=true via message-bus`),
];

const channelTexts = (rules, c) => c.channels.flatMap((ch, i) => rules.flatMap((r) => r.texts({ tag: c.tag, ch, i })));
const CHANNEL_RULES = [
  { level: "err", texts: (c) => channelTexts(CHANNEL_ERRORS, c) },
  { level: "warn", texts: (c) => channelTexts(CHANNEL_WARNINGS, c) },
];

const usedWithDelivery = (c) => Boolean(c.used && c.used.size && truthy(c.delivery));
const usedSyncWithoutSync = (c) => usedWithDelivery(c) && c.used.has(true) && !c.deliveries.has("sync") && isCommandOrQuery(c.kind);
const usedAsyncOnlySync = (c) => usedWithDelivery(c) && setEq(c.used, [false]) && setEq(c.deliveries, ["sync"]);
const foreignEvent = (c) => c.kind === "event" && c.world.contexts.has(get(c.m, "producer")) && truthy(c.world.ownerE.get(c.mid)) &&
  c.world.ownerE.get(c.mid) !== get(c.m, "producer");

const USAGE_RULES = [
  {
    level: "warn", when: usedSyncWithoutSync,
    text: (c) => `${c.tag}: used synchronously in a flow but delivery is '${pyStr(c.m.delivery)}' (a second channel goes in channels[])`,
  },
  { level: "warn", when: usedAsyncOnlySync, text: (c) => `${c.tag}: only used asynchronously but delivery is 'sync'` },
  {
    level: "note", when: (c) => pyLen(or(get(c.m, "payload"), [])) > 8,
    text: (c) => `${c.tag}: payload has ${pyLen(c.m.payload)} fields — data-hungry? publish what consumers need, not the whole aggregate`,
  },
  {
    level: "warn", when: foreignEvent,
    text: (c) => `${c.tag}: producer '${pyStr(get(c.m, "producer"))}' but decompose says '${pyStr(c.world.ownerE.get(c.mid))}' owns this event`,
  },
].map(toRule);

const MESSAGE_RULES = [...PRODUCER_RULES, CONSUMER_RULE, ...CATALOGUE_RULES, ...CHANNEL_RULES, ...USAGE_RULES];

function lintMessages(L, world, msgs, uses) {
  const discIds = new Set([...world.events.keys(), ...world.commands.keys()]);
  msgs.forEach((m) => applyRules(L, MESSAGE_RULES, messageFacts(world, m, discIds, uses)));
}

const eventsOnly = (edge) => setSub(edge.kinds, ["event"]);
const pairPatterns = (world, a, b) => new Set([...world.rels.values()].filter((r) => samePair(r, a, b)).map((r) => get(r, "pattern")));

const backKey = (edge) => edgeKey(edge.b, edge.a);
const opensCycle = (edges, keys, k) => edges.has(backKey(edges.get(k))) && keys.indexOf(k) < keys.indexOf(backKey(edges.get(k)));

function cycleFacts(world, edges, edge) {
  const back = edges.get(backKey(edge));
  const fids = reprList(sortedStr(new Set([...edge.flows, ...back.flows])));
  return {
    pat: pairPatterns(world, edge.a, edge.b), events: eventsOnly(edge) && eventsOnly(back),
    pair: `'${pyStr(edge.a)}' and '${pyStr(edge.b)}' (flows ${fids})`,
  };
}

const saidPatterns = (pat) => (pat.size ? reprList(sortedStr(pat)) : "no relationship");
const unpartnered = (c) => !c.pat.has("partnership");

const CYCLE_RULES = [
  rule("note", (c) => unpartnered(c) && c.events,
    (c) => `mutual event subscription between ${c.pair} — fine as an async request/reply of outcomes; check neither side needs the other's model`),
  rule("warn", (c) => unpartnered(c) && !c.events,
    (c) => `bidirectional dependency between ${c.pair} — commands/queries both ways; the context map says ${saidPatterns(c.pat)}; break the cycle (events one way) or declare a partnership`),
];

function lintCycles(L, world, edges) {
  const keys = [...edges.keys()];
  const opening = keys.filter((k) => opensCycle(edges, keys, k));
  opening.forEach((k) => applyRules(L, CYCLE_RULES, cycleFacts(world, edges, edges.get(k))));
}

const relationshipSteps = (r, pairs) => (r ? pairs.get(pairKey(get(r, "upstream"), get(r, "downstream"))) || [] : []);

function patternFacts(world, ip, pairs) {
  const rid = get(ip, "relationship");
  const r = ownerOf(world.rels, rid);
  const steps = relationshipSteps(r, pairs);
  return {
    rid, r, known: !(world.rels.size && !r), steps, tag: `integration_patterns[${pyStr(rid)}]`, mech: get(ip, "mechanism"),
    ad: get(ip, "assumed_distance"), vias: new Set(steps.map((s) => get(s, "via"))), syncs: new Set(steps.map((s) => truthy(get(s, "sync")))),
  };
}

const related = (c) => c.r !== null;
const notSeparateWays = (c) => get(c.r, "pattern") !== "separate-ways";
const hasSteps = (c) => c.steps.length > 0;
const VALID_DISTANCES = new Set([null, "same-deployable", "separate-deployable"]);
const inProcessApi = (c) => (c.mech === "async-events" || c.mech === "sync-api") && c.ad === "same-deployable" && c.vias.size > 0 && setSub(c.vias, ["in-process"]);

const PATTERN_RULES = [
  { level: "err", when: (c) => !c.known, text: (c) => `${c.tag}: unknown decompose relationship` },
  { level: "err", when: (c) => c.known && c.mech === "shared-db", text: (c) => `${c.tag}: shared-db — never share a database between bounded contexts` },
  {
    level: "note", when: (c) => related(c) && !hasSteps(c) && notSeparateWays(c),
    text: (c) => `${c.tag}: no message between ${pyStr(get(c.r, "upstream"))} and ${pyStr(get(c.r, "downstream"))} in any flow — add a flow or say why in rationale`,
  },
  {
    level: "warn", when: (c) => hasSteps(c) && c.mech === "in-process-call" && setAnd(c.vias, ["http", "grpc", "message-bus"]),
    text: (c) => `${c.tag}: mechanism in-process-call but flow steps use ${reprList(sortedStr(c.vias))}`,
  },
  {
    level: "warn", when: (c) => hasSteps(c) && c.mech === "async-events" && setEq(c.syncs, [true]),
    text: (c) => `${c.tag}: mechanism async-events but every step between these contexts is synchronous`,
  },
  {
    level: "warn", when: (c) => hasSteps(c) && c.mech === "sync-api" && !c.syncs.has(true),
    text: (c) => `${c.tag}: mechanism sync-api but no synchronous step between these contexts`,
  },
  { level: "note", when: (c) => hasSteps(c) && c.mech === "batch" && notSeparateWays(c), text: (c) => `${c.tag}: batch with runtime messages in flows — intended?` },
  { level: "warn", when: (c) => related(c) && !VALID_DISTANCES.has(c.ad), text: (c) => `${c.tag}: assumed_distance should be same-deployable | separate-deployable` },
  {
    level: "err", when: (c) => related(c) && c.mech === "in-process-call" && c.ad === "separate-deployable",
    text: (c) => `${c.tag}: in-process-call across separate deployables is impossible`,
  },
  {
    level: "note", when: (c) => related(c) && inProcessApi(c),
    text: (c) => `${c.tag}: ${pyStr(c.mech)} inside one deployable — fine if it is an in-memory bus / internal API; say so`,
  },
].map(toRule);

function lintIntegration(L, world, ips, pairs) {
  const facts = ips.map((ip) => patternFacts(world, ip, pairs));
  facts.forEach((c) => applyRules(L, PATTERN_RULES, c));
  const covered = new Set(facts.filter((c) => c.known).map((c) => c.rid));
  [...world.rels.keys()].filter((rid) => !covered.has(rid)).forEach((rid) => L.warn(`relationship '${pyStr(rid)}' has no integration pattern decided`));
}

const carriesPolicy = (s, p, t) => get(s, "message") === get(p, "when") || get(s, "message") === t;
const realises = (s, c) => carriesPolicy(s, c.p, c.t) && get(s, "from") === c.wo && get(s, "to") === c.to && get(s, "kind") !== "response";
const crossesContexts = (c) => truthy(c.wo) && truthy(c.to) && c.wo !== c.to;
const policyTargets = (world, p) => list(get(p, "then", [])).map((t) => ({ p, t, wo: ownerOf(world.ownerE, get(p, "when")), to: ownerOf(world.ownerC, t) }));
const policyText = (c) => `policy '${pyStr(get(c.p, "id"))}' (whenever ${pyStr(get(c.p, "when"))} @${pyStr(c.wo)} → ${pyStr(c.t)} @${pyStr(c.to)}) is not realised in any flow — it is an integration point by definition`;

function lintPolicies(L, world, allSteps) {
  const targets = list(get(world.dis, "policies", [])).flatMap((p) => policyTargets(world, p));
  const unrealised = targets.filter((c) => crossesContexts(c) && !allSteps.some(([, s]) => realises(s, c)));
  unrealised.forEach((c) => L.warn(policyText(c)));
}

const isUpstreamId = (world, pid) => world.contexts.has(pid) || world.actors.has(pid) || world.externals.has(pid);
const validPartyKind = (p) => get(p, "kind") === "actor" || get(p, "kind") === "external-system";

const PARTY_RULES = [
  rule("err", (c) => !validPartyKind(c.p), (c) => `parties[${pyStr(get(c.p, "id"))}]: kind must be actor | external-system`),
  rule("warn", (c) => isUpstreamId(c.world, get(c.p, "id")),
    (c) => `parties[${pyStr(get(c.p, "id"))}]: already an upstream id — drop the parties[] entry and use the upstream one`),
  rule("note", (c) => !isUpstreamId(c.world, get(c.p, "id")),
    (c) => `parties[${pyStr(get(c.p, "id"))}] (${pyStr(get(c.p, "kind"))}) declared here — ddd validate warns until ddd-discover adopts it (expected)`),
];

const unknownConcernContexts = (c) => list(get(c.concern, "contexts", [])).filter((x) => c.world.contexts.size && !c.world.contexts.has(x));
const concernTag = (c) => `coupling_concerns[${pyStr(get(c.concern, "id"))}]`;

const CONCERN_RULES = [
  {
    level: "err",
    texts: (c) => unknownConcernContexts(c).map((x) => `${concernTag(c)}.contexts '${pyStr(x)}' is not a bounded context id (name actors/external systems in the text instead)`),
  },
  rule("note", (c) => truthy(get(c.concern, "saga_candidate")) && c.depth === "deep",
    (c) => `${concernTag(c)}: saga_candidate at deep depth — design it in sagas[] and draw its failure path`),
];

const FLOW_RANGES = { light: [2, 3], standard: [4, 7], deep: [5, 9] };
const flowRange = (depth) => (has(FLOW_RANGES, depth) ? FLOW_RANGES[depth] : [4, 7]);

const COUNT_RULES = [
  rule("note", (c) => c.count < c.range[0],
    (c) => `${c.count} flow(s) for depth ${pyStr(c.depth)} — expected ${c.range[0]}–${c.range[1]}; fine only if the system has fewer boundary-crossing scenarios`),
  rule("note", (c) => c.count > c.range[1],
    (c) => `${c.count} flows for depth ${pyStr(c.depth)} — expected ${c.range[0]}–${c.range[1]}; keep the ones that cross boundaries`),
];

function lintBlocking(L, cn) {
  const blocking = list(get(cn, "open_questions", [])).filter((x) => truthy(get(x, "blocking")));
  blocking.forEach((q) => L.note(`blocking open question ${pyStr(get(q, "id"))} — mark the step 'draft', not 'done'`));
}

function lintFlows(L, world, flows) {
  flows.forEach((f) => lintFlow(L, world, f));
  const allSteps = flowSteps(flows);
  lintMessages(L, world, list(get(world.cn, "messages", [])), syncUses(allSteps));
  lintCycles(L, world, dependencyEdges(world, allSteps));
  lintIntegration(L, world, list(get(world.cn, "integration_patterns", [])), pairSteps(world, allSteps));
  lintPolicies(L, world, allSteps);
}

function lintDeclarations(L, world, depth) {
  const cn = world.cn;
  list(get(cn, "parties", [])).forEach((p) => applyRules(L, PARTY_RULES, { world, p }));
  list(get(cn, "coupling_concerns", [])).forEach((concern) => applyRules(L, CONCERN_RULES, { world, concern, depth }));
  applyRules(L, COUNT_RULES, { count: list(get(cn, "flows", [])).length, depth, range: flowRange(depth) });
  lintBlocking(L, cn);
}

export function lint(world) {
  const L = new Lint();
  const cn = world.cn;
  const flows = list(get(cn, "flows", []));
  applyRules(L, ID_RULES, idFacts(cn, flows, list(get(cn, "messages", []))));
  lintFlows(L, world, flows);
  lintDeclarations(L, world, or(get(cn, "depth"), get(world.manifest, "depth")));
  return L;
}

const USAGE = "usage: ddd connect render [-h] [--write-mermaid] [--write-md] [--check] [--quiet] [ddd_dir]\n";
const FLAGS = { "--write-mermaid": "writeMermaid", "--write-md": "writeMd", "--check": "check", "--quiet": "quiet" };

const isOption = (s, t) => !s.positional && t.startsWith("-") && t.length > 1;
const isHelp = (s, t) => isOption(s, t) && (t === "-h" || t === "--help");
const flagMatches = (t) => Object.keys(FLAGS).filter((f) => f === t || (t.length >= 3 && f.startsWith(t)));
const chosenFlag = (t, matches) => matches.find((f) => f === t) ?? (matches.length === 1 ? matches[0] : null);
const optionError = (t, matches) => (matches.length > 1 ? `ambiguous option: ${t} could match ${matches.join(", ")}` : `unrecognized arguments: ${t}`);

function option(s, t) {
  const matches = flagMatches(t);
  const flag = chosenFlag(t, matches);
  return flag === null ? { ...s, error: optionError(t, matches) } : { ...s, a: { ...s.a, [FLAGS[flag]]: true } };
}

const positional = (s, t) => (s.a.dddDir === null ? { ...s, a: { ...s.a, dddDir: t } } : { ...s, error: `unrecognized arguments: ${t}` });

const TOKEN_RULES = [
  { when: (s) => s.error !== undefined || s.help, step: (s) => s },
  { when: (s, t) => !s.positional && t === "--", step: (s) => ({ ...s, positional: true }) },
  { when: isHelp, step: (s) => ({ ...s, help: true }) },
  { when: isOption, step: option },
  { when: () => true, step: positional },
];

const nextState = (s, t) => TOKEN_RULES.find((r) => r.when(s, t)).step(s, t);
const startState = () => ({ a: { dddDir: null, writeMermaid: false, writeMd: false, check: false, quiet: false }, positional: false });

function usageError(message) {
  err(`${USAGE}ddd connect render: error: ${message}\n`);
  return 2;
}

function printHelp() {
  out(USAGE + "\n" + DOC);
  return 0;
}

function missingConnect(world) {
  err(`error: ${world.connectPath} not found — draft connect.json first\n`);
  return 2;
}

function writeMermaid(world) {
  fs.writeFileSync(world.connectPath, pyDumps(world.cn, { indent: 2, ensureAscii: false }) + "\n");
  out(`wrote flows[].mermaid for ${list(get(world.cn, "flows", [])).length} flow(s) → ${world.connectPath}\n`);
}

function writeMd(world, md) {
  const p = path.join(world.dir, FOLDER.connect, "message-flows.md");
  fs.mkdirSync(path.dirname(p), { recursive: true });
  fs.writeFileSync(p, md);
  out(`wrote ${p}\n`);
}

function reportLint(world) {
  const r = lint(world);
  [["ERROR", r.errors], ["WARN ", r.warnings], ["info ", r.info]].forEach(([label, rows]) => rows.forEach((m) => out(`  ${label} ${m}\n`)));
  out(`RESULT: ${r.errors.length ? "FAIL" : "OK"} — ${r.errors.length} error(s), ${r.warnings.length} warning(s), ${r.info.length} note(s)\n`);
  return r.errors.length ? 1 : 0;
}

const setMermaid = (world) => (f) => { f.mermaid = renderMermaid(f, world); };
const printsMd = (a) => !(a.writeMermaid || a.writeMd || a.check);

const STAGES = [
  { when: (a) => a.writeMermaid, run: (s) => writeMermaid(s.world) },
  { when: () => true, run: (s) => { s.md = renderMd(s.world); } },
  { when: (a) => a.writeMd, run: (s) => writeMd(s.world, s.md) },
  { when: (a) => a.check, run: (s) => { s.rc = reportLint(s.world); } },
  { when: printsMd, run: (s) => out(s.md + "\n") },
];

function renderWorld(a, world) {
  list(get(world.cn, "flows", [])).forEach(setMermaid(world));
  const s = { world, md: "", rc: 0 };
  STAGES.filter((stage) => stage.when(a)).forEach((stage) => stage.run(s));
  return s.rc;
}

function render(a) {
  const world = new World(path.resolve(a.dddDir ?? "ddd"));
  return world.cn === null ? missingConnect(world) : renderWorld(a, world);
}

const OUTCOMES = [
  { when: (s) => s.error !== undefined, run: (s) => usageError(s.error) },
  { when: (s) => s.help, run: printHelp },
  { when: () => true, run: (s) => render(s.a) },
];

export function main(argv) {
  const s = argv.reduce(nextState, startState());
  return OUTCOMES.find((o) => o.when(s)).run(s);
}

export default main;
