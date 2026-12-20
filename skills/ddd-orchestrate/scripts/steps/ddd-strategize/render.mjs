import fs from "node:fs";
import path from "node:path";
import { pyStr } from "../../lib/jsonschema.mjs";
import { now, writeJson } from "../../lib/manifest.mjs";

const TYPE_ORDER = { core: 0, supporting: 1, generic: 2 };
const PATTERN_ORDER = { "event-sourced-domain-model": 0, "domain-model": 1, "active-record": 2, "transaction-script": 3 };
const RICH = new Set(["domain-model", "event-sourced-domain-model"]);
const NUDGES = [[0.01, 0], [-0.01, 0], [0, 0.01], [0, -0.01], [0.01, 0.01], [-0.01, -0.01], [0.01, -0.01], [-0.01, 0.01]];

const DOC = `Render ddd/04-strategize/core-domain-chart.md from strategize.json (mermaid quadrantChart + tables).

Usage:
  ddd strategize render [<ddd-dir>] [--out PATH] [--update-json] [--styled] [--stdout]

  <ddd-dir>      workspace folder (default ./ddd)
  --out PATH     write the Markdown here (default <ddd-dir>/04-strategize/core-domain-chart.md)
  --update-json  also store the generated mermaid in strategize.json as \`chart_mermaid\` and stamp
                 \`produced_at\` (UTC, now) — so run it after the last JSON edit
  --styled       colour points by type (needs a mermaid with point styling; default = plain points)
  --stdout       print the Markdown instead of writing it

Reads strategize.json (required) and, when present, decompose.json (names, contexts, \`wraps\`),
understand.json (system name, existing systems), discover.json (external systems) and manifest.json
(title). The derived Hand-off gives each bounded context the type and pattern of its *most demanding*
hosted subdomain (core > supporting > generic; event-sourced > domain-model > active-record >
transaction-script — implementation-patterns.md §4); generic or bought subdomains hosted inside a
built context are adapters ("ACL inside <context> around <vendor>"), not context relationships.
Coincident chart points are nudged by at most 0.01 (0.1 on the 0–10 scale) and the nudge is noted;
the tables always show the true scores. Zero dependencies. Exit 0 = rendered, 2 = usage / IO problem.

`;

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
const minBy = (xs, order) => xs.reduce((best, v) => (best === null || order[v] < order[best] ? v : best), null);
const intersects = (a, b) => [...a].some((x) => b.has(x));

function load(file) {
  if (!fs.existsSync(file)) return null;
  return JSON.parse(fs.readFileSync(file, "utf8"));
}

function label(text, fallback) {
  let t = pyStr(or(text, fallback)).replace(/[^A-Za-z0-9 \-]+/g, " ");
  t = t.replace(/\s+/g, " ").replace(/^[ -]+|[ -]+$/g, "");
  if (!t || !/^[A-Za-z]/.test(t)) t = ("S " + t).trim();
  return t;
}

function cell(text) {
  return pyStr(text !== null && text !== undefined ? text : "").replace(/\|/g, "\\|").replace(/\n/g, " ").trim();
}

function clamp(v) {
  let x = Number(v) / 10.0;
  if (Number.isNaN(x)) x = 0.0;
  return Math.max(0.02, Math.min(0.98, x));
}

// `%.2f`: correctly rounded from the exact binary value, ties to even. toFixed picks the
// larger candidate on a tie, so 0.125 would print 0.13 where Python prints 0.12.
function fixed2(x) {
  const s = x.toFixed(2);
  const long = x.toFixed(20);
  const dot = long.indexOf(".");
  const tail = long.slice(dot + 3);
  if (!/^50*$/.test(tail)) return s;
  const truncated = long.slice(0, dot + 3);
  const last = Number(truncated[truncated.length - 1]);
  return last % 2 === 0 ? truncated : s;
}

function tokens(...texts) {
  const s = new Set();
  for (const x of texts) {
    if (!truthy(x)) continue;
    for (const t of pyStr(x).toLowerCase().match(/[a-z]{4,}/g) ?? []) s.add(t);
  }
  return s;
}

