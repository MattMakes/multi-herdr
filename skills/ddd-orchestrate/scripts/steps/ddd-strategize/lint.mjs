import fs from "node:fs";
import path from "node:path";
import { pyRepr, pyStr } from "../../lib/jsonschema.mjs";

const RICH = new Set(["domain-model", "event-sourced-domain-model"]);
const HISTORY_WORDS = /audit|ledger|money|monetary|refund|dispute|regulat|complian|temporal|as of|history|analytic|replay|reconstruct|forensic|machine learning|\bML\b/i;
const NO_GOAL = /no goal|outside the software|not tied to a goal/i;

const DOC = `Semantic lint for ddd/04-strategize/strategize.json (the checks ddd validate does not make).

Usage:
  ddd strategize lint [<ddd-dir>]

Errors (exit 1) mirror the ddd validate gate: missing/invalid file, unclassified or unknown or
duplicated subdomains, scores outside 0-10. Everything else is a WARN (exit 0): type vs scores,
core count (minority; decisive cores vs manifest scale_target.teams), sourcing vs type/evolution,
pattern vs type/complexity, investment vs type, rationale tied to a goal, event sourcing justified,
missing evolution/future_direction/bets at standard+ depth, chart_mermaid.

Structured keys win over prose when present (both additive, per classification):
  goal_ids: ["G1", …]      understand goal ids this subdomain moves; [] means "no goal applies"
  history_is_asset: bool   true is what justifies event-sourced-domain-model
Without them the prose is read: a goal is \`G<n>\` or one of "no goal" / "outside the software" /
"not tied to a goal"; an event-sourcing need is one of HISTORY_WORDS below.
Fix errors; either fix warnings or record why you kept the decision. Zero dependencies.

`;

const out = (s) => process.stdout.write(s + "\n");

const isDict = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
const has = (o, k) => isDict(o) && Object.prototype.hasOwnProperty.call(o, k);
const get = (o, k, dflt = null) => (has(o, k) ? (o[k] === undefined ? null : o[k]) : dflt);
const truthy = (v) => !(v === null || v === undefined || v === false || v === 0 || v === "" ||
  (Array.isArray(v) && v.length === 0) || (isDict(v) && Object.keys(v).length === 0));
const or = (a, b) => (truthy(a) ? a : b);
const list = (v) => (Array.isArray(v) ? v : []);
const cmp = (a, b) => (a < b ? -1 : a > b ? 1 : 0);
const sorted = (xs) => [...xs].sort(cmp);
const num = (v) => (typeof v === "number" && Number.isFinite(v) ? v : null);
// len() of a str counts code points, not UTF-16 units.
const strLen = (s) => [...pyStr(s)].length;

function load(file) {
  if (!fs.existsSync(file)) return null;
  return JSON.parse(fs.readFileSync(file, "utf8"));
}

function attempt(run, onError) { try { return run(); } catch (e) { return onError(e); } }

function fail(text) {
  out(text);
  return { rc: 1 };
}

function failStderr(e) {
  process.stderr.write(`error: ${e.message}\n`);
  return { rc: 1 };
}

function readStrategize(stPath) {
  const read = attempt(() => ({ value: load(stPath) }), (e) => fail(`ERROR invalid JSON in ${stPath}: ${e.message}`));
  return read.value === null ? fail(`ERROR ${stPath} not found`) : read;
}

const loadOrEmpty = (ddd, ...parts) => or(load(path.join(ddd, ...parts)), {});

function loadUpstream(ddd) {
  return {
    dc: loadOrEmpty(ddd, "03-decompose", "decompose.json"),
    un: loadOrEmpty(ddd, "01-understand", "understand.json"),
    mf: loadOrEmpty(ddd, "manifest.json"),
  };
}

const readUpstream = (ddd) => attempt(() => loadUpstream(ddd), failStderr);

const issue = (cond, level, text) => (cond ? [[level, text]] : []);
const isCore = (c) => get(c, "type") === "core";
const scoreOf = (c, key) => or(num(get(c, key)), 0);
const isDecisive = (c) => isCore(c) && scoreOf(c, "business_differentiation") >= 8 && scoreOf(c, "model_complexity") >= 8;
const subdomainsWhere = (cls, keep) => cls.filter(keep).map((c) => c.subdomain);

function teamsOf(mf, un) {
  const teams = get(or(get(mf, "scale_target"), or(get(un, "scale_target"), {})), "teams");
  return typeof teams === "boolean" ? Number(teams) : teams;
}

