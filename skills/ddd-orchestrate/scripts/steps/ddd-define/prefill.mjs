import fs from "node:fs";
import path from "node:path";
import { ExitError, now } from "../../lib/manifest.mjs";

export const STEP_FILES = [
  ["understand", "01-understand/understand.json"],
  ["discover", "02-discover/discover.json"],
  ["decompose", "03-decompose/decompose.json"],
  ["strategize", "04-strategize/strategize.json"],
  ["connect", "05-connect/connect.json"],
  ["organise", "06-organise/organise.json"],
  ["define", "08-define/define.json"],
];
const DOMAIN_RANK = { core: 3, supporting: 2, generic: 1 };
const EVOLUTION_RANK = { genesis: 0, custom: 1, product: 2, commodity: 3 };
export const PATTERNS = new Set(["partnership", "shared-kernel", "customer-supplier", "conformist", "anticorruption-layer",
  "open-host-service", "published-language", "separate-ways", "big-ball-of-mud"]);
export const JUDGEMENT_KEYS = ["purpose", "domain_roles", "domain_roles_rationale", "business_decisions",
  "assumptions", "verification_metrics", "open_questions", "model_traits", "read_models"];
export const TODO = "TODO";
const MECHANISM_VIA = { "in-process-call": ["in-process", true], "sync-api": ["http", true], "async-events": ["message-bus", false],
  "shared-db": ["db", false], batch: ["file", false] };
const CARRY_CAP = 15;
const WRAP = 110;
const DASHES = "‐‑‒–—―−";
const C4_ELEMENTS = new Set(["Person", "Person_Ext", "System", "System_Ext", "SystemDb", "SystemQueue", "SystemDb_Ext", "SystemQueue_Ext",
  "Container", "Container_Ext", "ContainerDb", "ContainerQueue", "Component"]);
const C4_BOUNDARIES = new Set(["Boundary", "Enterprise_Boundary", "System_Boundary", "Container_Boundary"]);
const C4_RELS = new Set(["Rel", "BiRel", "Rel_U", "Rel_D", "Rel_L", "Rel_R", "Rel_Up", "Rel_Down", "Rel_Left", "Rel_Right", "Rel_Back"]);
const C4_OTHER = new Set(["UpdateLayoutConfig", "UpdateElementStyle", "UpdateRelStyle"]);

export function truthy(v) {
  if (v === null || v === undefined || v === false || v === 0 || v === "") return false;
  if (Array.isArray(v)) return v.length > 0;
  if (v instanceof Map || v instanceof Set) return v.size > 0;
  if (typeof v === "object") return Object.keys(v).length > 0;
  return true;
}

export function isDict(v) {
  return v !== null && typeof v === "object" && !Array.isArray(v);
}

export function get(o, k, d = null) {
  if (isDict(o) && Object.prototype.hasOwnProperty.call(o, k)) return o[k] === undefined ? null : o[k];
  return d;
}

export function or(...vals) {
  for (let i = 0; i < vals.length - 1; i++) if (truthy(vals[i])) return vals[i];
  return vals[vals.length - 1];
}

export function pystr(v) {
  if (v === null || v === undefined) return "None";
  if (v === true) return "True";
  if (v === false) return "False";
  if (typeof v === "string") return v;
  if (typeof v === "number") return Number.isInteger(v) ? String(v) : pyfloat(v);
  return pyrepr(v);
}

function pyfloat(v) {
  if (!Number.isFinite(v)) return v > 0 ? "inf" : v < 0 ? "-inf" : "nan";
  const s = String(v);
  return /[.e]/.test(s) ? s.replace("e+", "e+").replace(/e([+-])(\d)$/, "e$10$2") : s + ".0";
}

export function pyrepr(v) {
  if (v === null || v === undefined) return "None";
  if (v === true) return "True";
  if (v === false) return "False";
  if (typeof v === "number") return pystr(v);
  if (typeof v === "string") {
    const q = v.includes("'") && !v.includes('"') ? '"' : "'";
    let out = "";
    for (const ch of v) {
      const c = ch.codePointAt(0);
      if (ch === "\\") out += "\\\\";
      else if (ch === q) out += "\\" + q;
      else if (ch === "\n") out += "\\n";
      else if (ch === "\r") out += "\\r";
      else if (ch === "\t") out += "\\t";
      else if (c < 0x20 || c === 0x7f) out += "\\x" + c.toString(16).padStart(2, "0");
      else out += ch;
    }
    return q + out + q;
  }
  if (Array.isArray(v)) return "[" + v.map(pyrepr).join(", ") + "]";
  if (v instanceof Map) return "{" + [...v].map(([k, x]) => `${pyrepr(k)}: ${pyrepr(x)}`).join(", ") + "}";
  if (v instanceof Set) return v.size ? "{" + [...v].map(pyrepr).join(", ") + "}" : "set()";
  return "{" + Object.entries(v).map(([k, x]) => `${pyrepr(k)}: ${pyrepr(x)}`).join(", ") + "}";
}

// Python compares strings by code point; JS's default sort compares UTF-16 units.
export function pycmp(a, b) {
  const A = String(a), B = String(b);
  let i = 0, j = 0;
  while (i < A.length && j < B.length) {
    const x = A.codePointAt(i), y = B.codePointAt(j);
    if (x !== y) return x < y ? -1 : 1;
    i += x > 0xffff ? 2 : 1;
    j += y > 0xffff ? 2 : 1;
  }
  return (A.length - i) - (B.length - j) < 0 ? -1 : (A.length - i) - (B.length - j) > 0 ? 1 : 0;
}

export function sortedUnique(items) {
  return [...new Set(items)].sort(pycmp);
}

export function plen(s) {
  return [...String(s)].length;
}

export function pyslice(s, n) {
  return [...String(s)].slice(0, n).join("");
}

const PYSPACE = "\\t\\n\\v\\f\\r \\x1c-\\x1f\\x85\\u00a0\\u1680\\u2000-\\u200a\\u2028\\u2029\\u202f\\u205f\\u3000";
const RE_SPACE_RUN = new RegExp(`[${PYSPACE}]+`, "g");
const RE_SPLIT_WS = new RegExp(`([${PYSPACE}]+)`);
const RE_STRIP = new RegExp(`^[${PYSPACE}]+|[${PYSPACE}]+$`, "g");
const RE_RSTRIP = new RegExp(`[${PYSPACE}]+$`);
const RE_LSTRIP = new RegExp(`^[${PYSPACE}]+`);

export function pystrip(s) {
  return String(s).replace(RE_STRIP, "");
}
export function pyrstrip(s, chars) {
  if (chars === undefined) return String(s).replace(RE_RSTRIP, "");
  const set = new Set([...chars]);
  const a = [...String(s)];
  let end = a.length;
  while (end > 0 && set.has(a[end - 1])) end--;
  return a.slice(0, end).join("");
}
export function pylstrip(s) {
  return String(s).replace(RE_LSTRIP, "");
}
export function pystripChars(s, chars) {
  const set = new Set([...chars]);
  const a = [...String(s)];
  let start = 0, end = a.length;
  while (start < end && set.has(a[start])) start++;
  while (end > start && set.has(a[end - 1])) end--;
  return a.slice(start, end).join("");
}

export function splitlines(s) {
  if (s === "" || s === null || s === undefined) return [];
  const parts = String(s).split(/\r\n|[\n\r\v\f\x1c\x1d\x1e\x85\u2028\u2029]/);
  if (parts[parts.length - 1] === "") parts.pop();
  return parts;
}

function readText(file) {
  return fs.readFileSync(file, "utf8").replace(/\r\n?/g, "\n");
}