function buildMermaid(st, names, title, styled) {
  const lines = ["quadrantChart", `  title ${label("Core domain chart - " + title, "Core domain chart")}`,
    "  x-axis Low model complexity --> High model complexity",
    "  y-axis Low business differentiation --> High business differentiation",
    "  quadrant-1 Core - build a rich model", "  quadrant-2 Short-term or hidden core",
    "  quadrant-3 Generic - buy or adopt", "  quadrant-4 Supporting - suspect if complex"];
  const used = new Set();
  const points = [];
  const nudged = [];
  const cls = [...list(get(st, "classifications", []))].sort((a, b) =>
    cmp(get(TYPE_ORDER, get(a, "type"), 9), get(TYPE_ORDER, get(b, "type"), 9)) || cmp(get(a, "subdomain", ""), get(b, "subdomain", "")));
  for (const c of cls) {
    const sid = get(c, "subdomain", "");
    const x0 = clamp(get(c, "model_complexity"));
    const y0 = clamp(get(c, "business_differentiation"));
    let x = x0;
    let y = y0;
    const key = (px, py) => `${fixed2(px)},${fixed2(py)}`;
    for (const [dx, dy] of NUDGES) {
      if (!used.has(key(x, y))) break;
      x = Math.max(0.02, Math.min(0.98, x0 + dx));
      y = Math.max(0.02, Math.min(0.98, y0 + dy));
    }
    if (x !== x0 || y !== y0) nudged.push(sid);
    used.add(key(x, y));
    const klass = styled && has(TYPE_ORDER, get(c, "type")) ? `:::${get(c, "type")}` : "";
    points.push(`  ${label(names.get(sid), sid)}${klass}: [${fixed2(x)}, ${fixed2(y)}]`);
  }
  lines.push(...points);
  if (styled) {
    lines.push("  classDef core color: #c0392b, radius: 8", "  classDef supporting color: #2e86c1, radius: 6",
      "  classDef generic color: #7f8c8d, radius: 5");
  }
  return [lines.join("\n"), nudged];
}

function contextProfiles(dc, clsBySub) {
  const profiles = [];
  for (const b of list(get(dc || {}, "bounded_contexts", []))) {
    const subs = list(get(b, "subdomains", [])).filter((s) => clsBySub.has(s));
    const ctype = minBy(subs.map((s) => get(clsBySub.get(s), "type")).filter((t) => has(TYPE_ORDER, t)), TYPE_ORDER);
    const cpat = minBy(subs.map((s) => get(clsBySub.get(s), "implementation_pattern")).filter((p) => has(PATTERN_ORDER, p)), PATTERN_ORDER);
    const external = subs.filter((s) => get(clsBySub.get(s), "type") === "generic" || ["buy", "open-source"].includes(get(clsBySub.get(s), "sourcing")));
    const bought = subs.length > 0 && external.length === subs.length;
    profiles.push({ id: get(b, "id"), type: ctype, pattern: cpat, subs, bought, adapters: bought ? [] : external, wraps: or(get(b, "wraps"), []) });
  }
  return profiles;
}

function vendorOf(sid, prof, dc, un, dsc, names) {
  const ext = new Map();
  for (const e of list(get(dsc || {}, "external_systems", []))) ext.set(get(e, "id"), or(get(e, "name"), get(e, "id")));
  const sub = list(get(dc || {}, "subdomains", [])).find((s) => get(s, "id") === sid) ?? {};
  const subEvents = new Set(list(get(sub, "events", [])));
  const actors = new Set(list(get(dsc || {}, "events", [])).filter((e) => subEvents.has(get(e, "id"))).map((e) => get(e, "actor")));
  let found = sorted([...actors].filter((a) => ext.has(a))).map((a) => ext.get(a));
  if (!found.length) found = list(prof.wraps).map((w) => (ext.has(w) ? ext.get(w) : w));
  if (!found.length) {
    const toks = tokens(sid, names.get(sid), get(sub, "description"));
    found = list(get(un || {}, "existing_systems", [])).filter((s) => intersects(tokens(get(s, "name"), get(s, "role")), toks)).map((s) => get(s, "name"));
  }
  return or([...new Set(found)].map(pyStr).join(", "), "vendor not named upstream");
}