function contextOf(st, { dc, un, mf }, cls) {
  return {
    st,
    cls,
    depth: get(st, "depth", "standard"),
    teams: teamsOf(mf, un),
    ids: cls.map((c) => get(c, "subdomain")),
    known: list(get(dc, "subdomains", [])).map((s) => get(s, "id")),
    goalIds: new Set(list(get(un, "goals", [])).map((g) => get(g, "id"))),
    cores: subdomainsWhere(cls, isCore),
    decisive: subdomainsWhere(cls, isDecisive),
  };
}

const errorEach = (items, text) => items.map((s) => ["ERROR", text(pyStr(s))]);
const isUnknown = (known) => (s) => known.length > 0 && !known.includes(s);
const isRepeated = (ids) => (s) => ids.filter((x) => x === s).length > 1;

function membershipIssues({ ids, known }) {
  return [
    ...errorEach(known.filter((s) => !ids.includes(s)), (s) => `subdomain '${s}' from decompose.json is not classified`),
    ...errorEach(ids.filter(isUnknown(known)), (s) => `classified '${s}' is not a subdomain in decompose.json`),
    ...errorEach([...new Set(ids)].filter(isRepeated(ids)), (s) => `subdomain '${s}' classified more than once`),
  ];
}

function coreCountIssues({ cls, cores }) {
  const n = cls.length;
  return [
    ...issue(!cores.length, "WARN", "no core subdomain — allowed only if the differentiation lies outside the software; say so in assumptions"),
    ...issue(cores.length > Math.max(2, Math.floor(n / 2)), "WARN",
      `${cores.length} of ${n} subdomains are core — core should be the minority; demote by differentiation rank and log each demotion`),
  ];
}

function coreListIssues({ st, cores }) {
  const cd = get(st, "core_domains", []);
  return issue(JSON.stringify(sorted(list(cd))) !== JSON.stringify(sorted(cores)), "WARN",
    `core_domains ${pyRepr(cd)} != subdomains typed core ${pyRepr(cores)} — set core_domains = ${pyRepr(sorted(cores))}`);
}

const isForOrganise = (x) => list(or(get(x, "for"), [])).includes("organise");
const hasTooFewTeams = ({ teams, decisive }) => Number.isInteger(teams) && teams > 0 && decisive.length > teams;

function decisiveIssues(ctx) {
  const owned = list(or(get(ctx.st, "notes_for_downstream"), [])).some(isForOrganise);
  return issue(hasTooFewTeams(ctx), owned ? "NOTE" : "WARN",
    `${ctx.decisive.length} decisive cores ${pyRepr(ctx.decisive)} but scale_target.teams = ${ctx.teams} — one core per stream-aligned team is the healthy shape: ` +
    "demote one (log the assumption) or say which team owns both in a notes_for_downstream entry for organise");
}

const BOUGHT = new Set(["buy", "open-source"]);
const NOT_BUILT = new Set(["buy", "outsource"]);

function lacksHistory(k) {
  return k.pat === "event-sourced-domain-model" && (k.hia === false || (k.hia === null && !HISTORY_WORDS.test(k.prose)));
}

const historyGap = (k) => (k.hia === false ? "false" : "unset and the rationale names no audit/money/temporal/analytics need");

function hasUnlinkedRationale(k) {
  const text = pyStr(k.rat);
  return k.gids === null && k.ratLen >= 40 && k.goalIds.size > 0 && !/\bG\d+\b/.test(text) && !NO_GOAL.test(text);
}

const SCORE_RULES = [
  { level: "WARN", when: (k) => k.t === "core" && k.d < 6, text: (k) => `${k.sid}: core with differentiation ${pyStr(k.d)} — core needs >= 7 (or 6 with complexity >= 6 and a goal); re-score or demote to supporting` },
  { level: "WARN", when: (k) => k.t === "generic" && k.d > 4, text: (k) => `${k.sid}: generic with differentiation ${pyStr(k.d)} — if customers pick us for this it is not generic` },
  { level: "WARN", when: (k) => k.t === "supporting" && k.d >= 8, text: (k) => `${k.sid}: supporting with differentiation ${pyStr(k.d)} — core in disguise? promote or lower the score` },
  { level: "WARN", when: (k) => k.t === "supporting" && k.x >= 8, text: (k) => `${k.sid}: supporting with complexity ${pyStr(k.x)} — suspect supporting: accidental complexity to reduce, or a hidden core` },
  { level: "NOTE", when: (k) => k.t === "core" && k.x <= 3, text: (k) => `${k.sid}: core with complexity ${pyStr(k.x)} — short-term or hidden core; keep the architecture light and name the next core in future_direction` },
];