export function escapeRe(s) {
  return String(s).replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

// Python's `\w` is any Unicode letter, digit or underscore.
const W = "\\p{L}\\p{N}_";

export function fill(text, width, subsequentIndent) {
  let t = expandTabs(String(text));
  t = t.replace(/[\t\n\v\f\r]/g, " ");
  const chunks = t.split(RE_SPLIT_WS).filter((c) => c !== "").reverse();
  const lines = [];
  const isBlank = (c) => pystrip(c) === "";
  while (chunks.length) {
    const curLine = [];
    let curLen = 0;
    const indent = lines.length ? subsequentIndent : "";
    const w = width - plen(indent);
    if (isBlank(chunks[chunks.length - 1]) && lines.length) chunks.pop();
    while (chunks.length) {
      const l = plen(chunks[chunks.length - 1]);
      if (curLen + l <= w) { curLine.push(chunks.pop()); curLen += l; } else break;
    }
    if (chunks.length && plen(chunks[chunks.length - 1]) > w && !curLine.length) {
      curLine.push(chunks.pop());
    }
    if (curLine.length && isBlank(curLine[curLine.length - 1])) curLine.pop();
    if (curLine.length) lines.push(indent + curLine.join(""));
  }
  return lines.join("\n");
}

function expandTabs(s) {
  let out = "", col = 0;
  for (const ch of s) {
    if (ch === "\t") { const n = 8 - (col % 8); out += " ".repeat(n); col += n; }
    else if (ch === "\n" || ch === "\r") { out += ch; col = 0; }
    else { out += ch; col++; }
  }
  return out;
}

export function pyjoin(a, b) {
  return path.isAbsolute(b) ? b : path.join(a, b);
}

// f"{bytes / 1024:.1f}" is round-half-even on the exact quotient; done in integers so a
// tie (remainder exactly 512 of 1024) rounds the way Python does, not the way toFixed does.
export function kb1(bytes) {
  const q10 = bytes * 10;
  let n = Math.floor(q10 / 1024);
  const r = q10 - n * 1024;
  if (r > 512 || (r === 512 && n % 2 === 1)) n++;
  return `${Math.floor(n / 10)}.${n % 10}`;
}

function deepEqual(a, b) {
  if (a === b) return true;
  if (Array.isArray(a) && Array.isArray(b)) return a.length === b.length && a.every((x, i) => deepEqual(x, b[i]));
  if (isDict(a) && isDict(b)) {
    const ka = Object.keys(a), kb = Object.keys(b);
    return ka.length === kb.length && ka.every((k) => Object.prototype.hasOwnProperty.call(b, k) && deepEqual(a[k], b[k]));
  }
  return false;
}

export function isTodo(v) {
  const s = typeof v === "string" ? v : JSON.stringify(v === undefined ? null : v);
  return s.includes(TODO) || s.includes("[draft");
}

export function loadWorkspace(dddDirIn) {
  const dddDir = path.resolve(dddDirIn);
  if (!fs.existsSync(dddDir) || !fs.statSync(dddDir).isDirectory()) {
    throw new ExitError(`error: ${dddDir} does not exist`);
  }
  const ws = { ddd_dir: dddDir, manifest: {}, steps: {}, inputs: [], glossary_md: null };
  const mpath = path.join(dddDir, "manifest.json");
  if (fs.existsSync(mpath)) ws.manifest = JSON.parse(readText(mpath));
  const rel = or(pystripChars(or(get(ws.manifest, "ddd_dir"), path.basename(dddDir)), "/"), "ddd");
  ws.rel = rel;
  const suffix = path.sep + rel.split("/").join(path.sep);
  ws.project_root = dddDir.endsWith(suffix) ? dddDir.slice(0, dddDir.length - suffix.length) : path.dirname(dddDir);
  if (ws.project_root === "") ws.project_root = path.sep;
  for (const [step, fname] of STEP_FILES) {
    const p = path.join(dddDir, fname);
    if (fs.existsSync(p)) {
      ws.steps[step] = JSON.parse(readText(p));
      if (step !== "define") ws.inputs.push(`${rel}/${fname}`);
    }
  }
  if (truthy(ws.manifest)) ws.inputs.push(`${rel}/manifest.json`);
  const gpath = path.join(dddDir, "glossary.md");
  if (fs.existsSync(gpath)) {
    ws.glossary_md = readText(gpath);
    ws.inputs.push(`${rel}/glossary.md`);
  }
  return ws;
}

export function parseGlossary(text) {
  const sections = new Map();
  let current = null;
  for (const line of splitlines(text || "")) {
    let m = line.match(/^##\s+(.+?)\s*$/);
    if (m) {
      current = pystrip(m[1]);
      if (!sections.has(current)) sections.set(current, []);
      continue;
    }
    m = line.match(/^\*\*(.+?)\*\*\s*[—–-]+\s*(.*)$/);
    if (m && current !== null) {
      const term = pystrip(m[1]);
      let rest = pystrip(m[2]);
      let avoid = [];
      const am = rest.match(/_Avoid_:\s*(.*)$/);
      if (am) {
        avoid = am[1].split(",").map((a) => pystrip(a)).filter((a) => a);
        rest = pystrip(rest.slice(0, am.index));
      }
      sections.get(current).push({ term, definition: pyrstrip(rest, " ."), avoid });
    }
  }
  return sections;
}

export function byId(items, key = "id") {
  const out = new Map();
  for (const x of items || []) {
    if (isDict(x) && get(x, key) !== null) out.set(x[key], x);
  }
  return out;
}

export function alias(s) {
  const a = pystr(s).replace(/[^A-Za-z0-9_]/g, "_");
  return (!a || /^[0-9]/.test(a)) ? "x_" + a : a;
}

export function label(s) {
  s = pystr(or(s, ""));
  for (const d of DASHES) s = s.split(d).join("-");
  s = s.split('"').join("'").split("`").join("'").split("%%").join("%");
  s = s.replace(/[<>{}\x00-\x1f]/g, " ");
  return pystrip(s.replace(RE_SPACE_RUN, " "));
}

export function names(text, needles) {
  const t = or(text, "");
  for (let n of needles) {
    n = pystrip(or(n, ""));
    if (plen(n) < 2) continue;
    const stem = (n.toLowerCase().endsWith("s") && plen(n) > 3) ? [...n].slice(0, -1).join("") : n;
    if (new RegExp(`(?<![${W}-])${escapeRe(stem)}(?:e?s)?(?![${W}-])`, "iu").test(t)) return true;
  }
  return false;
}

export function termKey(term) {
  return pystrip(pystr(or(term, "")).replace(/\s*\([^\n]*\)\s*$/, "")).toLowerCase();
}

export function wrap(text, indent = "  ") {
  return fill(text, WRAP, indent);
}

export function partyIndex(ws) {
  const S = ws.steps;
  const idx = new Map();
  const uActors = byId(get(or(S.understand, {}), "actors"));
  for (const b of get(or(S.decompose, {}), "bounded_contexts", [])) idx.set(b.id, { name: or(get(b, "name"), b.id), kind: "context" });
  for (const a of get(or(S.discover, {}), "actors", [])) {
    const ua = or(uActors.get(or(get(a, "from_understand"), get(a, "id"))), {});
    idx.set(a.id, { name: or(get(a, "name"), a.id), kind: get(ua, "kind") === "system" ? "system-actor" : "actor" });
  }
  for (const a of uActors.values()) {
    if (!idx.has(a.id)) idx.set(a.id, { name: or(get(a, "name"), a.id), kind: get(a, "kind") === "system" ? "system-actor" : "actor" });
  }
  for (const e of get(or(S.discover, {}), "external_systems", [])) idx.set(e.id, { name: or(get(e, "name"), e.id), kind: "external" });
  for (const p of get(or(S.connect, {}), "parties", [])) {
    if (!idx.has(p.id)) idx.set(p.id, { name: or(get(p, "name"), p.id), kind: get(p, "kind") === "external-system" ? "external" : "actor" });
  }
  return idx;
}

function splitArgs(s) {
  const out = [];
  let cur = "", q = false;
  for (const ch of s) {
    if (ch === '"') q = !q;
    else if (ch === "," && !q) { out.push(pystrip(cur)); cur = ""; }
    else cur += ch;
  }
  out.push(pystrip(cur));
  return out;
}

const C4_LINE = /^([A-Za-z_]+)\s*\(([^\n]*)\)\s*\{?$/;
const C4_ALIAS = /^[A-Za-z_][A-Za-z0-9_]*$/;

function c4Statement(text, index) {
  return { i: index + 2, text };
}

function isC4Content(statement) {
  return !(statement.text.startsWith("title ") || statement.text === "}");
}

function c4Call(i, kw, raw) {
  return (raw.split('"').length - 1) % 2 ? { i, error: `line ${i}: unbalanced quotes in ${kw}(…)` } : { i, kw, args: splitArgs(raw), error: null };
}

function parseC4(statement) {
  const m = statement.text.match(C4_LINE);
  return m === null ? { i: statement.i, error: `line ${statement.i}: cannot parse '${pyslice(statement.text, 70)}'` } : c4Call(statement.i, m[1], m[2]);
}

function isC4Call(statement) {
  return statement.error === null;
}

function hasC4Error(statement) {
  return statement.error !== null;
}

function c4Error(statement) {
  return statement.error;
}

function isC4Element(call) {
  return C4_ELEMENTS.has(call.kw) || C4_BOUNDARIES.has(call.kw);
}

function isC4Rel(call) {
  return C4_RELS.has(call.kw);
}

function isUnknownC4(call) {
  return !isC4Rel(call) && !isC4Element(call) && !C4_OTHER.has(call.kw);
}

function c4Alias(call) {
  return call.args.length ? call.args[0] : "";
}

function isSystem(call) {
  return call.kw === "System";
}

function elementErrors(aliases, el, index) {
  const a = aliases[index];
  return [...(C4_ALIAS.test(a) ? [] : [`line ${el.i}: alias '${a}' must be alphanumeric/underscore`]),
    ...(aliases.indexOf(a) < index ? [`line ${el.i}: alias '${a}' declared twice`] : []),
    ...(el.args.length < 2 || !el.args[1] ? [`line ${el.i}: ${el.kw}(${a}) has an empty label`] : [])];
}

function isUndeclared(declared, end) {
  return !declared.has(end);
}

function endpointText(rel, end) {
  return `line ${rel.i}: ${rel.kw} endpoint '${end}' is not a declared element`;
}

function relErrors(declared, rel) {
  return [...(rel.args.length < 3 || !rel.args[2] ? [`line ${rel.i}: ${rel.kw}(${rel.args.slice(0, 2).join(", ")}) has no label`] : []),
    ...rel.args.slice(0, 2).filter(isUndeclared.bind(undefined, declared)).map(endpointText.bind(undefined, rel))];
}

function unknownC4Text(call) {
  return `line ${call.i}: unknown keyword '${call.kw}'`;
}

function c4Errors(statements, calls, elements) {
  const aliases = elements.map(c4Alias);
  return [...statements.filter(hasC4Error).map(c4Error), ...elements.flatMap(elementErrors.bind(undefined, aliases)),
    ...calls.filter(isC4Rel).flatMap(relErrors.bind(undefined, new Set(aliases))),
    ...(elements.some(isSystem) ? [] : ["no System(...) — the system in scope must be one box"])];
}

function c4Warnings(calls, elements) {
  const systems = elements.filter(isSystem).length;
  return [...calls.filter(isUnknownC4).map(unknownC4Text), ...(systems > 1 ? [`${systems} System(...) boxes — level 1 shows the whole product as one`] : [])];
}

function lintC4Body(lines) {
  const statements = lines.slice(1).map(c4Statement).filter(isC4Content).map(parseC4);
  const calls = statements.filter(isC4Call), elements = calls.filter(isC4Element);
  return [c4Errors(statements, calls, elements), c4Warnings(calls, elements)];
}

export function lintC4(block) {
  const lines = splitlines(pystr(or(block, ""))).map(pystrip).filter(Boolean);
  return lines.length && lines[0] === "C4Context" ? lintC4Body(lines) : [["must start with 'C4Context'"], []];
}

export function mergeC4(oldBlock, newBlock) {
  if (!truthy(oldBlock) || !pylstrip(pystr(oldBlock)).startsWith("C4Context")) return newBlock;
  const split = (block) => {
    const header = [], elements = [], rels = [];
    for (const line of splitlines(pystr(block))) {
      const s = pystrip(line);
      if (!s) continue;
      if (s.startsWith("C4Context") || s.startsWith("title")) header.push(line);
      else if (s.startsWith("Rel") || s.startsWith("BiRel")) rels.push(line);
      else elements.push(line);
    }
    return [header, elements, rels];
  };
  const sysAlias = (elements) => {
    for (const l of elements) {
      const m = l.match(/^\s*System\(\s*([A-Za-z0-9_]+)/);
      if (m) return m[1];
    }
    return null;
  };
  const [nh, ne, nr] = split(newBlock);
  let [oh, oe, orl] = split(oldBlock);
  const oldSys = sysAlias(oe), newSys = sysAlias(ne);
  if (oldSys && newSys && oldSys !== newSys) {
    oe = oe.filter((l) => !/^\s*System\(/.test(l));
    const re = new RegExp(`(?<![A-Za-z0-9_])${escapeRe(oldSys)}(?![A-Za-z0-9_])`, "g");
    orl = orl.map((l) => l.replace(re, newSys));
  }
  const key = (l) => l.split(",")[0].replace(RE_SPACE_RUN, "");
  const relKey = (l) => l.split(",").slice(0, 2).join(",").replace(RE_SPACE_RUN, "");
  const oeKeys = new Set(oe.map(key));
  const orlKeys = new Set(orl.map(relKey));
  const elements = [...oe, ...ne.filter((l) => !oeKeys.has(key(l)))];
  const rels = [...orl, ...nr.filter((l) => !orlKeys.has(relKey(l)))];
  return [...(nh.length ? nh : oh), ...elements, ...rels].join("\n");
}

const EMPTY = (v) => v === null || v === undefined || v === "" || (Array.isArray(v) && v.length === 0);
const same = (a, b) => (a ?? null) === (b ?? null);

const STEP_WARNINGS = [
  ["connect", "connect.json missing — inbound/outbound derived from discover only (record as an assumption)"],
  ["strategize", "strategize.json missing — strategic classification left as TODO"],
  ["organise", "organise.json missing — owning team / deployable unknown"],
];
const MESSAGE_KINDS = ["command", "event", "query", "response"];
const REQUEST_KINDS = ["command", "query"];
const EXTERNAL_KINDS = ["external", "system-actor"];
const CONNECT_SOURCE = [["source", "connect.messages"]];
const DISCOVER_SOURCE = [["source", "discover.commands"]];
const OVERRIDING_SOURCES = ["decompose.bounded_contexts.terms", "glossary.md context section"];
const OTHER_ROLE = [{ role: "other", why: "no heuristic matched — choose from references/domain-roles.md" }];

function idOf(item) {
  return item.id;
}

function isKnown(map, id) {
  return map.has(id);
}

function lookup(map, id) {
  return map.get(id);
}

function mapped(map, ids) {
  return ids.filter(isKnown.bind(undefined, map)).map(lookup.bind(undefined, map));
}

function fieldOf(key, item) {
  return get(item, key);
}

function truthyField(items, key) {
  return items.map(fieldOf.bind(undefined, key)).filter(truthy);
}

function ownerPair(owner, id) {
  return [id, owner];
}

function ownedPairs(key, context) {
  return get(context, key, []).map(ownerPair.bind(undefined, context.id));
}

function ownerIndex(contexts, key) {
  return new Map(contexts.flatMap(ownedPairs.bind(undefined, key)));
}

function deployablePairs(deployable) {
  return get(deployable, "contexts", []).map(ownerPair.bind(undefined, get(deployable, "id")));
}

function hasTerm(entry) {
  return truthy(get(entry, "term"));
}

function glossaryPair(entry) {
  return [get(entry, "term"), entry];
}

function hasRelationship(pattern) {
  return truthy(get(pattern, "relationship"));
}

function mechanismPair(pattern) {
  return [get(pattern, "relationship"), get(pattern, "mechanism")];
}

function bySubdomain(classification) {
  return [get(classification, "subdomain"), classification];
}

function stepOf(steps, name) {
  return or(steps[name], {});
}

function isMissingStep(steps, [name]) {
  return !truthy(steps[name]);
}

function warningText([, text]) {
  return text;
}

function decomposeIndex(dc) {
  const bcs = get(dc, "bounded_contexts", []);
  return { subs: byId(get(dc, "subdomains")), bcs, bcIds: bcs.map(idOf), rels: get(dc, "relationships", []),
    ownerE: ownerIndex(bcs, "owns_events"), ownerC: ownerIndex(bcs, "owns_commands") };
}

function discoverLists(di) {
  return { readModels: get(di, "read_models", []), hotspots: get(di, "hotspots", []), scenarios: get(di, "scenarios", []),
    glossary: get(di, "glossary", []), dGloss: new Map(get(di, "glossary", []).filter(hasTerm).map(glossaryPair)) };
}

function discoverIndex(di) {
  return { events: byId(get(di, "events")), commands: byId(get(di, "commands")), policies: byId(get(di, "policies")),
    aggs: byId(get(di, "aggregate_candidates")), actors: byId(get(di, "actors")), ext: byId(get(di, "external_systems")), ...discoverLists(di) };
}

function connectIndex(cn) {
  return { parties: byId(get(cn, "parties")), msgs: byId(get(cn, "messages")), messages: get(cn, "messages", []),
    flows: get(cn, "flows", []), concerns: get(cn, "coupling_concerns", []),
    mechByRel: new Map(get(cn, "integration_patterns", []).filter(hasRelationship).map(mechanismPair)) };
}

function organiseIndex(org) {
  const deps = get(org, "deployables", []);
  return { teams: get(org, "teams", []), deps, deployableOf: new Map(deps.flatMap(deployablePairs)), topology: get(org, "topology_style") };
}

function understandIndex(un) {
  return { actors: byId(get(un, "actors")), caps: byId(get(un, "capabilities")), goals: get(un, "goals", []),
    constraints: get(un, "constraints", []), impacts: get(un, "impacts", []), existing: get(un, "existing_systems", []),
    system: or(get(un, "system"), {}) };
}

function stepIndexes(steps) {
  return { dc: decomposeIndex(steps.decompose), di: discoverIndex(stepOf(steps, "discover")), cn: connectIndex(stepOf(steps, "connect")),
    cls: new Map(get(stepOf(steps, "strategize"), "classifications", []).map(bySubdomain)),
    org: organiseIndex(stepOf(steps, "organise")), un: understandIndex(stepOf(steps, "understand")) };
}

function workspaceIndex(ws) {
  if (!truthy(ws.steps.decompose)) throw new ExitError("error: 03-decompose/decompose.json missing — run ddd-decompose first (modes.md §0)");
  return {
    steps: ws.steps, manifest: ws.manifest, glossary: parseGlossary(ws.glossary_md),
    warnings: STEP_WARNINGS.filter(isMissingStep.bind(undefined, ws.steps)).map(warningText),
    ...stepIndexes(ws.steps),
  };
}

function understoodActor(ix, pid) {
  return ix.un.actors.get(or(get(or(ix.di.actors.get(pid), {}), "from_understand"), pid));
}

function partyTypeKind(party) {
  return get(party, "kind") === "external-system" ? "external" : "actor";
}

function actorKind(ix, pid) {
  const actor = or(understoodActor(ix, pid), ix.un.actors.get(pid), {});
  return get(actor, "kind") === "system" ? "system-actor" : "actor";
}

function isActor(ix, pid) {
  return ix.di.actors.has(pid) || ix.un.actors.has(pid);
}

function connectPartyKind(ix, pid) {
  return ix.cn.parties.has(pid) ? partyTypeKind(ix.cn.parties.get(pid)) : "unknown";
}

function actorOrPartyKind(ix, pid) {
  return isActor(ix, pid) ? actorKind(ix, pid) : connectPartyKind(ix, pid);
}

function partyKind(ix, pid) {
  return ix.dc.bcIds.includes(pid) ? "context" : ix.di.ext.has(pid) ? "external" : actorOrPartyKind(ix, pid);
}

function holds(pid, map) {
  return map.has(pid);
}

function isId(pid, item) {
  return item.id === pid;
}

function partyRecord(ix, pid) {
  const source = [ix.di.actors, ix.di.ext, ix.un.actors, ix.cn.parties].find(holds.bind(undefined, pid));
  return source === undefined ? ix.dc.bcs.find(isId.bind(undefined, pid)) : source.get(pid);
}

function partyName(ix, pid) {
  const record = partyRecord(ix, pid);
  return record === undefined ? pid : or(get(record, "name"), pid);
}

function connectKind(msgs, mid) {
  const kind = get(msgs.get(mid), "kind");
  return truthy(kind) ? kind : null;
}

function discoverKind(di, mid) {
  return di.events.has(mid) ? "event" : di.commands.has(mid) ? "command" : "query";
}

function msgKind(ix, mid, hint) {
  return MESSAGE_KINDS.includes(hint) ? hint : connectKind(ix.cn.msgs, mid) ?? discoverKind(ix.di, mid);
}

function msgName(di, mid) {
  return or(get(or(di.events.get(mid), di.commands.get(mid), {}), "name"), mid);
}

function msgPayload(ix, mid) {
  return or(get(or(ix.cn.msgs.get(mid), {}), "payload"), get(or(ix.di.events.get(mid), {}), "data"), []);
}

function truthyValue([, value]) {
  return truthy(value);
}

function filledValue([, value]) {
  return !EMPTY(value);
}

function isMissingExtra(message, [key, value]) {
  return !EMPTY(value) && !(key in message);
}

function newMessage(ix, mid, hint, extra) {
  const known = [["payload", msgPayload(ix, mid)], ["delivery", get(or(ix.cn.msgs.get(mid), {}), "delivery")]];
  return Object.assign({ id: mid, kind: msgKind(ix, mid, hint), name: msgName(ix.di, mid) },
    Object.fromEntries(known.filter(truthyValue)), Object.fromEntries(extra.filter(filledValue)));
}

function hasMessageId(mid, message) {
  return same(message.id, mid);
}

function findMessage(ctx, side, collab, mid) {
  return get(or(ctx[side].get(collab), {}), "messages", []).find(hasMessageId.bind(undefined, mid)) ?? null;
}

function collaboratorEntry(store, collab) {
  const entry = store.get(collab) ?? { collaborator: collab, messages: [] };
  store.set(collab, entry);
  return entry;
}

function appendMessage(entry, message) {
  entry.messages.push(message);
  return message;
}

function completeMessage(found, extra) {
  return found === null ? null : Object.assign(found, Object.fromEntries(extra.filter(isMissingExtra.bind(undefined, found))));
}

function recordMessage(ctx, side, collab, mid, hint, extra) {
  return completeMessage(findMessage(ctx, side, collab, mid), extra)
    ?? appendMessage(collaboratorEntry(ctx[side], collab), newMessage(ctx.ix, mid, hint, extra));
}

function isLink(ctx, collab, mid) {
  return collab !== null && collab !== undefined && mid !== null && mid !== undefined && collab !== ctx.id;
}

function addMessage(ctx, side, collab, mid, hint, extra) {
  return isLink(ctx, collab, mid) ? recordMessage(ctx, side, collab, mid, hint, extra) : null;
}

function note(ctx, kind, text) {
  ctx.notes.set(text, ctx.notes.get(text) ?? kind);
}

function addConsumer(ctx, message, consumer) {
  addMessage(ctx, "out", consumer, get(message, "id"), get(message, "kind"), CONNECT_SOURCE);
}

function connectTraffic(ctx, message) {
  const consumers = same(get(message, "producer"), ctx.id) ? get(message, "consumers", []) : [];
  consumers.forEach(addConsumer.bind(undefined, ctx, message));
  return get(message, "consumers", []).includes(ctx.id)
    ? addMessage(ctx, "in", get(message, "producer"), get(message, "id"), get(message, "kind"), CONNECT_SOURCE) : null;
}

function stepExtra(src, step) {
  return [["via", get(step, "via")], ["sync", get(step, "sync")], ["source", src]];
}

function answers(step, prior) {
  return same(get(prior, "from"), get(step, "to")) && same(get(prior, "to"), get(step, "from"));
}

function asksFor(step, prior) {
  return answers(step, prior) && REQUEST_KINDS.includes(get(prior, "kind"));
}

function requestOf(step, prior) {
  const reversed = [...prior].reverse();
  return reversed.find(asksFor.bind(undefined, step)) ?? reversed.find(answers.bind(undefined, step)) ?? null;
}

function requestMessage(ctx, src, req) {
  const side = same(get(req, "to"), ctx.id) ? "in" : "out";
  const collab = side === "in" ? get(req, "from") : get(req, "to");
  return findMessage(ctx, side, collab, get(req, "message"))
    ?? addMessage(ctx, side, collab, get(req, "message"), get(req, "kind"), stepExtra(src, req));
}

function responseOf(ix, mid) {
  return { id: mid, name: msgName(ix.di, mid), payload: msgPayload(ix, mid) };
}

function setResponse(ix, target, mid) {
  return target === null || "response" in target ? null : Object.assign(target, { response: responseOf(ix, mid) });
}

function unansweredText(src, step) {
  return `${src} step ${pystr(get(step, "seq"))}: response '${pystr(get(step, "message"))}' has no request step ${pystr(get(step, "to"))}→${pystr(get(step, "from"))} before it — not recorded; fix the flow in ddd-connect`;
}

function answerStep(ctx, src, step, req) {
  return req === null ? note(ctx, "question", unansweredText(src, step))
    : setResponse(ctx.ix, requestMessage(ctx, src, req), get(step, "message"));
}

function touches(ctx, step) {
  return same(get(step, "from"), ctx.id) || same(get(step, "to"), ctx.id);
}

function responseStep(ctx, src, step, prior) {
  return touches(ctx, step) ? answerStep(ctx, src, step, requestOf(step, prior)) : null;
}

function isMisdrawnCommand(ix, step) {
  const to = get(step, "to"), actor = get(or(ix.di.commands.get(get(step, "message")), {}), "actor");
  return get(step, "kind") === "command" && truthy(actor) && same(actor, to) && partyKind(ix, to) === "actor";
}

function misdrawnText(ctx, src, step) {
  const to = pystr(get(step, "to"));
  return `${src} step ${pystr(get(step, "seq"))} draws '${pystr(get(step, "message"))}' ${ctx.id}→${to}, but discover says ${to} issues that command — recorded as inbound (producer → consumer)`;
}

function reversedCommand(ctx, src, step) {
  addMessage(ctx, "in", get(step, "to"), get(step, "message"), "command", stepExtra(src, step));
  note(ctx, "assumption", misdrawnText(ctx, src, step));
}

function sentStep(ctx, src, step) {
  return isMisdrawnCommand(ctx.ix, step) ? reversedCommand(ctx, src, step)
    : addMessage(ctx, "out", get(step, "to"), get(step, "message"), get(step, "kind"), stepExtra(src, step));
}

function requestStep(ctx, src, step) {
  const received = same(get(step, "to"), ctx.id)
    ? addMessage(ctx, "in", get(step, "from"), get(step, "message"), get(step, "kind"), stepExtra(src, step)) : null;
  return same(get(step, "from"), ctx.id) ? sentStep(ctx, src, step) : received;
}

function flowStep(ctx, src, step, index, steps) {
  return get(step, "kind") === "response" ? responseStep(ctx, src, step, steps.slice(0, index)) : requestStep(ctx, src, step);
}

function flowTraffic(ctx, flow) {
  get(flow, "steps", []).forEach(flowStep.bind(undefined, ctx, `flow ${pystr(get(flow, "id"))}`));
}

function commandTraffic(ctx, cid) {
  const actor = get(or(ctx.ix.di.commands.get(cid), {}), "actor");
  return truthy(actor) ? addMessage(ctx, "in", actor, cid, "command", DISCOVER_SOURCE) : null;
}

function triggeredInbound(ctx, policy, cid) {
  const owner = ctx.ix.dc.ownerE.get(get(policy, "when")) ?? null;
  return same(ctx.ix.dc.ownerC.get(cid), ctx.id) && truthy(owner) && owner !== ctx.id
    ? addMessage(ctx, "in", owner, get(policy, "when"), "event", [["source", `policy ${pystr(get(policy, "id"))}`]]) : null;
}

function triggeredOutbound(ctx, policy, cid) {
  const owner = ctx.ix.dc.ownerE.get(get(policy, "when")) ?? null, handler = ctx.ix.dc.ownerC.get(cid);
  return owner === ctx.id && truthy(handler) && handler !== ctx.id
    ? addMessage(ctx, "out", handler, get(policy, "when"), "event", [["source", `policy ${pystr(get(policy, "id"))}`]]) : null;
}

function reactionTraffic(ctx, policy, cid) {
  triggeredInbound(ctx, policy, cid);
  triggeredOutbound(ctx, policy, cid);
}

function policyTraffic(ctx, policy) {
  get(policy, "then", []).forEach(reactionTraffic.bind(undefined, ctx, policy));
}

function relation(pattern, noteKind = null, noteText = null) {
  return { pattern, id: null, direction: null, noteKind, noteText };
}

function declaredRelation(rel, direction) {
  return { pattern: get(rel, "pattern"), id: get(rel, "id"), direction, noteKind: null, noteText: null };
}

function linksUp(up, down, rel) {
  return same(get(rel, "upstream"), up) && same(get(rel, "downstream"), down);
}

function relBetween(rels, up, down) {
  const forward = rels.find(linksUp.bind(undefined, up, down)), reverse = rels.find(linksUp.bind(undefined, down, up));
  return forward !== undefined ? declaredRelation(forward, "forward") : reverse !== undefined ? declaredRelation(reverse, "reverse") : relation(null);
}

function messageContract(msgs, message) {
  return get(msgs.get(message.id), "contract");
}

function isPattern(contract) {
  return PATTERNS.has(contract);
}

function contractOf(ctx, side, collab) {
  return ctx[side].get(collab).messages.map(messageContract.bind(undefined, ctx.ix.cn.msgs)).find(isPattern) ?? null;
}

function undeclaredRelation(contract, collab, up, down) {
  return contract ? relation(contract, "assumption", `relationship with ${pystr(collab)} taken from the connect message contract ('${contract}'); decompose has no relationship ${pystr(up)}→${pystr(down)}`)
    : relation("unspecified", "note", `messages flow between ${pystr(up)} and ${pystr(down)} but decompose.json has no relationship between them — the canvas relationship is define's choice; ddd-decompose should adopt it`);
}

function contextRelation(ctx, side, collab) {
  const [up, down] = side === "in" ? [collab, ctx.id] : [ctx.id, collab];
  const declared = relBetween(ctx.ix.dc.rels, up, down);
  return truthy(declared.pattern) ? declared : undeclaredRelation(contractOf(ctx, side, collab), collab, up, down);
}

function guessedRelation(pattern, collab) {
  return relation(pattern, "assumption", `'${pattern}' guessed for external system ${pystr(collab)} (core contexts protect their model; others conform) — confirm`);
}

function externalRelation(ctx, side, collab) {
  const contract = contractOf(ctx, side, collab);
  return contract ? relation(contract) : guessedRelation(ctx.domain === "core" ? "anticorruption-layer" : "conformist", collab);
}

function actorRelation() {
  return relation("user-interaction");
}

function unknownRelation(ctx, side, collab) {
  return relation("unspecified", "question", `collaborator '${pystr(collab)}' is not a known context, actor, external system or connect party`);
}

const RELATION_BY_KIND = new Map([["context", contextRelation], ["external", externalRelation], ["system-actor", externalRelation], ["actor", actorRelation]]);

function relationshipFor(ctx, side, collab) {
  return (RELATION_BY_KIND.get(partyKind(ctx.ix, collab)) ?? unknownRelation)(ctx, side, collab);
}

function relationRefs(ctx, rel, collab) {
  const text = `decompose ${pystr(rel.id)} lists ${pystr(collab)} as downstream of ${ctx.id}; message direction is the other way — check`;
  return Object.assign(truthy(rel.id) ? { relationship_id: rel.id } : {}, rel.direction === "reverse" ? { relationship_note: text } : {});
}

function mechanismOf(ctx, entry, rid) {
  const mech = truthy(rid) ? (ctx.ix.cn.mechByRel.get(rid) ?? null) : null;
  return entry.collaborator_kind === "context" && typeof mech === "string" && mech in MECHANISM_VIA ? mech : null;
}

function sharesDeployable(ctx, collab) {
  const own = ctx.ix.org.deployableOf.get(ctx.id) ?? null;
  return own !== null && same(own, ctx.ix.org.deployableOf.get(collab));
}

function wiredVia(mech, sameDep) {
  return sameDep && (mech === "in-process-call" || mech === "async-events") ? "in-process" : MECHANISM_VIA[mech][0];
}

function lacksVia(message) {
  return !truthy(get(message, "via"));
}

function wireMessage(via, sync, source, message) {
  Object.assign(message, { via }, "sync" in message ? {} : { sync: get(message, "kind") === "event" ? false : sync }, { via_source: source });
}

function wireMessages(ctx, entry, rid, mech) {
  const sameDep = sharesDeployable(ctx, entry.collaborator);
  const source = `integration decision ${pystr(rid)} (${mech}${sameDep ? ", same deployable" : ""})`;
  entry.messages.filter(lacksVia).forEach(wireMessage.bind(undefined, wiredVia(mech, sameDep), MECHANISM_VIA[mech][1], source));
}

function applyMechanism(ctx, entry, rid) {
  const mech = mechanismOf(ctx, entry, rid);
  return mech === null ? null : wireMessages(ctx, entry, rid, mech);
}

function relate(ctx, side, entry, collab) {
  const rel = relationshipFor(ctx, side, collab);
  Object.assign(entry, { relationship: rel.pattern, collaborator_kind: partyKind(ctx.ix, collab), collaborator_name: partyName(ctx.ix, collab) },
    relationRefs(ctx, rel, collab));
  noteRelation(ctx, rel);
  applyMechanism(ctx, entry, rel.id);
}

function noteRelation(ctx, rel) {
  return truthy(rel.noteText) ? note(ctx, rel.noteKind, rel.noteText) : null;
}

function contextTraffic(ix, b, domain) {
  const ctx = { ix, id: b.id, domain, in: new Map(), out: new Map(), notes: new Map() };
  ix.cn.messages.forEach(connectTraffic.bind(undefined, ctx));
  ix.cn.flows.forEach(flowTraffic.bind(undefined, ctx));
  get(b, "owns_commands", []).forEach(commandTraffic.bind(undefined, ctx));
  [...ix.di.policies.values()].forEach(policyTraffic.bind(undefined, ctx));
  ctx.in.forEach(relate.bind(undefined, ctx, "in"));
  ctx.out.forEach(relate.bind(undefined, ctx, "out"));
  return ctx;
}

function messageIds(entry) {
  return entry.messages.map(idOf);
}

function noteFacts([text, kind]) {
  return { kind, text };
}

function trafficFacts(ctx, b) {
  const sent = new Set([...ctx.out.values()].flatMap(messageIds));
  return { inbound: [...ctx.in.values()], outbound: [...ctx.out.values()],
    unconsumed_events: get(b, "owns_events", []).filter(isUnsent.bind(undefined, sent)), relationship_notes: [...ctx.notes].map(noteFacts) };
}

function isUnsent(sent, id) {
  return !sent.has(id);
}

function higherDomain(dom, type) {
  return dom === null || (DOMAIN_RANK[type] ?? 0) > (DOMAIN_RANK[dom] ?? 0) ? type : dom;
}

function isEvolution(evolution) {
  return typeof evolution === "string" && evolution in EVOLUTION_RANK;
}

function earlierEvolution(evo, evolution) {
  return evo === null || EVOLUTION_RANK[evolution] < EVOLUTION_RANK[evo] ? evolution : evo;
}

function classificationOf(cls, subObjs) {
  const subCls = mapped(cls, subObjs.map(idOf));
  return { domain: truthyField(subCls, "type").reduce(higherDomain, null),
    evolution: subCls.map(fieldOf.bind(undefined, "evolution")).filter(isEvolution).reduce(earlierEvolution, null),
    implementation_pattern: sortedUnique(truthyField(subCls, "implementation_pattern")), sourcing: sortedUnique(truthyField(subCls, "sourcing")),
    investment: sortedUnique(truthyField(subCls, "investment")), rationale: truthyField(subCls, "rationale"),
    future_direction: truthyField(subCls, "future_direction") };
}

function subdomainFacts(s) {
  return { id: s.id, name: get(s, "name"), description: get(s, "description", ""), rationale: get(s, "rationale", ""),
    heuristics_applied: get(s, "heuristics_applied", []) };
}

function capabilityFacts(c) {
  return { id: c.id, name: get(c, "name"), description: get(c, "description", ""), evolution: get(c, "evolution") };
}

function subdomainCapabilities(caps, s) {
  return mapped(caps, get(s, "capabilities", []));
}

function headFacts(ix, b, subObjs) {
  return { id: b.id, name: or(get(b, "name"), b.id), rationale: get(b, "rationale", ""), subdomains: subObjs.map(subdomainFacts),
    capabilities: subObjs.flatMap(subdomainCapabilities.bind(undefined, ix.un.caps)).map(capabilityFacts) };
}

function listsContext(key, X, item) {
  return get(item, key, []).includes(X);
}

function teamFacts(team) {
  return truthy(team) ? { id: get(team, "id"), name: get(team, "name"), type: get(team, "type"), cognitive_load: get(team, "cognitive_load") } : null;
}

function deployableFacts(dep) {
  return truthy(dep) ? { id: get(dep, "id"), name: get(dep, "name"), kind: get(dep, "kind"), data_store: get(dep, "data_store"),
    independent_deploy: get(dep, "independent_deploy"), contexts: get(dep, "contexts", []), hosts_runtime_of: get(dep, "hosts_runtime_of", []) } : null;
}

function placementFacts(org, X) {
  return { team: teamFacts(org.teams.find(listsContext.bind(undefined, "owns_contexts", X))),
    deployable: deployableFacts(org.deps.find(listsContext.bind(undefined, "contexts", X))),
    hosted_by: org.deps.filter(listsContext.bind(undefined, "hosts_runtime_of", X)).map(fieldOf.bind(undefined, "id")) };
}

function commandFacts(di, c) {
  const command = or(di.commands.get(c), {});
  return { id: c, name: msgName(di, c), actor: get(command, "actor"), description: get(command, "description", "") };
}

function eventFacts(di, e) {
  const event = or(di.events.get(e), {});
  return { id: e, name: msgName(di, e), pivotal: get(event, "pivotal", false), data: get(event, "data", []), description: get(event, "description", "") };
}

function aggregateFacts(aggs, a) {
  const aggregate = or(aggs.get(a), {});
  return { id: a, name: get(aggregate, "name"), handles: get(aggregate, "handles", []), emits: get(aggregate, "emits", []) };
}

function readModelFacts(r) {
  return { id: get(r, "id"), name: get(r, "name"), informs: get(r, "informs"), used_by: get(r, "used_by") };
}

function informsContext(commandIds, r) {
  return commandIds.includes(get(r, "informs"));
}

function readModelsOf(di, b) {
  return di.readModels.filter(informsContext.bind(undefined, get(b, "owns_commands", [])));
}

function ownedFacts(di, b) {
  return { owns_commands: get(b, "owns_commands", []).map(commandFacts.bind(undefined, di)),
    owns_events: get(b, "owns_events", []).map(eventFacts.bind(undefined, di)),
    owns_aggregates: get(b, "owns_aggregates", []).map(aggregateFacts.bind(undefined, di.aggs)), read_models: readModelsOf(di, b).map(readModelFacts) };
}

function termRecord(term, definition, avoid, source) {
  return { term, definition, avoid, source };
}

function hasTermName(term, entry) {
  return entry.term === term;
}

function sharedEntry(glossary, term) {
  return (glossary.get("Shared") || []).find(hasTermName.bind(undefined, term)) ?? null;
}

function sharedTermRecord(ix, term) {
  const known = or(ix.di.dGloss.get(term), {}), shared = or(sharedEntry(ix.glossary, term), {});
  return termRecord(term, or(get(shared, "definition"), get(known, "definition")), or(get(known, "avoid"), get(shared, "avoid")),
    truthy(shared) || truthy(known) ? "shared glossary" : "decompose.subdomains.terms");
}

function subdomainTermRecords(ix, s) {
  return get(s, "terms", []).map(sharedTermRecord.bind(undefined, ix));
}

function isContextGlossary(X, entry) {
  return same(get(entry, "context"), X);
}

function discoverTermRecord(entry) {
  return termRecord(get(entry, "term"), get(entry, "definition"), get(entry, "avoid"), "discover.glossary (context-specific)");
}

function contextTermRecord(t) {
  return termRecord(get(t, "term"), get(t, "meaning_here"), null, "decompose.bounded_contexts.terms");
}

function isContextSection(b, [section]) {
  const low = section.toLowerCase();
  return low === `${pystr(get(b, "name", "")).toLowerCase()} context` || low === `${b.id} context`;
}

function glossaryTermRecord(entry) {
  return termRecord(entry.term, entry.definition, entry.avoid, "glossary.md context section");
}

function sectionTermRecords([, entries]) {
  return entries.map(glossaryTermRecord);
}

function termSources(ix, b, subObjs) {
  return [...subObjs.flatMap(subdomainTermRecords.bind(undefined, ix)),
    ...ix.di.glossary.filter(isContextGlossary.bind(undefined, b.id)).map(discoverTermRecord),
    ...get(b, "terms", []).map(contextTermRecord), ...[...ix.glossary].filter(isContextSection.bind(undefined, b)).flatMap(sectionTermRecords)];
}

function union(list, items) {
  return [...new Set([...list, ...items])];
}

function takesDefinition(t, rec) {
  return truthy(rec.definition) && (!truthy(t.definition) || OVERRIDING_SOURCES.includes(rec.source));
}

function termEntry(terms, term) {
  const entry = terms.get(term) ?? { term, definition: "", avoid: [], sources: [] };
  terms.set(term, entry);
  return entry;
}

function mergeTerm(t, rec) {
  return Object.assign(t, { definition: takesDefinition(t, rec) ? rec.definition : t.definition,
    avoid: union(t.avoid, or(rec.avoid, [])), sources: union(t.sources, [rec.source].filter(truthy)) });
}

function putTerm(terms, rec) {
  return truthy(rec.term) ? mergeTerm(termEntry(terms, rec.term), rec) : null;
}

function hasTermKey(terms, name) {
  return [...terms.keys()].map(termKey).includes(termKey(name));
}

function aggregateTermRecord(aggregate, aid) {
  const name = get(aggregate, "name");
  return termRecord(name, `${TODO}: define '${name}' as a concept (it is aggregate candidate ${pystr(aid)}: handles ` +
    `${or(get(aggregate, "handles", []).join(", "), "—")}; emits ${or(get(aggregate, "emits", []).join(", "), "—")}) — say what it IS here`,
  null, "discover.aggregate_candidates");
}

function aggregateTerm(aggs, terms, aid) {
  const aggregate = or(aggs.get(aid), {}), name = get(aggregate, "name");
  return truthy(name) && !hasTermKey(terms, name) ? putTerm(terms, aggregateTermRecord(aggregate, aid)) : null;
}

function duplicateOf(t, first) {
  return { definition: `${TODO}: duplicate of '${first}' (case or wording differs) — keep one term per concept: merge or rename`,
    sources: [...t.sources, "duplicate"] };
}

function checkTerm(seen, t) {
  const first = seen.get(termKey(t.term));
  seen.set(termKey(t.term), first ?? t.term);
  Object.assign(t, first === undefined ? {} : duplicateOf(t, first));
  t.definition = truthy(t.definition) ? t.definition : `${TODO}: define '${t.term}' as used in this context`;
}

function termsOf(ix, b, subObjs) {
  const terms = new Map();
  termSources(ix, b, subObjs).forEach(putTerm.bind(undefined, terms));
  get(b, "owns_aggregates", []).forEach(aggregateTerm.bind(undefined, ix.di.aggs, terms));
  [...terms.values()].forEach(checkTerm.bind(undefined, new Map()));
  return terms;
}

function handledBy(ownerC, X, cid) {
  return same(ownerC.get(cid), X);
}

function reactionsOf(ix, X, policy) {
  return get(policy, "then", []).filter(handledBy.bind(undefined, ix.dc.ownerC, X));
}

function decisionText(ix, X, policy, cid) {
  const src = ix.dc.ownerE.get(get(policy, "when")) ?? null;
  const origin = truthy(src) && src !== X ? ` (event from ${pystr(src)})` : "";
  return `[draft from policy ${pystr(get(policy, "id"))}] Whenever '${pystr(msgName(ix.di, get(policy, "when")))}'${origin} → '${pystr(msgName(ix.di, cid))}' (${pystr(get(policy, "kind", "automatic"))})`;
}

function policyDecisions(ix, X, policy) {
  return reactionsOf(ix, X, policy).map(decisionText.bind(undefined, ix, X, policy));
}

function decisionsOf(ix, X) {
  return [...ix.di.policies.values()].flatMap(policyDecisions.bind(undefined, ix, X));
}

function reactionCount(ix, X) {
  return [...ix.di.policies.values()].flatMap(reactionsOf.bind(undefined, ix, X)).length;
}

function ownedIdsOf(b) {
  return new Set([...get(b, "owns_events", []), ...get(b, "owns_commands", []), ...get(b, "owns_aggregates", [])]);
}

function aggregateName(aggs, a) {
  return get(or(aggs.get(a), {}), "name");
}

function needlesOf(ix, b, terms) {
  const aggIds = get(b, "owns_aggregates", []);
  return [b.id, get(b, "name", ""), ...terms.keys(), ...aggIds, ...aggIds.map(aggregateName.bind(undefined, ix.di.aggs)).filter(truthy)];
}

function isNearHotspot(ownedIds, b, h) {
  return ownedIds.has(get(h, "near")) || names(get(h, "text"), [b.id, get(b, "name", "")]);
}

function nearHotspots(ix, b) {
  return ix.di.hotspots.filter(isNearHotspot.bind(undefined, ownedIdsOf(b), b));
}

function concernsOf(ix, X) {
  return ix.cn.concerns.filter(listsContext.bind(undefined, "contexts", X));
}

function playsScenario(ownedIds, s) {
  return get(s, "events", []).some(isKnown.bind(undefined, ownedIds));
}

function scenarioFacts(s) {
  return { id: get(s, "id"), name: get(s, "name") };
}

function concernFacts(ix, b) {
  return { hotspots: nearHotspots(ix, b), coupling_concerns: concernsOf(ix, b.id),
    scenarios: ix.di.scenarios.filter(playsScenario.bind(undefined, ownedIdsOf(b))).map(scenarioFacts) };
}

function isUpstream([step]) {
  return step !== "define";
}

function withStep(step, item) {
  return { step, item };
}

function stepItems(key, [step, art]) {
  return get(art, key, []).map(withStep.bind(undefined, step));
}

function upstreamItems(steps, key) {
  return Object.entries(steps).filter(isUpstream).flatMap(stepItems.bind(undefined, key));
}

function mentions(needles, { item }) {
  return names(get(item, "text"), needles);
}

function mentioning(steps, key, needles) {
  return upstreamItems(steps, key).filter(mentions.bind(undefined, needles));
}

function uncarriedCount(steps, key, needles) {
  return upstreamItems(steps, key).length - mentioning(steps, key, needles).length;
}

function assumptionLine({ step, item }) {
  return `[${step} ${pystr(get(item, "id"))}] ${pystr(get(item, "text"))} (confidence ${pystr(get(item, "confidence"))})`;
}

function questionLine({ step, item }) {
  return `[${step} ${pystr(get(item, "id"))}${truthy(get(item, "blocking")) ? " — blocking" : ""}] ${pystr(get(item, "text"))}`;
}

function hotspotLine(h) {
  return `[discover ${pystr(get(h, "id"))} near ${pystr(get(h, "near"))} — ${pystr(get(h, "kind"))}] ${pystr(get(h, "text"))}`;
}

function concernLine(c) {
  return `[connect ${pystr(get(c, "id"))} — coupling, ${pystr(get(c, "severity"))}] ${pystr(get(c, "text"))}`;
}

function capped(lines, what) {
  return lines.length > CARRY_CAP
    ? [...lines.slice(0, CARRY_CAP), `[upstream] … ${lines.length - CARRY_CAP} more upstream ${what} name this context — see the step JSON files`] : lines;
}

function carriedQuestions(ix, b, needles) {
  return [...mentioning(ix.steps, "open_questions", needles).map(questionLine), ...nearHotspots(ix, b).map(hotspotLine),
    ...concernsOf(ix, b.id).map(concernLine)];
}

function carriedFacts(ix, b, needles) {
  return { carried_assumptions: capped(mentioning(ix.steps, "assumptions", needles).map(assumptionLine), "assumptions"),
    carried_questions: capped(carriedQuestions(ix, b, needles), "questions"),
    uncarried: { assumptions: uncarriedCount(ix.steps, "assumptions", needles), open_questions: uncarriedCount(ix.steps, "open_questions", needles) } };
}

function commandActor(commands, c) {
  return get(commands.get(c), "actor");
}

function actorGoals(ix, aid) {
  return get(or(understoodActor(ix, aid), {}), "goals", []);
}

function idIn(ids, item) {
  return ids.has(get(item, "id"));
}

function actorIn(ids, item) {
  return ids.has(get(item, "actor"));
}

function goalFacts(ix, b) {
  const actorIds = new Set(get(b, "owns_commands", []).map(commandActor.bind(undefined, ix.di.commands)).filter(truthy));
  const goalIds = new Set([...actorIds].flatMap(actorGoals.bind(undefined, ix)));
  return { goals: ix.un.goals.filter(idIn.bind(undefined, goalIds)), impacts: ix.un.impacts.filter(actorIn.bind(undefined, actorIds)),
    constraints: ix.un.constraints };
}

function isExternalParty(ix, c) {
  return EXTERNAL_KINDS.includes(partyKind(ix, c));
}

function externalCollaborators(ctx) {
  return [...new Set([...ctx.in.keys(), ...ctx.out.keys()])].filter(isExternalParty.bind(undefined, ctx.ix));
}

function sideIds(ctx, side, c) {
  return get(or(ctx[side].get(c), {}), "messages", []).map(idOf);
}

function hasItems([, ids]) {
  return ids.length > 0;
}

function joinedPart([prefix, ids]) {
  return prefix + ids.join(", ");
}

function externalDetail(ctx, c) {
  const parts = [["in: ", sideIds(ctx, "in", c)], ["out: ", sideIds(ctx, "out", c)]].filter(hasItems).map(joinedPart);
  return `${pystr(c)} (${parts.join("; ")})`;
}

function appliedHeuristics(s) {
  return get(s, "heuristics_applied", []);
}

function heuristicsOf(subObjs) {
  return sortedUnique(subObjs.flatMap(appliedHeuristics));
}

function isPersonCommand(ix, c) {
  return partyKind(ix, get(or(ix.di.commands.get(c), {}), "actor")) === "actor";
}

function personCommands(ix, b) {
  return get(b, "owns_commands", []).filter(isPersonCommand.bind(undefined, ix));
}

function workEvidence(ix, b) {
  return `aggregates owned: ${or(get(b, "owns_aggregates", []).join(", "), "none")}; commands from people: ${personCommands(ix, b).length} of ${get(b, "owns_commands", []).length}; ` +
    `policy reactions owned: ${reactionCount(ix, b.id)}; read models: ${readModelsOf(ix.di, b).length}`;
}

function roleEvidence(ctx, b, subObjs) {
  const endpoints = externalCollaborators(ctx).map(externalDetail.bind(undefined, ctx)).join(", ");
  return `external systems as message endpoints: ${or(endpoints, "none")}; decompose heuristics: ${or(heuristicsOf(subObjs).join(", "), "none")}; ` +
    workEvidence(ctx.ix, b);
}

function role(name, why) {
  return { role: name, why };
}

function gatewayRole(ctx, b, subObjs) {
  const ext = externalCollaborators(ctx), aggIds = get(b, "owns_aggregates", []);
  return ext.length && !aggIds.length ? role("gateway", `talks to ${ext.join(", ")} and owns no aggregate — an edge/translation context`)
    : heuristicsOf(subObjs).includes("external-system") && !ext.length && !aggIds.length
      ? role("gateway", "decompose applied the external-system heuristic, but no external message endpoint is recorded — check connect") : null;
}

function adapterNote(ext, aggIds) {
  return ext.length && aggIds.length ? `; also talks to ${ext.join(", ")} — an adapter inside the context, not a gateway role` : "";
}

function executionRole(ctx, b) {
  const aggIds = get(b, "owns_aggregates", []);
  return aggIds.length || personCommands(ctx.ix, b).length
    ? role("execution-context", `owns ${or(aggIds.join(", "), "no aggregate")} and performs/tracks work through ${get(b, "owns_commands", []).length} command(s)` +
      adapterNote(externalCollaborators(ctx), aggIds)) : null;
}

function analysisRole(ix, b) {
  return !truthy(get(b, "owns_commands")) && readModelsOf(ix.di, b).length ? role("analysis-context", "no commands, only read models — monitors/reports") : null;
}

function isRole(found) {
  return found !== null;
}

function suggestedRoles(ctx, b, subObjs) {
  const found = [gatewayRole(ctx, b, subObjs), executionRole(ctx, b), analysisRole(ctx.ix, b)].filter(isRole);
  return found.length ? found : OTHER_ROLE;
}

function roleName(found) {
  return found.role;
}

function roleWhy(found) {
  return found.why;
}

function roleFacts(ctx, b, subObjs) {
  const roles = suggestedRoles(ctx, b, subObjs);
  return { suggested_roles: roles.map(roleName), suggested_roles_why: roles.map(roleWhy), role_evidence: roleEvidence(ctx, b, subObjs) };
}

function profileFacts(ix, b, subObjs, ctx) {
  return { ...headFacts(ix, b, subObjs), classification: classificationOf(ix.cls, subObjs), ...placementFacts(ix.org, b.id),
    ...ownedFacts(ix.di, b), ...trafficFacts(ctx, b) };
}

function knowledgeFacts(ix, b, subObjs, ctx) {
  const terms = termsOf(ix, b, subObjs);
  return { terms: [...terms.values()], draft_decisions: decisionsOf(ix, b.id), ...concernFacts(ix, b), ...carriedFacts(ix, b, needlesOf(ix, b, terms)),
    ...goalFacts(ix, b), ...roleFacts(ctx, b, subObjs), independent_service_check: get(b, "independent_service_check", {}) };
}

function contextFacts(ix, b) {
  const subObjs = mapped(ix.dc.subs, get(b, "subdomains", []));
  const ctx = contextTraffic(ix, b, classificationOf(ix.cls, subObjs).domain);
  return [b.id, { ...profileFacts(ix, b, subObjs, ctx), ...knowledgeFacts(ix, b, subObjs, ctx) }];
}

function connectOnly(ix, party) {
  return !ix.di.actors.has(party.id) && !ix.di.ext.has(party.id);
}

function connectParty(party) {
  return { id: party.id, name: or(get(party, "name"), party.id), kind: partyTypeKind(party), description: get(party, "description", ""), source: "connect.parties" };
}

function hasKind(kind, party) {
  return party.kind === kind;
}

function systemActor(ix, a) {
  return { id: a, name: partyName(ix, a), kind: partyKind(ix, a), description: get(or(understoodActor(ix, a), {}), "description", "") };
}

function systemExternal([e, x]) {
  return { id: e, name: or(get(x, "name"), e), description: get(x, "description", "") };
}

function systemParties(ix) {
  const parties = [...ix.cn.parties.values()].filter(connectOnly.bind(undefined, ix)).map(connectParty);
  return { actors: [...[...ix.di.actors.keys()].map(systemActor.bind(undefined, ix)), ...parties.filter(hasKind.bind(undefined, "actor"))],
    external_systems: [...[...ix.di.ext].map(systemExternal), ...parties.filter(hasKind.bind(undefined, "external"))] };
}

function setKey(target, value, key) {
  target[key] = value;
}

function integrationOf(mechByRel) {
  const integration = {};
  mechByRel.forEach(setKey.bind(undefined, integration));
  return integration;
}

function systemFacts(ix) {
  return { title: or(get(ix.manifest, "title"), get(ix.un.system, "name"), get(ix.manifest, "project"), "System"),
    project: or(get(ix.manifest, "project"), ""), one_liner: get(ix.un.system, "one_liner", ""), ...systemParties(ix),
    existing_systems: ix.un.existing, deployables: ix.org.deps, teams: ix.org.teams, topology_style: ix.org.topology,
    relationships: ix.dc.rels, integration: integrationOf(ix.cn.mechByRel), goals: ix.un.goals, constraints: ix.un.constraints, warnings: ix.warnings };
}

export function buildFacts(ws) {
  const ix = workspaceIndex(ws);
  return [new Map(ix.dc.bcs.map(contextFacts.bind(undefined, ix))), systemFacts(ix)];
}

export function c4Mermaid(facts, system) {
  const lines = ["C4Context", `  title System context - ${label(system.title)}`];
  const declared = new Map();
  const declare = (pid, kind, name, desc) => {
    if (declared.has(pid)) return;
    declared.set(pid, alias(pid));
    const kw = kind === "actor" ? "Person" : "System_Ext";
    lines.push(`  ${kw}(${declared.get(pid)}, "${or(label(name), pid)}", "${label(desc)}")`);
  };
  for (const a of system.actors) declare(a.id, a.kind, a.name, get(a, "description", ""));
  let sysAlias = or(alias(or(get(system, "project"), "system")), "system");
  while ([...declared.values()].includes(sysAlias)) sysAlias += "_system";
  lines.push(`  System(${sysAlias}, "${or(label(system.title), "System")}", "${label(get(system, "one_liner", ""))}")`);
  for (const e of system.external_systems) declare(e.id, "external", e.name, get(e, "description", ""));
  const relIn = new Map(), relOut = new Map();
  for (const f of facts.values()) {
    for (const [st_, target] of [[f.inbound, relIn], [f.outbound, relOut]]) {
      for (const entry of st_) {
        const kind = get(entry, "collaborator_kind");
        if (!["actor", "external", "system-actor"].includes(kind)) continue;
        const pid = entry.collaborator;
        declare(pid, kind === "actor" ? "actor" : "external", or(get(entry, "collaborator_name"), pid), "");
        for (const m of entry.messages) {
          if (get(m, "kind") === "response") continue;
          if (!target.has(pid)) target.set(pid, []);
          if (!target.get(pid).includes(m.name)) target.get(pid).push(m.name);
        }
      }
    }
  }
  for (const [p, msgs] of relIn) lines.push(`  Rel(${declared.get(p)}, ${sysAlias}, "${label(msgs.join(", "))}")`);
  for (const [p, msgs] of relOut) lines.push(`  Rel(${sysAlias}, ${declared.get(p)}, "${label(msgs.join(", "))}")`);
  return lines.join("\n");
}

function draftCanvas(ws, f) {
  const X = f.id;
  const cl = f.classification;
  const dom = or(cl.domain, "supporting");
  let bm = dom === "core" ? "revenue-generator" : "cost-reducer";
  const blurb = [f.name, f.rationale, ...f.subdomains.map((s) => s.description)].map(pystr).join(" ");
  if (f.constraints.some((c) => names(get(c, "text"), ["compliance", "regulation", "regulatory", "audit", "tax", "gdpr", "consent", "safety", "legal"]) &&
    names(blurb, ["compliance", "regulation", "regulatory", "audit", "tax", "consent", "safety", "legal", "label"]))) {
    bm = "compliance-enforcer";
  }
  const sc = { domain: dom, business_model: bm };
  if (truthy(cl.evolution)) sc.evolution = cl.evolution;

  const io = (entries) => entries.map((e) => ({
    collaborator: e.collaborator, relationship: e.relationship,
    messages: e.messages.map((m) => Object.fromEntries(Object.entries(m).filter(([k]) => k !== "source" && k !== "via_source"))),
  }));

  const ul = [];
  for (const t of f.terms) {
    const e = { term: t.term, definition: t.definition };
    if (truthy(t.avoid)) e.avoid = t.avoid;
    ul.push(e);
  }
  const purposeHint = [...f.subdomains.map((s) => s.description), f.rationale].filter((x) => truthy(x)).join("; ");
  const goalHint = f.goals.map((g) => `${pystr(get(g, "id"))}: ${pystr(get(g, "statement"))}`).join("; ");
  return {
    context: X, name: f.name,
    purpose: `${TODO}: write 2–4 sentences in business language — what this context decides/provides and for whom. Draft from: ${or(purposeHint, "—")}. Goals: ${or(goalHint, "—")}`,
    strategic_classification: sc,
    domain_roles: f.suggested_roles,
    domain_roles_rationale: `${TODO}: justify (suggested: ${f.suggested_roles_why.join("; ")}; evidence: ${f.role_evidence})`,
    inbound: io(f.inbound), outbound: io(f.outbound),
    ubiquitous_language: ul,
    business_decisions: truthy(f.draft_decisions) ? f.draft_decisions : [`${TODO}: write at least one rule/invariant/policy as a decision (see hotspots, aggregate candidates, read models in the brief)`],
    assumptions: [...f.carried_assumptions],
    verification_metrics: [`${TODO}: 2–4 metrics — one business (goal-linked), one structural (does the boundary hold?)`],
    open_questions: [...f.carried_questions],
    canvas_path: `${ws.rel}/08-define/${X}/bounded-context-canvas.md`,
    subdomains: f.subdomains.map((s) => s.id),
    owning_team: get(or(f.team, {}), "id"),
    deployable: get(or(f.deployable, {}), "id"),
    implementation_pattern: or(cl.implementation_pattern.join("/"), null),
  };
}

function mergeList(oldList, newList) {
  const tag = (s) => { const m = pystr(s).match(/^\[[^\]]+\]/); return m ? m[0] : pystr(s).split("\n")[0]; };
  const have = new Set(oldList.map(tag));
  return [...oldList, ...newList.filter((s) => !have.has(tag(s)))];
}

const LIST_KEYS = ["assumptions", "open_questions"];
const CLASSIFICATION_KEYS = ["business_model", "evolution"];
const CANVAS_SIDES = ["inbound", "outbound"];
const REPLACEABLE_RELATIONSHIPS = ["unspecified", "conformist", "anticorruption-layer", "user-interaction"];

function keepList(oldC, newC, k) {
  return truthy(get(oldC, k)) ? Object.assign(newC, { [k]: mergeList(oldC[k], get(newC, k, [])) }) : null;
}

function keepAnswer(oldC, newC, k) {
  return k in oldC && !isTodo(oldC[k]) && !EMPTY(oldC[k]) ? Object.assign(newC, { [k]: oldC[k] }) : null;
}

function keepJudgement(oldC, newC, k) {
  return LIST_KEYS.includes(k) ? keepList(oldC, newC, k) : keepAnswer(oldC, newC, k);
}

function keepClassification(oldC, newC, k) {
  return truthy(get(get(oldC, "strategic_classification", {}), k))
    ? Object.assign(newC.strategic_classification, { [k]: oldC.strategic_classification[k] }) : null;
}

function termPair(t) {
  return [t.term, t];
}

function keptTerm(old, t) {
  const o = old.get(t.term) ?? null;
  old.delete(t.term);
  return truthy(o) && !isTodo(get(o, "definition", "")) ? o : t;
}

function mergeTerms(oldTerms, newTerms) {
  const old = new Map(oldTerms.map(termPair));
  const merged = newTerms.map(keptTerm.bind(undefined, old));
  return [...merged, ...old.values()];
}

function hasCollaborator(e) {
  return truthy(get(e, "collaborator"));
}

function collaboratorPair(e) {
  return [e.collaborator, e];
}

function isNewMessage(have, m) {
  return !have.has(get(m, "id")) && get(m, "kind") !== "response";
}

function messageId(m) {
  return get(m, "id");
}

function absorbEntry(e, o) {
  Object.assign(e, truthy(get(o, "relationship")) && REPLACEABLE_RELATIONSHIPS.includes(e.relationship) ? { relationship: o.relationship } : {});
  e.messages.push(...get(o, "messages", []).filter(isNewMessage.bind(undefined, new Set(e.messages.map(messageId)))));
}

function mergeEntry(old, e) {
  const o = old.get(e.collaborator) ?? null;
  old.delete(e.collaborator);
  return truthy(o) ? absorbEntry(e, o) : null;
}

function isNotResponse(m) {
  return get(m, "kind") !== "response";
}

function dropResponses(o) {
  o.messages = get(o, "messages", []).filter(isNotResponse);
  return o;
}

function hasMessages(o) {
  return o.messages.length > 0;
}

function mergeSide(oldC, newC, side) {
  const old = new Map(get(oldC, side, []).filter(hasCollaborator).map(collaboratorPair));
  newC[side].forEach(mergeEntry.bind(undefined, old));
  newC[side].push(...[...old.values()].map(dropResponses).filter(hasMessages));
}

function isMissingFrom(target, [k]) {
  return !(k in target);
}

function keepAnswers(oldC, newC) {
  JUDGEMENT_KEYS.forEach(keepJudgement.bind(undefined, oldC, newC));
  CLASSIFICATION_KEYS.forEach(keepClassification.bind(undefined, oldC, newC));
}

function mergeInto(oldC, newC) {
  keepAnswers(oldC, newC);
  newC.ubiquitous_language = mergeTerms(get(oldC, "ubiquitous_language", []), newC.ubiquitous_language);
  CANVAS_SIDES.forEach(mergeSide.bind(undefined, oldC, newC));
  return Object.assign(newC, Object.fromEntries(Object.entries(oldC).filter(isMissingFrom.bind(undefined, newC))));
}

function mergeCanvas(oldC, newC) {
  return truthy(oldC) ? mergeInto(oldC, newC) : newC;
}

function draftDefine(ws, facts, system, mode, depth, only = null) {
  const old = or(ws.steps.define, {});
  const oldCanvases = new Map();
  for (const c of get(old, "canvases", [])) oldCanvases.set(get(c, "context"), c);
  const drafts = new Map();
  for (const [X, f] of facts) drafts.set(X, draftCanvas(ws, f));
  const assumptions = [...get(old, "assumptions", [])], questions = [...get(old, "open_questions", [])], notes = [...get(old, "notes_for_downstream", [])];
  const texts = { A: new Set(assumptions.map((a) => get(a, "text"))), Q: new Set(questions.map((q) => get(q, "text"))), N: new Set(notes.map((n) => get(n, "text"))) };

  const nextId = (items, prefix) => {
    let n = 0;
    for (const it of items) {
      const m = pystr(get(it, "id", "")).match(new RegExp(`^${prefix}(\\d+)$`));
      if (m) n = Math.max(n, parseInt(m[1], 10));
    }
    return `${prefix}${n + 1}`;
  };
  const addA = (text, confidence = "medium") => {
    if (!texts.A.has(text)) { assumptions.push({ id: nextId(assumptions, "A"), text, confidence }); texts.A.add(text); }
    return assumptions.find((a) => same(get(a, "text"), text)).id;
  };
  const addQ = (text, blocking = false, owner = "domain expert") => {
    if (!texts.Q.has(text)) { questions.push({ id: nextId(questions, "Q"), text, blocking, owner }); texts.Q.add(text); }
    return questions.find((q) => same(get(q, "text"), text)).id;
  };
  const addN = (text, kind = "other", for_ = ["code"]) => {
    if (!texts.N.has(text)) { notes.push({ id: nextId(notes, "N"), text, for: [...for_], kind }); texts.N.add(text); }
    return notes.find((n) => same(get(n, "text"), text)).id;
  };
  const cite = (X, key, text) => { if (!drafts.get(X)[key].includes(text)) drafts.get(X)[key].push(text); };

  for (const w of system.warnings) {
    const aid = addA(w, "low");
    for (const X of drafts.keys()) cite(X, "assumptions", `[define ${aid}] ${w}`);
  }
  for (const [X, f] of facts) {
    for (const n of f.relationship_notes) {
      const text = n.text;
      if (n.kind === "assumption") cite(X, "assumptions", `[define ${addA(X + ": " + text, "low")}] ${text}`);
      else if (n.kind === "question") cite(X, "open_questions", `[define ${addQ(X + ": " + text, false, "ddd-connect")}] ${text}`);
      else addN(X + ": " + text, "boundary");
    }
    if (f.classification.implementation_pattern.length > 1) {
      addN(`${X}: its subdomains have different implementation patterns ${pyrepr(f.classification.implementation_pattern)} — pick one per module`, "decision");
    }
  }
  const canvases = [];
  for (const X of facts.keys()) {
    if (only && !only.has(X) && oldCanvases.has(X)) canvases.push(oldCanvases.get(X));
    else canvases.push(mergeCanvas(oldCanvases.get(X) ?? null, drafts.get(X)));
  }
  const deprecated = [...get(old, "deprecated", [])];
  for (const [X, c0] of oldCanvases) {
    if (!facts.has(X) && !deprecated.some((d) => deepEqual(d, c0))) {
      const c = { ...c0 };
      c.deprecated_at = now();
      deprecated.push(c);
    }
  }
  const define = {
    schema_version: 1, step: "define", produced_by: "ddd-define", produced_at: now(),
    mode, depth, inputs: ws.inputs,
    assumptions, open_questions: questions,
    canvases,
    system_context_c4_mermaid: mergeC4(get(old, "system_context_c4_mermaid"), c4Mermaid(facts, system)),
    quality_attributes: [...get(old, "quality_attributes", [])],
  };
  if (notes.length) define.notes_for_downstream = notes;
  if (deprecated.length) define.deprecated = deprecated;
  return define;
}

const KIND_LABEL = { context: "bounded context", external: "external system", actor: "person", "system-actor": "external system", unknown: "UNKNOWN party" };

function viaOf(m) {
  const s = get(m, "sync");
  const sync = s === true ? "sync" : s === false ? "async" : "sync ?";
  const bits = [or(get(m, "via"), "via ?"), sync];
  if (truthy(get(m, "delivery")) && m.delivery !== "sync") bits.push(m.delivery);
  return bits.join(", ");
}

function rows(P, entries) {
  if (!entries.length) P("- — (none)");
  for (const e of entries) {
    let head = `- **${pystr(e.collaborator_name)}** (\`${pystr(e.collaborator)}\`, ${KIND_LABEL[e.collaborator_kind] ?? pystr(e.collaborator_kind)}; relationship: ${pystr(e.relationship)}`;
    head += truthy(get(e, "relationship_id")) ? ` ${pystr(e.relationship_id)}` : "";
    head += truthy(get(e, "relationship_note")) ? `; ${e.relationship_note}` : "";
    P(wrap(head + ")"));
    for (const m of e.messages) {
      let line = `  - \`${pystr(m.id)}\` ${pystr(m.name)} — ${pystr(m.kind)}; ${viaOf(m)}; payload: ${or(or(get(m, "payload", []), []).join(", "), "—")}`;
      const r = get(m, "response");
      if (truthy(r)) line += `; response \`${pystr(get(r, "id"))}\`: ${or(or(get(r, "payload", []), []).join(", "), "—")}`;
      let src = pystr(get(m, "source", ""));
      if (truthy(get(m, "via_source"))) src += `; via from ${m.via_source}`;
      P(wrap(line + ` [${src}]`, "    "));
    }
  }
}

function contextBrief(ws, facts, system, define, X) {
  const f = facts.get(X);
  const cv = define.canvases.find((c) => c.context === X);
  const cl = f.classification;
  const team = or(f.team, {}), dep = or(f.deployable, {});
  const L = [];
  const P = (s) => L.push(s);
  const j = (arr, sep = "; ") => arr.join(sep);
  P(`# DEFINE brief — ${f.name} (\`${X}\`)`);
  P(wrap(`mode=${pystr(define.mode)} depth=${pystr(define.depth)} domain=${or(cl.domain, "?")}. Everything below is FACT from upstream unless marked ` +
    "(suggested)/(draft). Judgement to write: purpose, role rationale, business decisions (rewrite drafts, add invariants), " +
    "verification metrics, quality attributes (core first), every TODO term."));
  P("");
  P("## Facts");
  P(wrap("- Subdomains: " + or(j(f.subdomains.map((s) => `\`${s.id}\` — ${pystr(s.description)} (rationale: ${pystr(s.rationale)}; heuristics: ${or(s.heuristics_applied.join(", "), "—")})`)), "—")));
  P(wrap(`- Decompose rationale: ${or(f.rationale, "—")}; ISH verdict: ${pystr(get(f.independent_service_check, "verdict", "—"))}`));
  P(wrap("- Capabilities: " + or(j(f.capabilities.map((c) => `${pystr(c.name)} (${pystr(c.evolution)}) — ${pystr(c.description)}`)), "—")));
  P(wrap(`- Classification (strategize): domain=${pystr(cl.domain)} evolution=${pystr(cl.evolution)} pattern=${or(cl.implementation_pattern.join("/"), "—")} ` +
    `sourcing=${or(cl.sourcing.join("/"), "—")} investment=${or(cl.investment.join("/"), "—")}; rationale: ${or(cl.rationale.map(pystr).join(" | "), "—")}; ` +
    `future: ${or(cl.future_direction.map(pystr).join(" | "), "—")}`));
  P(wrap(`- Business model (suggested): ${pystr(cv.strategic_classification.business_model)} — choose revenue-generator / engagement-creator / compliance-enforcer / cost-reducer`));
  P(wrap(`- Team: ${pystr(get(team, "name", "—"))} (\`${pystr(get(team, "id", "—"))}\`, ${pystr(get(team, "type", "—"))}, load ${pystr(get(team, "cognitive_load", "—"))}); ` +
    `deployable: ${pystr(get(dep, "name", "—"))} (\`${pystr(get(dep, "id", "—"))}\`, ${pystr(get(dep, "kind", "—"))}, data store ${pystr(get(dep, "data_store", "—"))}, ` +
    `shared with: ${or(get(dep, "contexts", []).filter((c) => c !== X).join(", "), "nobody")})` +
    (truthy(f.hosted_by) ? `; runtime also hosted by ${f.hosted_by.map(pystr).join(", ")}` : "")));
  P(wrap("- Owns commands: " + or(j(f.owns_commands.map((c) => `\`${c.id}\` ${pystr(c.name)} (actor ${or(c.actor, "system/policy")})`)), "—")));
  P(wrap("- Owns events: " + or(j(f.owns_events.map((e) => `\`${e.id}\` ${pystr(e.name)}${truthy(e.pivotal) ? " PIVOTAL" : ""} [${or(e.data.join(", "), "—")}]`)), "—")));
  P(wrap("- Aggregate candidates: " + or(j(f.owns_aggregates.map((a) => `\`${a.id}\` ${pystr(a.name)} (handles ${or(a.handles.join(", "), "—")}; emits ${or(a.emits.join(", "), "—")})`)), "— (none: probably not a domain model)")));
  P(wrap("- Read models informing its commands: " + or(j(f.read_models.map((r) => `\`${pystr(r.id)}\` ${pystr(r.name)} (informs \`${pystr(r.informs)}\`, used by ${pystr(r.used_by)})`)), "— (add `read_models: [{name, informs, note}]` to the canvas if one is missing)")));
  P(wrap("- Scenarios touching it: " + or(j(f.scenarios.map((s) => `${pystr(s.id)} ${pystr(s.name)}`)), "—")));
  P(wrap("- Suggested domain roles: " + f.suggested_roles.join(", ") + " — because " + f.suggested_roles_why.join("; ")));
  P(wrap("- Role evidence: " + f.role_evidence));
  P("");
  P("## Inbound (collaborator → this context)");
  rows(P, f.inbound);
  P("");
  P("## Outbound (this context → collaborator)");
  rows(P, f.outbound);
  if (truthy(f.unconsumed_events)) {
    P(wrap(`- Owned events with no consumer row: ${f.unconsumed_events.map((e) => "`" + e + "`").join(", ")} (fine if internal; else connect missed a flow)`));
  }
  for (const n of f.relationship_notes) P(wrap(`- NOTE (${n.kind}): ${n.text}`));
  P("");
  P("## Terms (one meaning per term here; define every TODO)");
  for (const t of f.terms) {
    P(wrap(`- **${t.term}** — ${t.definition}` + (truthy(t.avoid) ? ` (avoid: ${t.avoid.join(", ")})` : "") + ` [${t.sources.join(", ")}]`));
  }
  if (!f.terms.length) P("- — (none recorded upstream; add the aggregate/event nouns)");
  P("");
  P("## Decisions — drafts from policies (rewrite each as condition → outcome; add invariants)");
  for (const d of f.draft_decisions) P(wrap(`- ${d}`));
  if (!f.draft_decisions.length) P("- — (none: write the invariants — see hotspots and aggregate candidates)");
  P(wrap("- Hotspots near it: " + or(j(f.hotspots.map((h) => `${pystr(get(h, "id"))} [${pystr(get(h, "kind"))}] ${pystr(get(h, "text"))}`)), "—")));
  P(wrap("- Coupling concerns: " + or(j(f.coupling_concerns.map((c) => `${pystr(get(c, "id"))} [${pystr(get(c, "severity"))}] ${pystr(get(c, "text"))}`)), "—")));
  P("");
  P("## Pre-filled canvas assumptions and open questions (carried items name this context; `[define …]` = this pre-fill's own)");
  for (const a of get(cv, "assumptions", [])) P(wrap(`- assumption: ${pystr(a)}`));
  for (const q of get(cv, "open_questions", [])) P(wrap(`- question: ${pystr(q)}`));
  if (!truthy(get(cv, "assumptions")) && !truthy(get(cv, "open_questions"))) P("- — (none carried)");
  const u = f.uncarried;
  P(wrap(`- Not carried: ${u.assumptions} upstream assumption(s) and ${u.open_questions} question(s) do not name \`${X}\` — read the upstream step JSON (inputs listed in system.md) if a canvas needs one.`));
  P("");
  P("## Hints for purpose, metrics, quality attributes");
  P(wrap("- Goals via its actors: " + or(j(f.goals.map((g) => `${pystr(get(g, "id"))} ${pystr(get(g, "statement"))} — metric ${pystr(get(g, "metric"))}, target ${pystr(get(g, "target"))} in ${pystr(get(g, "horizon"))}`)), "— (none linked; pick a system goal from understand)")));
  P(wrap("- Impacts via its actors: " + or(j(f.impacts.map((i) => `${pystr(get(i, "id"))} ${pystr(get(i, "change"))} (→ ${pystr(get(i, "goal"))})`)), "—")));
  P(wrap("- Constraints (system-wide): " + or(j(f.constraints.map((c) => `${pystr(get(c, "id"))} [${pystr(get(c, "kind"))}] ${pystr(get(c, "text"))}`)), "—")));
  const qaHints = [];
  if (cl.domain === "core") qaHints.push("core → protect invariants: consistency/correctness scenario first");
  for (const e of [...f.inbound, ...f.outbound]) {
    for (const m of e.messages) {
      if (get(m, "delivery") === "at-least-once") {
        qaHints.push(`${m.id} is at-least-once → idempotent handling / duplicate scenario`);
        break;
      }
    }
  }
  if ([...f.inbound, ...f.outbound].some((e) => ["external", "system-actor"].includes(e.collaborator_kind))) {
    qaHints.push("external system in the loop → availability/timeout/retry scenario" + (cl.domain !== "core" ? " (one row even for a generic context when the partner is on the critical path)" : ""));
  }
  if (truthy(get(dep, "independent_deploy"))) qaHints.push("independently deployed → deployability/compatibility of its published messages");
  P(wrap("- Quality-attribute hints: " + or(qaHints.join("; "), "—")));
  return L.join("\n") + "\n";
}

function systemBrief(ws, facts, system, define, briefPaths) {
  const L = [];
  const P = (s) => L.push(s);
  const j = (arr) => arr.join("; ");
  const core = [...facts].filter(([, f]) => f.classification.domain === "core").map(([X]) => X);
  P(`# DEFINE brief — system: ${pystr(system.title)}`);
  P(wrap(`workspace: ${ws.ddd_dir}; inputs: ${ws.inputs.join(", ")}`));
  P(wrap(`mode=${pystr(define.mode)} depth=${pystr(define.depth)} contexts=${facts.size} (core: ${or(core.join(", "), "—")}) deployables=${system.deployables.length} topology=${pystr(get(system, "topology_style"))}`));
  for (const w of system.warnings) P(wrap(`WARNING: ${w}`));
  P("");
  P("## Facts (for system-context.md)");
  P(wrap(`- Title: ${pystr(system.title)} — ${or(system.one_liner, "—")}`));
  P(wrap("- Actors: " + or(j(system.actors.map((a) => `${pystr(a.name)} (\`${pystr(a.id)}\`, ${a.kind}${truthy(get(a, "source")) ? ", connect party" : ""})`)), "—")));
  P(wrap("- External systems: " + or(j(system.external_systems.map((e) => `${pystr(e.name)} (\`${pystr(e.id)}\`${truthy(get(e, "source")) ? ", connect party" : ""}) — ${or(e.description, "—")}`)), "—")));
  P(wrap("- Existing systems (understand): " + or(j(system.existing_systems.map((e) => `${pystr(get(e, "name"))} (${pystr(get(e, "role"))}, will ${pystr(get(e, "will"))})`)), "—")));
  P(wrap("- Deployables: " + or(j(system.deployables.map((d) => `${pystr(get(d, "name"))} (\`${pystr(get(d, "id"))}\`, ${pystr(get(d, "kind"))}, contexts ${or(get(d, "contexts", []).join(", "), "—")}` + (truthy(get(d, "hosts_runtime_of")) ? `, hosts runtime of ${d.hosts_runtime_of.join(", ")}` : "") + ")")), "—")));
  P(wrap("- Teams: " + or(j(system.teams.map((t) => `${pystr(get(t, "name"))} (\`${pystr(get(t, "id"))}\`, ${pystr(get(t, "type"))}, owns ${or(get(t, "owns_contexts", []).join(", "), "—")})`)), "—")));
  P(wrap("- Relationships: " + or(j(system.relationships.map((r) => `${pystr(get(r, "id"))} ${pystr(get(r, "upstream"))}→${pystr(get(r, "downstream"))} ${pystr(get(r, "pattern"))}` + (truthy(get(system.integration, get(r, "id"))) ? ` (integration: ${pystr(system.integration[get(r, "id")])})` : ""))), "—")));
  P(wrap("- Goals: " + or(j(system.goals.map((g) => `${pystr(get(g, "id"))} ${pystr(get(g, "statement"))} (${pystr(get(g, "metric"))} → ${pystr(get(g, "target"))})`)), "—")));
  P(wrap("- Constraints: " + or(j(system.constraints.map((c) => `${pystr(get(c, "id"))} [${pystr(get(c, "kind"))}] ${pystr(get(c, "text"))}`)), "—")));
  P("");
  const [errs, warns] = lintC4(define.system_context_c4_mermaid);
  P("## C4 context block (generated from the canvases' rows; lint: " + (errs.length ? `${errs.length} error(s)` : "ok") + (warns.length ? `, ${warns.length} warning(s)` : "") + ")");
  for (const e of errs) P(`- ERROR: ${e}`);
  for (const w of warns) P(`- warning: ${w}`);
  P("");
  P("```mermaid");
  P(define.system_context_c4_mermaid);
  P("```");
  P("");
  P("## This pre-fill's own envelope entries (already cited on the canvases they apply to)");
  for (const a of get(define, "assumptions", [])) P(wrap(`- ${pystr(get(a, "id"))} (${pystr(get(a, "confidence"))}): ${pystr(get(a, "text"))}`));
  for (const q of get(define, "open_questions", [])) P(wrap(`- ${pystr(get(q, "id"))}${truthy(get(q, "blocking")) ? " BLOCKING" : ""} (owner ${pystr(get(q, "owner"))}): ${pystr(get(q, "text"))}`));
  for (const n of get(define, "notes_for_downstream", [])) P(wrap(`- ${pystr(get(n, "id"))} (note for ${get(n, "for", []).join(", ")}, ${pystr(get(n, "kind"))}): ${pystr(get(n, "text"))}`));
  if (!truthy(get(define, "assumptions")) && !truthy(get(define, "open_questions")) && !truthy(get(define, "notes_for_downstream"))) P("- — (none)");
  P("");
  P("## Context briefs (read one at a time, core first)");
  for (const [X, p] of briefPaths) P(`- \`${p}\` — ${facts.get(X).name}, ${or(facts.get(X).classification.domain, "?")}`);
  return L.join("\n") + "\n";
}

function writeBriefs(ws, facts, system, define, only = null) {
  const pre = path.join(ws.ddd_dir, "08-define", ".prefill");
  fs.mkdirSync(pre, { recursive: true });
  const ids = [...facts.keys()];
  const order = ids.map((X, i) => [X, i]).sort((a, b) => {
    const ka = facts.get(a[0]).classification.domain !== "core" ? 1 : 0;
    const kb = facts.get(b[0]).classification.domain !== "core" ? 1 : 0;
    return ka - kb || a[1] - b[1];
  }).map(([X]) => X);
  const texts = new Map(), paths = new Map();
  for (const X of order) {
    if (only && !only.has(X)) continue;
    paths.set(X, `${ws.rel}/08-define/.prefill/${X}.md`);
    texts.set(path.join(pre, `${X}.md`), contextBrief(ws, facts, system, define, X));
  }
  const sysText = systemBrief(ws, facts, system, define, paths);
  const out = new Map([[path.join(pre, "system.md"), sysText], ...texts]);
  for (const [p, text] of out) fs.writeFileSync(p, text);
  return out;
}

export class UsageError extends Error {}

const HELP_FLAGS = ["-h", "--help"];

function usageError(text) {
  throw new UsageError(text);
}

function isOpt(a) {
  return a.startsWith("-") && a.length > 1 && !/^-\d/.test(a);
}

function defaultPair(o) {
  return [o.dest, o.action === "store_true" ? false : null];
}

function splitInline(a) {
  return a.startsWith("--") && a.includes("=") ? [a.slice(0, a.indexOf("=")), a.slice(a.indexOf("=") + 1)] : [a, undefined];
}

function startsWithText(prefix, n) {
  return n.startsWith(prefix);
}

function uniqueMatch(matches, name, a) {
  return matches.length === 1 ? matches[0]
    : matches.length > 1 ? usageError(`ambiguous option: ${name} could match ${matches.join(", ")}`) : usageError(`unrecognized arguments: ${a}`);
}

function resolveOption(spec, name, a) {
  return spec[name] ? name : uniqueMatch(Object.keys(spec).filter(startsWithText.bind(undefined, name)), name, a);
}

function stopsList(start, a, k) {
  return k >= start && (isOpt(a) || a === "--");
}

function takeValues(p) {
  const found = p.argv.findIndex(stopsList.bind(undefined, p.i)), end = found === -1 ? p.argv.length : found;
  const values = p.argv.slice(p.i, end);
  p.i = end;
  return values;
}

function storeTrue(p, o, name, inline) {
  p.res[o.dest] = inline !== undefined ? usageError(`argument ${name}: ignored explicit argument '${inline}'`) : true;
  return p;
}

function storeList(p, o, inline) {
  p.res[o.dest] = inline !== undefined ? [inline] : takeValues(p);
  return p;
}

function nextValue(p, name) {
  return p.i >= p.argv.length || isOpt(p.argv[p.i]) ? usageError(`argument ${name}: expected one argument`) : p.argv[p.i++];
}

function quoted(c) {
  return `'${c}'`;
}

function checkedChoice(o, name, value) {
  return o.choices && !o.choices.includes(value)
    ? usageError(`argument ${name}: invalid choice: '${value}' (choose from ${o.choices.map(quoted).join(", ")})`) : value;
}

function storeValue(p, o, name, inline) {
  p.res[o.dest] = checkedChoice(o, name, inline !== undefined ? inline : nextValue(p, name));
  return p;
}

function applyOption(p, name, inline) {
  const o = p.spec[name];
  return o.action === "store_true" ? storeTrue(p, o, name, inline) : o.nargs === "*" ? storeList(p, o, inline) : storeValue(p, o, name, inline);
}

function advance(p) {
  p.i++;
  return p;
}

function stopForHelp(p) {
  p.help = true;
  p.i = p.argv.length;
  return p;
}

function optionArg(p, a) {
  const [name, inline] = splitInline(a);
  return HELP_FLAGS.includes(name) ? stopForHelp(p) : applyOption(advance(p), resolveOption(p.spec, name, a), inline);
}

function positionalArg(p, a) {
  p.positional.push(a);
  return advance(p);
}

function restArgs(p) {
  p.positional.push(...p.argv.slice(p.i + 1));
  p.i = p.argv.length;
  return p;
}

function argStep(p) {
  const a = p.argv[p.i];
  return a === "--" ? restArgs(p) : isOpt(a) ? optionArg(p, a) : positionalArg(p, a);
}

function consumeArgs(p) {
  return p.i < p.argv.length ? consumeArgs(argStep(p)) : p;
}

function finishArgs(p) {
  return p.positional.length > 1 ? usageError(`unrecognized arguments: ${p.positional.slice(1).join(" ")}`)
    : Object.assign(p.res, p.positional.length === 1 ? { ddd_dir: p.positional[0] } : {});
}

export function parseArgs(spec, argv) {
  const p = consumeArgs({ spec, argv, i: 0, res: Object.fromEntries([["ddd_dir", "ddd"], ...Object.values(spec).map(defaultPair)]), positional: [], help: false });
  return p.help ? { help: true } : finishArgs(p);
}

const SPEC = {
  "--write": { dest: "write", action: "store_true" },
  "--context": { dest: "context", nargs: "*" },
  "--mode": { dest: "mode", choices: ["interactive", "auto"] },
  "--depth": { dest: "depth", choices: ["light", "standard", "deep"] },
  "--print": { dest: "echo", action: "store_true" },
  "--json": { dest: "json", action: "store_true" },
};
const USAGE = "usage: ddd define prefill [ddd_dir] [--write] [--context [ID ...]] [--mode {interactive,auto}] [--depth {light,standard,deep}] [--print] [--json]";

export function main(argv) {
  const out = (s) => process.stdout.write(s);
  let a;
  try {
    a = parseArgs(SPEC, argv);
  } catch (e) {
    if (e instanceof UsageError) { process.stderr.write(`${USAGE}\nddd define prefill: error: ${e.message}\n`); return 2; }
    throw e;
  }
  if (a.help) { out(USAGE + "\n"); return 0; }
  try {
    return run(a, out);
  } catch (e) {
    if (e instanceof ExitError) { process.stderr.write(e.message + "\n"); return e.exitCode; }
    throw e;
  }
}

function run(a, out) {
  const ws = loadWorkspace(a.ddd_dir);
  const [facts, system] = buildFacts(ws);
  const only = truthy(a.context) ? new Set(a.context) : null;
  const unknown = [...(only ?? [])].filter((x) => !facts.has(x));
  if (unknown.length) {
    throw new ExitError(`error: unknown context id(s) ${pyrepr(sortedUnique(unknown))}; known: ${pyrepr([...facts.keys()])}`);
  }
  const old = or(ws.steps.define, {});
  const mode = or(a.mode, get(old, "mode"), get(ws.manifest, "mode"), "interactive");
  const depth = or(a.depth, get(ws.manifest, "depth"), get(old, "depth"), "standard");
  const define = draftDefine(ws, facts, system, mode, depth, only);

  const written = writeBriefs(ws, facts, system, define, only);
  if (a.json) {
    out(JSON.stringify({ facts: Object.fromEntries(facts), system, define }, null, 2) + "\n");
    return 0;
  }
  const core = [...facts].filter(([, f]) => f.classification.domain === "core").map(([X]) => X);
  out(`DEFINE pre-fill — ${pystr(system.title)}: ${facts.size} context(s) (core: ${or(core.join(", "), "—")}), ${system.deployables.length} deployable(s), ` +
    `topology ${or(get(system, "topology_style"), "—")}; mode=${mode} depth=${depth}\n`);
  for (const w of system.warnings) out(`WARNING: ${w}\n`);
  if (a.write) {
    const file = path.join(ws.ddd_dir, "08-define", "define.json");
    fs.writeFileSync(file, JSON.stringify(define, null, 2) + "\n");
    const todo = define.canvases.filter((c) => JUDGEMENT_KEYS.some((k) => k in c && isTodo(c[k])) || get(c, "ubiquitous_language", []).some((t) => isTodo(get(t, "definition", "")))).length;
    out(`wrote draft ${file} (${define.canvases.length} canvases, ${todo} still contain TODO/draft markers)\n`);
  }
  const sizes = [...written].map(([p, text]) => {
    const base = path.basename(p);
    const X = base.slice(0, -3);
    return `${base} ${kb1(Buffer.byteLength(text, "utf8"))} KB` + (facts.has(X) ? ` (${or(facts.get(X).classification.domain, "?")})` : "");
  }).join("; ");
  out(`briefs → ${path.join(ws.ddd_dir, "08-define", ".prefill")}/: ${sizes}\n`);
  const [errs, warns] = lintC4(define.system_context_c4_mermaid);
  out("C4 block: " + (errs.length ? errs.map((e) => "ERROR " + e).join("; ") : "ok") + (warns.length ? " | " + warns.map((w) => "warning " + w).join("; ") : "") + "\n");
  out("next: read system.md, then one context brief at a time (core first); --print [--context ID] echoes briefs to stdout; ddd define render removes .prefill/ after a full render\n");
  if (a.echo) {
    for (const text of written.values()) out("\n" + text);
  }
  return 0;
}