function plainWordsBlock(doc) {
  const pw = get(doc || {}, "plain_words");
  if (!isDict(pw)) return [];
  const [what, decided, assumed, riskiest] = ["what", "decided", "assumed", "riskiest"].map((k) => pyStr(or(get(pw, k), "")).trim());
  if (!(what || decided || assumed || riskiest)) return [];
  const block = ["## In plain words", ""];
  if (what) block.push(what, "");
  for (const [name, value] of [["Decided", decided], ["Assumed", assumed], ["Riskiest", riskiest]]) {
    if (value) block.push(`**${name}:** ${value}`, "");
  }
  return [...block, "---", ""];
}

const typeRank = (c) => get(TYPE_ORDER, get(c, "type"), 9);
const diffKey = (c) => -(Number(or(get(c, "business_differentiation"), 0)) || 0);
const byTypeThenDiff = (a, b) => cmp(typeRank(a), typeRank(b)) || cmp(diffKey(a), diffKey(b)) || cmp(get(a, "subdomain", ""), get(b, "subdomain", ""));
const idList = (xs) => (list(xs).length ? list(xs).map((x) => `\`${pyStr(x)}\``).join(", ") : "—");

function titleOf(mf, un) {
  const system = or(get(un || {}, "system", {}), {});
  return or(get(mf || {}, "title"), or(get(system, "name"), or(get(mf || {}, "project"), "project")));
}

function appendTo(m, [k, v]) {
  m.set(k, [...(m.get(k) ?? []), v]);
  return m;
}

const hostPairs = (b) => list(get(b, "subdomains", [])).map((s) => [s, get(b, "id")]);
const contextsBySubdomain = (dc) => list(get(dc || {}, "bounded_contexts", [])).flatMap(hostPairs).reduce(appendTo, new Map());
const namesOf = (dc) => new Map(list(get(dc || {}, "subdomains", [])).map((s) => [get(s, "id"), or(get(s, "name"), get(s, "id"))]));
const subdomainsOfType = (cls, key, value) => cls.filter((c) => get(c, key) === value).map((c) => c.subdomain);
const groupBy = (cls, key, values) => Object.fromEntries(values.map((v) => [v, subdomainsOfType(cls, key, v)]));
const classifiedPairs = (cls) => cls.filter((c) => truthy(get(c, "subdomain"))).map((c) => [c.subdomain, c]);

function classified(st, dc) {
  const cls = [...list(get(st, "classifications", []))].sort(byTypeThenDiff);
  return {
    cls,
    names: namesOf(dc),
    ctxOf: contextsBySubdomain(dc),
    byType: groupBy(cls, "type", Object.keys(TYPE_ORDER)),
    clsBySub: new Map(classifiedPairs(cls)),
  };
}

const renderContext = (st, dc, un, mf, dsc) => ({ st, dc, un, dsc, title: titleOf(mf, un), ...classified(st, dc) });

function introLines({ st, byType }) {
  return [
    `_Step 4 of 9 (\`ddd-strategize\`) · mode \`${pyStr(get(st, "mode", "?"))}\` · depth \`${pyStr(get(st, "depth", "?"))}\` · produced \`${pyStr(get(st, "produced_at", "?"))}\`_`, "",
    `**Where to invest:** core → ${idList(byType.core)}; supporting → ${idList(byType.supporting)}; generic (buy/adopt) → ${idList(byType.generic)}.`, "",
  ];
}

const textBlock = (st, key) => (truthy(get(st, key)) ? [pyStr(get(st, key)).trim(), ""] : []);

const AXES = "Axes: x = model complexity (score/10), y = business differentiation (score/10). Top-right is the core; "
  + "bottom-left is generic; a supporting subdomain far to the right is \"suspect\" (accidental complexity or a core in disguise).";
const nudgeNote = (nudged) => (nudged.length ? ` Points nudged by ≤ 0.01 for legibility (${idList(nudged)}); the table below holds the true scores.` : "");
const chartLines = (mermaid, nudged) => ["## Chart", "", "```mermaid", mermaid, "```", "", AXES + nudgeNote(nudged), ""];

const typeCell = (t) => (t === "core" ? `**${t}**` : pyStr(t));
const nameCell = (rc, sid) => cell(rc.names.has(sid) ? rc.names.get(sid) : sid);