const SOURCING_RULES = [
  { level: "WARN", when: (k) => k.t === "core" && NOT_BUILT.has(k.src), text: (k) => `${k.sid}: core sourced as ${k.src} — never buy or outsource the core; build (vendor components are fine, the model is ours)` },
  { level: "WARN", when: (k) => k.t === "generic" && k.src === "build", text: (k) => `${k.sid}: generic but sourcing=build — buy/open-source unless a constraint forbids it (say which)` },
  { level: "WARN", when: (k) => k.evo === "commodity" && k.src === "build", text: (k) => `${k.sid}: commodity evolution but sourcing=build — commodity means buy the utility` },
  { level: "WARN", when: (k) => k.evo === "genesis" && BOUGHT.has(k.src), text: (k) => `${k.sid}: genesis evolution but sourcing=${k.src} — nothing to buy yet; this is an experiment/bet` },
];

const PATTERN_RULES = [
  { level: "WARN", when: (k) => k.t === "generic" && RICH.has(k.pat), text: (k) => `${k.sid}: generic with ${k.pat} — integrate, don't model; use transaction-script glue` },
  { level: "WARN", when: (k) => k.t === "core" && k.pat === "transaction-script", text: (k) => `${k.sid}: core with transaction-script — rules will scatter; use domain-model (or active-record only if complexity <= 3)` },
  { level: "WARN", when: (k) => k.t === "core" && k.x >= 4 && k.pat === "active-record", text: (k) => `${k.sid}: core with complexity ${pyStr(k.x)} on active-record — invariants belong in an aggregate; use domain-model` },
  { level: "WARN", when: (k) => k.t === "supporting" && k.pat === "event-sourced-domain-model", text: (k) => `${k.sid}: supporting with event sourcing — over-engineering; active-record or transaction-script` },
  { level: "WARN", when: lacksHistory, text: (k) => `${k.sid}: event-sourced but history_is_asset is ${historyGap(k)} — set history_is_asset: true with the need in the rationale, or use domain-model` },
  { level: "NOTE", when: (k) => k.hia === true && k.t === "core" && k.x >= 4 && k.pat === "domain-model", text: (k) => `${k.sid}: history_is_asset is true but pattern is domain-model — event-sourced-domain-model would fit; otherwise set history_is_asset: false` },
  { level: "WARN", when: (k) => BOUGHT.has(k.src) && RICH.has(k.pat), text: (k) => `${k.sid}: sourcing=${k.src} with ${k.pat} — you do not model a vendor's problem` },
];

const INVESTMENT_RULES = [
  { level: "WARN", when: (k) => k.t === "core" && k.inv === "low", text: (k) => `${k.sid}: core with low investment — the core gets the best people and the modelling time` },
  { level: "WARN", when: (k) => k.t === "generic" && k.inv === "high", text: (k) => `${k.sid}: generic with high investment — integration only` },
];

const RATIONALE_RULES = [
  { level: "WARN", when: (k) => k.ratLen < 40, text: (k) => `${k.sid}: rationale too thin (${k.ratLen} chars) — name the goal (or that none applies), the alternative the customer has today (or 'no alternative known') and the rule that fired` },
  { level: "WARN", when: (k) => k.badGoals.length > 0, text: (k) => `${k.sid}: goal_ids ${pyRepr(k.badGoals)} are not understand goals ${pyRepr(sorted(k.goalIds))}` },
  { level: "WARN", when: (k) => !Array.isArray(k.gids) && k.gids !== null, text: (k) => `${k.sid}: goal_ids must be a list of goal ids ([] = no goal applies), got ${pyRepr(k.gids)}` },
  { level: "WARN", when: hasUnlinkedRationale, text: (k) => `${k.sid}: rationale does not reference an understand goal (G1, G2, …) — add goal_ids: ["G1"] (or [] for none), or say 'no goal applies' in the rationale` },
];

const DEPTH_RULES = [
  { level: "WARN", when: (k) => has(k.c, "evolution_rationale") && typeof get(k.c, "evolution_rationale") !== "string", text: (k) => `${k.sid}: evolution_rationale must be a string` },
  { level: "WARN", when: (k) => k.depth !== "light" && !truthy(k.evo), text: (k) => `${k.sid}: evolution missing (required at depth ${pyStr(k.depth)})` },
  { level: "WARN", when: (k) => k.depth !== "light" && !k.future.trim(), text: (k) => `${k.sid}: future_direction missing (required at depth ${pyStr(k.depth)})` },
];

const RULES = [...SCORE_RULES, ...SOURCING_RULES, ...PATTERN_RULES, ...INVESTMENT_RULES, ...RATIONALE_RULES, ...DEPTH_RULES];

function kindFacts(c) {
  return {
    c,
    sid: pyStr(get(c, "subdomain")),
    t: get(c, "type"),
    d: get(c, "business_differentiation"),
    x: get(c, "model_complexity"),
    src: get(c, "sourcing"),
    pat: get(c, "implementation_pattern"),
    inv: get(c, "investment"),
    evo: get(c, "evolution"),
  };
}