function decisionCells(c) {
  return `${cell(get(c, "business_differentiation"))} | ${cell(get(c, "model_complexity"))} | ${cell(or(get(c, "evolution"), "—"))} | `
    + `${cell(get(c, "sourcing"))} | ${cell(get(c, "implementation_pattern"))} | ${cell(get(c, "investment"))}`;
}

function classificationRow(rc, c) {
  const sid = get(c, "subdomain", "");
  return `| ${nameCell(rc, sid)} (\`${pyStr(sid)}\`) | ${typeCell(get(c, "type", ""))} | ${decisionCells(c)} | ${idList(rc.ctxOf.get(sid) ?? [])} |`;
}

function classificationLines(rc) {
  return [
    "## Classifications", "",
    "| Subdomain | Type | Diff | Cplx | Evolution | Sourcing | Pattern | Investment | Context(s) |", "|---|---|---|---|---|---|---|---|---|",
    ...rc.cls.map((c) => classificationRow(rc, c)),
  ];
}

const goalNames = (goals) => (goals.length ? goals.map(pyStr).join(", ") : "none apply");
const goalsNote = (c) => (Array.isArray(get(c, "goal_ids")) ? ` · _Goals:_ ${goalNames(get(c, "goal_ids"))}` : "");
const evolutionNote = (c) => (truthy(get(c, "evolution_rationale")) ? ` · _Evolution:_ ${cell(get(c, "evolution_rationale"))}` : "");
const patternCell = (hasPattern, c) => (hasPattern ? ` ${cell(or(get(c, "chart_pattern"), "—"))} |` : "");

function rationaleRow(hasPattern, c) {
  const rat = cell(get(c, "rationale")) + goalsNote(c) + evolutionNote(c);
  return `| \`${pyStr(get(c, "subdomain"))}\` | ${rat} | ${cell(or(get(c, "future_direction"), "—"))} |` + patternCell(hasPattern, c);
}

function rationaleLines({ cls }) {
  const hasPattern = cls.some((c) => truthy(get(c, "chart_pattern")));
  return [
    "", "## Rationale and future direction", "",
    "| Subdomain | Rationale | Future direction |" + (hasPattern ? " Chart pattern |" : ""),
    "|---|---|---|" + (hasPattern ? "---|" : ""),
    ...cls.map((c) => rationaleRow(hasPattern, c)),
  ];
}

const INVESTMENT_RULE = "Rule: the best people and the modelling time go to the core; supporting subdomains stay simple; generic subdomains get integration effort only.";

function derivedInvestment(cls) {
  const inv = groupBy(cls, "investment", ["high", "medium", "low"]);
  return [`High: ${idList(inv.high)}. Medium: ${idList(inv.medium)}. Low: ${idList(inv.low)}.`, "", INVESTMENT_RULE, ""];
}

function investmentLines({ st, cls }) {
  const summary = textBlock(st, "investment_summary");
  return ["", "## Investment", "", ...(summary.length ? summary : derivedInvestment(cls))];
}

const BET_NOTES = [["risk", " · _Risk:_ ", cell], ["validate_by", " · _Validate by:_ ", cell], ["subdomains", " · _Subdomains:_ ", idList]];
const betNotes = (b) => BET_NOTES.filter(([key]) => truthy(get(b, key))).map(([key, prefix, show]) => prefix + show(get(b, key))).join("");
const betLine = (b) => `- **${pyStr(get(b, "id"))}** — ${cell(get(b, "text"))}` + betNotes(b);

function betLines({ st }) {
  const bets = get(st, "bets", []);
  return ["## Bets", "", ...(truthy(bets) ? [] : ["_None recorded._"]), ...list(bets).map(betLine)];
}

const purposeRow = (c) => `| \`${pyStr(get(c, "subdomain"))}\` | ${cell(or(get(c, "purpose_alignment"), "—"))} | ${pyStr(get(c, "type"))} |`;

function purposeLines({ cls }) {
  const shown = cls.some((c) => truthy(get(c, "purpose_alignment")));
  return shown ? ["", "## Purpose alignment", "", "| Subdomain | Quadrant | Type |", "|---|---|---|", ...cls.map(purposeRow)] : [];
}

const wardleyLines = ({ st }) => (truthy(get(st, "wardley_narrative")) ? ["", "## Wardley narrative", "", pyStr(get(st, "wardley_narrative")).trim()] : []);
const deprecatedRow = (d) => `- \`${pyStr(or(get(d, "id"), get(d, "subdomain")))}\` — ${cell(get(d, "reason"))}`;
const deprecatedLines = ({ st }) => (truthy(get(st, "deprecated")) ? ["", "## Deprecated", "", ...list(get(st, "deprecated")).map(deprecatedRow)] : []);
const orNone = (rows) => (rows.length ? rows : ["_None._"]);
const assumptionRow = (a) => `- **${pyStr(get(a, "id"))}** (${pyStr(get(a, "confidence"))}) — ${cell(get(a, "text"))}`;
const blockingText = (q) => (truthy(get(q, "blocking")) ? "yes" : "no");
const questionRow = (q) => `- **${pyStr(get(q, "id"))}** — ${cell(get(q, "text"))} _(blocking: ${blockingText(q)}; owner: ${pyStr(or(get(q, "owner"), "unassigned"))})_`;

function recordLines({ st }) {
  return [
    "", "## Assumptions", "", ...orNone(list(get(st, "assumptions", [])).map(assumptionRow)),
    "", "## Open questions", "", ...orNone(list(get(st, "open_questions", [])).map(questionRow)),
  ];
}

const downstreamRow = (n) => `- **${pyStr(get(n, "id"))}** → ${list(or(get(n, "for"), [])).map(pyStr).join(", ")} (${pyStr(or(get(n, "kind"), "other"))}): ${cell(get(n, "text"))}`;
const downstreamLines = ({ st }) => (truthy(get(st, "notes_for_downstream")) ? ["", "## Notes for downstream", "", ...list(get(st, "notes_for_downstream")).map(downstreamRow)] : []);

const adapterText = (rc, p) => p.adapters.map((s) => `\`${pyStr(s)}\` ${pyStr(get(rc.clsBySub.get(s), "implementation_pattern"))}`).join(", ");

function patternText(rc, p) {
  const adapters = adapterText(rc, p);
  return `\`${pyStr(p.id)}\` (${pyStr(or(p.pattern, "—"))}` + (adapters ? `; adapters: ${adapters}` : "") + ")";
}

const typeText = (p) => `\`${pyStr(p.id)}\` = ${pyStr(or(p.type, "—"))}` + (p.adapters.length ? ` (hosts ${idList(p.adapters)} as an adapter)` : "");
const aclLines = (rc, p) => p.adapters.map((s) => `ACL inside \`${pyStr(p.id)}\` around ${vendorOf(s, p, rc.dc, rc.un, rc.dsc, rc.names)} (\`${pyStr(s)}\`)`);
const isBoughtUpstream = (profById, r) => truthy(get(profById.get(get(r, "upstream")) ?? {}, "bought"));
const isBuiltDownstream = (profById, r) => profById.has(get(r, "downstream")) && !profById.get(get(r, "downstream")).bought;
const relationText = (r) => `\`${pyStr(get(r, "upstream"))}\` → \`${pyStr(get(r, "downstream"))}\` (${pyStr(get(r, "id"))})`;

function genericUpstreams(rc, profs) {
  const profById = new Map(profs.map((p) => [p.id, p]));
  return list(get(rc.dc || {}, "relationships", []))
    .filter((r) => isBoughtUpstream(profById, r) && isBuiltDownstream(profById, r))
    .map(relationText);
}

const joinedOr = (xs, sep, empty) => (xs.length ? xs.join(sep) : empty);

function connectLine(rc, profs) {
  const genericUp = genericUpstreams(rc, profs);
  const adapters = profs.flatMap((p) => aclLines(rc, p));
  return "- `ddd-connect`: integration effort follows investment — protect the core with an anticorruption layer where a bought/generic context is upstream of a built one"
    + (genericUp.length ? `: ${genericUp.join("; ")}` : " (none in this context map)") + ". Adapters inside built contexts (an ACL around the vendor, not a context relationship): "
    + joinedOr(adapters, "; ", "none") + ".";
}