const badGoalsOf = (gids, goalIds) => (Array.isArray(gids) ? gids.filter((g) => goalIds.size > 0 && !goalIds.has(g)) : []);

function proseFacts(c) {
  const rat = or(get(c, "rationale"), "");
  const future = pyStr(or(get(c, "future_direction"), ""));
  return { rat, future, prose: pyStr(rat) + " " + future, ratLen: strLen(rat) };
}

function goalFacts({ depth, goalIds }, c) {
  const gids = get(c, "goal_ids");
  return { depth, goalIds, gids, hia: get(c, "history_is_asset"), badGoals: badGoalsOf(gids, goalIds) };
}

const SCORES = ["business_differentiation", "model_complexity"];
const isBadScore = (v) => num(v) === null || v < 0 || v > 10;

function scoreErrors(c, sid) {
  return SCORES.filter((name) => isBadScore(get(c, name))).map((name) => ["ERROR", `${sid}: ${name} must be a number 0-10 (got ${pyRepr(get(c, name))})`]);
}

const ruleIssues = (k) => RULES.filter((rule) => rule.when(k)).map((rule) => [rule.level, rule.text(k)]);
const isScored = (c) => SCORES.every((name) => num(get(c, name)) !== null);

function classificationIssues(ctx, c) {
  const sid = pyStr(get(c, "subdomain"));
  const rules = isScored(c) ? ruleIssues({ ...kindFacts(c), ...proseFacts(c), ...goalFacts(ctx, c) }) : [];
  return [...scoreErrors(c, sid), ...rules];
}

function mentionsDecompose(i) {
  return typeof i === "string" ? i.includes("decompose") : isDict(i) ? has(i, "decompose") : list(i).includes("decompose");
}

const isQuadrantChart = (cm) => truthy(cm) && pyStr(cm).trimStart().startsWith("quadrantChart");

function documentIssues({ st, depth }) {
  return [
    ...issue(depth !== "light" && !truthy(get(st, "bets")), "WARN", "bets is empty — record at least one big bet (or state that there is none and why)"),
    ...issue(!isQuadrantChart(get(st, "chart_mermaid", "")), "WARN", "chart_mermaid missing or not a quadrantChart — run ddd strategize render <ddd-dir> --update-json"),
    ...issue(!list(get(st, "inputs", [])).some(mentionsDecompose), "WARN", "inputs does not list ddd/03-decompose/decompose.json"),
  ];
}

function lintIssues(ctx) {
  return [
    ...membershipIssues(ctx),
    ...coreCountIssues(ctx),
    ...coreListIssues(ctx),
    ...decisiveIssues(ctx),
    ...ctx.cls.flatMap((c) => classificationIssues(ctx, c)),
    ...documentIssues(ctx),
  ];
}

const LEVELS = [["ERROR", "ERROR"], ["WARN", "WARN "], ["NOTE", "NOTE "]];
const ofLevel = (issues, level) => issues.filter(([l]) => l === level).map(([, text]) => text);

const levelLines = (issues, [level, label]) => ofLevel(issues, level).map((text) => `${label} strategize: ${text}`);

function summaryLine(issues, { cls, cores, decisive }) {
  const counts = LEVELS.map(([level]) => ofLevel(issues, level).length);
  const tail = decisive.length ? `, decisive = ${pyRepr(decisive)}` : "";
  return `lint: ${counts[0]} error(s), ${counts[1]} warning(s), ${counts[2]} note(s); ${cls.length} subdomains, core = ${pyRepr(cores)}${tail}`;
}

function report(ctx) {
  const issues = lintIssues(ctx);
  out([...LEVELS.flatMap((level) => levelLines(issues, level)), summaryLine(issues, ctx)].join("\n"));
  return ofLevel(issues, "ERROR").length ? 1 : 0;
}

const hasClassifications = (cls) => Array.isArray(cls) && cls.length > 0;

function lintClassified(st, upstream) {
  const cls = get(st, "classifications", []);
  return hasClassifications(cls) ? report(contextOf(st, upstream, cls)) : fail("ERROR classifications missing or empty").rc;
}

function lintWith(ddd, st) {
  const upstream = readUpstream(ddd);
  return upstream.rc ?? lintClassified(st, upstream);
}

function lintWorkspace(ddd) {
  const read = readStrategize(path.join(ddd, "04-strategize", "strategize.json"));
  return read.rc ?? lintWith(ddd, read.value);
}

function printHelp() {
  process.stdout.write(DOC);
  return 0;
}

const wantsHelp = (argv) => argv.includes("-h") || argv.includes("--help");

export function main(argv) {
  return wantsHelp(argv) ? printHelp() : lintWorkspace(argv.length ? argv[0] : "ddd");
}

export default main;