function codeLine(rc, profs) {
  const rich = profs.filter((p) => RICH.has(p.pattern)).map((p) => patternText(rc, p));
  const simple = profs.filter((p) => !RICH.has(p.pattern)).map((p) => patternText(rc, p));
  return "- `ddd-code`: aggregates only for contexts on a domain model: " + joinedOr(rich, ", ", "none") + ". Application services and a `design.md` only: " + joinedOr(simple, ", ", "none") + ".";
}

function handoffLines(rc) {
  const profs = contextProfiles(rc.dc, rc.clsBySub);
  return [
    "", "## Hand-off", "",
    connectLine(rc, profs),
    `- \`ddd-organise\`: the core (${idList(rc.byType.core)}) gets the strongest, most stable team; generic contexts need integrators only.`,
    "- `ddd-define`: strategic classification per context (a context takes its most demanding subdomain): " + joinedOr(profs.map(typeText), "; ", "—") + ".",
    codeLine(rc, profs), "",
  ];
}

const tableLines = (rc) => [...classificationLines(rc), ...rationaleLines(rc), ...investmentLines(rc), ...betLines(rc)];
const appendixLines = (rc) => [...purposeLines(rc), ...wardleyLines(rc), ...deprecatedLines(rc), ...recordLines(rc), ...downstreamLines(rc), ...handoffLines(rc)];

function documentLines(rc, [mermaid, nudged]) {
  return [
    `# Core domain chart — ${pyStr(rc.title)}`, "", ...plainWordsBlock(rc.st),
    ...introLines(rc), ...textBlock(rc.st, "summary"), ...chartLines(mermaid, nudged), ...tableLines(rc), ...appendixLines(rc),
  ];
}

function renderDocument(rc, styled) {
  const chart = buildMermaid(rc.st, rc.names, rc.title, styled);
  return [documentLines(rc, chart).join("\n"), chart[0]];
}

export function render(st, dc, un, mf, dsc, styled) {
  return renderDocument(renderContext(st, dc, un, mf, dsc), styled);
}

export function main(argv) {
  const args = argv.filter((a) => !a.startsWith("--"));
  const flags = argv.filter((a) => a.startsWith("--"));
  if (argv.includes("-h") || argv.includes("--help")) {
    process.stdout.write(DOC);
    return 0;
  }
  let ddd = args.length ? args[0] : "ddd";
  let outPath = null;
  if (argv.includes("--out")) {
    const i = argv.indexOf("--out");
    outPath = i + 1 < argv.length ? argv[i + 1] : null;
    if (outPath !== null && args.includes(outPath)) {
      args.splice(args.indexOf(outPath), 1);
      ddd = args.length ? args[0] : "ddd";
    }
  }
  const stPath = path.join(ddd, "04-strategize", "strategize.json");
  let st;
  let dc;
  let un;
  let dsc;
  let mf;
  try {
    st = load(stPath);
    if (st === null) {
      err(`ddd strategize render: ${stPath} not found`);
      return 2;
    }
    dc = load(path.join(ddd, "03-decompose", "decompose.json"));
    un = load(path.join(ddd, "01-understand", "understand.json"));
    dsc = load(path.join(ddd, "02-discover", "discover.json"));
    mf = load(path.join(ddd, "manifest.json"));
  } catch (e) {
    err(`ddd strategize render: ${e.message}`);
    return 2;
  }
  if (flags.includes("--update-json")) st.produced_at = now();
  const [md, mermaid] = render(st, dc, un, mf, dsc, flags.includes("--styled"));
  if (flags.includes("--update-json")) {
    st.chart_mermaid = mermaid;
    writeJson(stPath, st);
    out(`updated chart_mermaid and produced_at=${st.produced_at} in ${path.resolve(stPath)}`);
  }
  if (flags.includes("--stdout")) {
    out(md);
    return 0;
  }
  outPath = or(outPath, path.join(ddd, "04-strategize", "core-domain-chart.md"));
  fs.mkdirSync(path.dirname(outPath), { recursive: true });
  fs.writeFileSync(outPath, md.endsWith("\n") ? md : md + "\n");
  out(`wrote ${path.resolve(outPath)}`);
  return 0;
}

export default main;
