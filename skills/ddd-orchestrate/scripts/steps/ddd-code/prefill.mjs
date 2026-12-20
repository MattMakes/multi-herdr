import fs from "node:fs";
import path from "node:path";
import { pyDumps } from "../../lib/jsonschema.mjs";
import {
  ArgError, cmpStr, fill, get, getList, helpText, isDict, loadJson, parseArgs, plen, pyFixed, pyRepr, pyStr, truthy,
} from "./_py.mjs";

const STEPS = ["understand", "discover", "decompose", "strategize", "connect", "organise", "balance", "define", "code"];
const FOLDER = Object.fromEntries(STEPS.map((s, i) => [s, `${String(i + 1).padStart(2, "0")}-${s}`]));
const PATTERN_RANK = { "transaction-script": 0, "active-record": 1, "domain-model": 2, "event-sourced-domain-model": 3 };
const TYPE_RANK = { generic: 0, supporting: 1, core: 2 };
const AGG_PATTERNS = ["domain-model", "event-sourced-domain-model"];
const SKIP_DIRS = new Set([".git", "node_modules", "bin", "obj", "dist", "build", "target", ".venv", "venv", "__pycache__", ".idea", ".vscode", "ddd"]);
const WRAP = 110;
const BRIEF_BUDGET = 15000;
const MECH_VIA = { "in-process-call": "in-process", "sync-api": "http", "async-events": "message-bus", "shared-db": "db", batch: "file" };
const INITIATES = ["command", "event"];
const DOC_FILES = ["README.md", "README.rst", "README.txt", "CONTEXT.md", "CLAUDE.md", "AGENTS.md"];
const LANG_HINTS = [
  [/\btypescript\b|\bnode\.js\b|\bnodejs\b|\bdeno\b|\bnestjs\b/, "typescript"], [/\bjavascript\b/, "javascript"],
  [/\bpython\b|\bfastapi\b|\bdjango\b/, "python"], [/\bgolang\b|\bgo\s+1\.\d|\bin\s+go\b/, "go"],
  [/\bkotlin\b|\bktor\b/, "kotlin"], [/\bjava\b|\bspring[ -]?boot\b|\bquarkus\b/, "java"],
  [/c#|\bcsharp\b|\.net\b|\bdotnet\b/, "csharp"], [/\brust\b/, "rust"], [/\bruby\b|\brails\b/, "ruby"],
  [/\belixir\b/, "elixir"], [/\bphp\b|\blaravel\b/, "php"], [/\bswift\b/, "swift"],
];
const FW_HINTS = [
  [/\bnestjs\b/, "nestjs"], [/\bnext\.?js\b/, "nextjs"], [/\bfastify\b/, "fastify"], [/\bexpress\.?js\b/, "express"],
  [/\bhono\b/, "hono"], [/\bfastapi\b/, "fastapi"], [/\bdjango\b/, "django"], [/\bflask\b/, "flask"],
  [/\bspring[ -]?boot\b|\bspringframework\b/, "spring-boot"], [/\bquarkus\b/, "quarkus"], [/\bmicronaut\b/, "micronaut"],
  [/\bktor\b/, "ktor"], [/\basp\.net\b/, "asp.net-core"], [/\bgin-gonic\b/, "gin"], [/\blabstack\/echo\b/, "echo"],
  [/\bgo-chi\b/, "chi"], [/\bgofiber\b/, "fiber"], [/\brails\b/, "rails"], [/\bphoenix\b/, "phoenix"], [/\blaravel\b/, "laravel"],
];

const S = pyStr;

function pascal(s) {
  return pyStr(s ?? "").split(/[^A-Za-z0-9]+/).filter((w) => w).map((w) => w.slice(0, 1).toUpperCase() + w.slice(1)).join("");
}

function snake(s) {
  return pyStr(s ?? "").toLowerCase().replace(/[^a-z0-9]+/g, "_").replace(/^_+|_+$/g, "");
}

function cleanName(s) {
  let t = pyStr(s ?? "").replace(/\([^)]*\)/g, "");
  t = t.split(/\s+[—–-]\s+|:\s|\s+—\s+/)[0];
  return t.replace(/\s+/g, " ").trim();
}

function nowIso() {
  return new Date().toISOString().replace(/\.\d{3}Z$/, "Z");
}

function byId(items, key = "id") {
  const m = new Map();
  for (const x of items ?? []) {
    if (isDict(x) && get(x, key) !== null) m.set(get(x, key), x);
  }
  return m;
}

function uniq(seq) {
  const out = [];
  const seen = new Set();
  for (const x of seq) {
    if (!seen.has(x)) {
      seen.add(x);
      out.push(x);
    }
  }
  return out;
}

function wrap(text, indent = "  ") {
  return fill(pyStr(text).replace(/\s+/g, " "), WRAP, indent);
}

function maxBy(items, rank) {
  let best = null;
  let bestRank = -Infinity;
  for (const it of items) {
    const r = rank[it] ?? -1;
    if (best === null || r > bestRank) {
      best = it;
      bestRank = r;
    }
  }
  return best;
}

function intersects(a, b) {
  const s = new Set(b);
  return a.some((x) => s.has(x));
}

function isFile(p) {
  try { return fs.statSync(p).isFile(); } catch { return false; }
}

function isDir(p) {
  try { return fs.statSync(p).isDirectory(); } catch { return false; }
}

function exists(p) {
  return fs.existsSync(p);
}

function loadWorkspace(dddDirIn) {
  const dddDir = path.resolve(dddDirIn);
  const projectRoot = path.dirname(dddDir);
  const rel = path.relative(projectRoot, dddDir) || ".";
  const A = {};
  const inputs = [];
  const missing = [];
  const manifest = loadJson(path.join(dddDir, "manifest.json"));
  if (truthy(manifest)) inputs.push(`${rel}/manifest.json`);
  for (const s of STEPS) {
    const d = loadJson(path.join(dddDir, FOLDER[s], `${s}.json`));
    if (d !== null) {
      A[s] = d;
      if (s !== "code") inputs.push(`${rel}/${FOLDER[s]}/${s}.json`);
    } else if (s !== "code") {
      missing.push(s);
    }
  }
  if (exists(path.join(dddDir, "glossary.md"))) inputs.push(`${rel}/glossary.md`);
  for (const c of getList(A.define ?? {}, "canvases")) {
    const cp = get(c, "canvas_path");
    if (truthy(cp) && exists(path.resolve(projectRoot, S(cp)))) inputs.push(cp);
  }
  const docs = {};
  for (const fn of DOC_FILES) {
    const p = path.join(projectRoot, fn);
    if (isFile(p)) {
      try {
        docs[fn] = [...fs.readFileSync(p, "utf8")].slice(0, 12000).join("");
      } catch {
      }
    }
  }
  return { ddd_dir: dddDir, project_root: projectRoot, rel, manifest: truthy(manifest) ? manifest : {}, A, inputs, missing, docs };
}

function* walk(root, maxDepth = 3) {
  root = root.replace(/\/+$/, "");
  const base = (root.match(/\//g) || []).length;
  const visit = function* (dp) {
    let entries;
    try { entries = fs.readdirSync(dp, { withFileTypes: true }); } catch { return; }
    entries.sort((a, b) => cmpStr(a.name, b.name));
    let dns = entries.filter((e) => e.isDirectory()).map((e) => e.name);
    const fns = entries.filter((e) => !e.isDirectory()).map((e) => e.name);
    dns = dns.filter((d) => !SKIP_DIRS.has(d) && !d.startsWith("."));
    if ((dp.match(/\//g) || []).length - base >= maxDepth) dns = [];
    yield [dp, fns];
    for (const d of dns) yield* visit(path.join(dp, d));
  };
  yield* visit(root);
}

function detectRepo(root) {
  const info = { root, language: null, framework: null, orm: null, bus: null, test_framework: null, evidence: [], src_dirs: [], test_dirs: [], hint: null };
  const has = (...p) => exists(path.join(root, ...p));
  const text = (...p) => {
    try { return fs.readFileSync(path.join(root, ...p), "utf8"); } catch { return ""; }
  };
  const pick = (hay, table) => {
    for (const [needle, label] of table) {
      const hit = typeof hay === "string" ? hay.includes(needle) : Object.prototype.hasOwnProperty.call(hay, needle);
      if (hit) return label;
    }
    return null;
  };

  if (has("package.json")) {
    const pkg = loadJson(path.join(root, "package.json")) ?? {};
    const deps = { ...(get(pkg, "dependencies") ?? {}), ...(get(pkg, "devDependencies") ?? {}) };
    info.language = has("tsconfig.json") || Object.prototype.hasOwnProperty.call(deps, "typescript") ? "typescript" : "javascript";
    info.evidence.push("package.json" + (has("tsconfig.json") ? " + tsconfig.json" : ""));
    info.framework = pick(deps, [["@nestjs/core", "nestjs"], ["next", "nextjs"], ["fastify", "fastify"], ["express", "express"], ["hono", "hono"], ["koa", "koa"]]);
    info.orm = pick(deps, [["@prisma/client", "prisma"], ["prisma", "prisma"], ["typeorm", "typeorm"], ["drizzle-orm", "drizzle"], ["@mikro-orm/core", "mikro-orm"], ["knex", "knex"], ["sequelize", "sequelize"], ["mongoose", "mongoose"], ["pg", "pg"]]);
    info.bus = pick(deps, [["kafkajs", "kafka"], ["amqplib", "rabbitmq"], ["@aws-sdk/client-sqs", "sqs"], ["nats", "nats"]]);
    info.test_framework = pick(deps, [["vitest", "vitest"], ["jest", "jest"], ["mocha", "mocha"]]) ?? "node:test";
  } else if (has("pyproject.toml") || has("requirements.txt") || has("setup.py") || has("setup.cfg")) {
    const hay = (text("pyproject.toml") + text("requirements.txt") + text("setup.py") + text("setup.cfg")).toLowerCase();
    info.language = "python";
    info.evidence.push("pyproject.toml/requirements.txt");
    info.framework = pick(hay, [["fastapi", "fastapi"], ["django", "django"], ["flask", "flask"], ["litestar", "litestar"]]);
    info.orm = pick(hay, [["sqlalchemy", "sqlalchemy"], ["django", "django-orm"], ["tortoise", "tortoise"], ["peewee", "peewee"], ["psycopg", "psycopg"]]);
    info.bus = pick(hay, [["aiokafka", "kafka"], ["confluent-kafka", "kafka"], ["pika", "rabbitmq"], ["celery", "celery"], ["nats", "nats"]]);
    info.test_framework = hay.includes("pytest") ? "pytest" : "unittest";
  } else if (has("go.mod")) {
    const hay = text("go.mod");
    info.language = "go";
    info.evidence.push("go.mod");
    info.framework = pick(hay, [["gin-gonic/gin", "gin"], ["labstack/echo", "echo"], ["go-chi/chi", "chi"], ["gofiber/fiber", "fiber"]]) ?? "net/http";
    info.orm = pick(hay, [["gorm.io", "gorm"], ["entgo.io", "ent"], ["jmoiron/sqlx", "sqlx"], ["jackc/pgx", "pgx"], ["sqlc", "sqlc"]]);
    info.bus = pick(hay, [["segmentio/kafka-go", "kafka"], ["IBM/sarama", "kafka"], ["nats-io", "nats"], ["ThreeDotsLabs/watermill", "watermill"], ["rabbitmq/amqp091-go", "rabbitmq"]]);
    info.test_framework = "testing" + (hay.includes("stretchr/testify") ? " + testify" : "");
  } else if (has("pom.xml") || has("build.gradle") || has("build.gradle.kts")) {
    const hay = text("pom.xml") + text("build.gradle") + text("build.gradle.kts") + text("settings.gradle.kts");
    let hasKt = hay.includes("kotlin(") || hay.includes("kotlin-");
    if (!hasKt) {
      for (const [, fns] of walk(root, 6)) {
        if (fns.some((fn) => fn.endsWith(".kt"))) { hasKt = true; break; }
      }
    }
    info.language = hasKt ? "kotlin" : "java";
    info.evidence.push("pom.xml/build.gradle");
    info.framework = pick(hay, [["spring-boot", "spring-boot"], ["quarkus", "quarkus"], ["micronaut", "micronaut"], ["ktor", "ktor"]]);
    info.orm = pick(hay, [["spring-boot-starter-data-jpa", "spring-data-jpa"], ["hibernate", "hibernate"], ["jooq", "jooq"], ["exposed", "exposed"], ["spring-jdbc", "jdbc"]]);
    info.bus = pick(hay, [["spring-kafka", "kafka"], ["kafka", "kafka"], ["spring-amqp", "rabbitmq"], ["spring-modulith", "spring-modulith-events"]]);
    info.test_framework = pick(hay, [["kotest", "kotest"], ["junit-jupiter", "junit5"], ["spring-boot-starter-test", "junit5"]]) ?? "junit5";
  } else {
    const cs = [];
    for (const [dp, fns] of walk(root, 3)) {
      for (const fn of fns) if (fn.endsWith(".csproj") || fn.endsWith(".sln")) cs.push(path.join(dp, fn));
    }
    if (cs.length) {
      const hay = cs.filter((p) => p.endsWith(".csproj")).map((p) => text(path.relative(root, p))).join("");
      info.language = "csharp";
      info.evidence.push(path.relative(root, cs[0]));
      info.framework = hay.includes("Microsoft.NET.Sdk.Web") || hay.includes("Microsoft.AspNetCore") ? "asp.net-core" : null;
      info.orm = pick(hay, [["Microsoft.EntityFrameworkCore", "ef-core"], ["Dapper", "dapper"], ["Marten", "marten"]]);
      info.bus = pick(hay, [["MassTransit", "masstransit"], ["Rebus", "rebus"], ["NServiceBus", "nservicebus"], ["Wolverine", "wolverine"]]);
      info.test_framework = pick(hay, [["xunit", "xunit"], ["NUnit", "nunit"], ["MSTest", "mstest"]]) ?? "xunit";
    }
  }
  info.src_dirs = ["src", "app", "apps", "packages", "services", "internal", "cmd", "pkg", "lib", "modules"].filter((d) => isDir(path.join(root, d)));
  info.test_dirs = ["tests", "test", "spec", "__tests__", "src/test"].filter((d) => isDir(path.join(root, d)));
  return info;
}

function hintStack(ws) {
  const texts = [];
  for (const c of getList(ws.A.understand ?? {}, "constraints")) {
    const kind = get(c, "kind");
    if ((kind === "technical" || kind === "other" || kind === null) && truthy(get(c, "text"))) {
      texts.push([`understand constraint ${S(get(c, "id"))}`, c.text]);
    }
  }
  const m = ws.manifest;
  for (const [label, t] of [["manifest.notes", get(m, "notes")], ["manifest.scale_target.notes", get(get(m, "scale_target") ?? {}, "notes")]]) {
    if (truthy(t)) texts.push([label, pyStr(t)]);
  }
  for (const [k, v] of Object.entries(ws.docs)) texts.push([k, v]);
  for (const [source, text] of texts) {
    const low = pyStr(text).toLowerCase();
    const langs = [];
    for (const [pat, lang] of LANG_HINTS) {
      const mm = pat.exec(low);
      if (mm) langs.push([mm.index, lang]);
    }
    if (!langs.length) continue;
    const fws = [];
    for (const [pat, fw] of FW_HINTS) {
      const mm = pat.exec(low);
      if (mm) fws.push([mm.index, fw]);
    }
    const byStart = (a, b) => a[0] - b[0] || cmpStr(a[1], b[1]);
    langs.sort(byStart);
    fws.sort(byStart);
    return { language: langs[0][1], framework: fws.length ? fws[0][1] : null, source, others: uniq(langs.slice(1).map((x) => x[1])) };
  }
  return null;
}

function suggestModulePath(language, project, ctx, deployable, multi) {
  const lang = (language || "typescript").toLowerCase();
  const proj = snake(project || "app");
  const ctxS = snake(ctx);
  const dep = deployable || "app";
  if (lang === "typescript" || lang === "javascript") return multi ? `apps/${S(dep)}/src/${S(ctx)}` : `src/${S(ctx)}`;
  if (lang === "python") return multi ? `services/${snake(dep)}/src/${proj}/${ctxS}` : `src/${proj}/${ctxS}`;
  if (lang === "go") return multi ? `services/${snake(dep)}/internal/${ctxS}` : `internal/${ctxS}`;
  if (lang === "java" || lang === "kotlin") return multi ? `${snake(dep)}/src/main/${lang}/${proj}/${ctxS}` : `src/main/${lang}/${proj}/${ctxS}`;
  if (lang === "csharp") return multi ? `src/${pascal(dep)}/${pascal(project)}.${pascal(ctx)}` : `src/${pascal(project)}.${pascal(ctx)}`;
  return `src/${S(ctx)}`;
}

function sharedPackagePath(language, project, ctx) {
  const lang = (language || "typescript").toLowerCase();
  const proj = snake(project || "app");
  const ctxS = snake(ctx);
  if (lang === "python") return `packages/${S(ctx)}/src/${proj}/${ctxS}`;
  if (lang === "go") return `pkg/${ctxS}`;
  if (lang === "java" || lang === "kotlin") return `${S(ctx)}-domain/src/main/${lang}/${proj}/${ctxS}`;
  if (lang === "csharp") return `src/${pascal(project)}.${pascal(ctx)}`;
  return `packages/${S(ctx)}/src`;
}

function mapGet(m, k) {
  return m.has(k) ? m.get(k) : null;
}

function prop(name, item) {
  return item[name];
}

function idOf(item) {
  return get(item, "id");
}

function isIn(list, x) {
  return list.includes(x);
}

function stepOf(A, step) {
  return A[step] ?? {};
}

function addParty(maps, p) {
  const target = get(p, "kind") === "external-system" ? maps.externals : maps.actors;
  return target.has(get(p, "id")) ? target : target.set(get(p, "id"), p);
}

function partyMaps(disc, conn) {
  const maps = { externals: byId(get(disc, "external_systems")), actors: byId(get(disc, "actors")) };
  getList(conn, "parties").forEach(addParty.bind(undefined, maps));
  return maps;
}

function keyedBy(key, item) {
  return [get(item, key), item];
}

function keyedMap(items, key) {
  return new Map(items.map(keyedBy.bind(undefined, key)));
}

function pairWith(value, key) {
  return [key, value];
}

function listedPairs(listKey, item) {
  return getList(item, listKey).map(pairWith.bind(undefined, get(item, "id")));
}

function reverseIndex(items, listKey) {
  return new Map(items.flatMap(listedPairs.bind(undefined, listKey)));
}

function isForCode(n) {
  return (get(n, "for") ?? []).includes("code");
}

function stepNote(step, n) {
  return [step, n];
}

function codeNotes(A, step) {
  return getList(A[step], "notes_for_downstream").filter(isForCode).map(stepNote.bind(undefined, step));
}

function hasStep(A, step) {
  return step in A;
}

function notesForCode(A) {
  return STEPS.filter(hasStep.bind(undefined, A)).flatMap(codeNotes.bind(undefined, A));
}

function flowStep(f, st) {
  return [f, st];
}

function flowSteps(f) {
  return getList(f, "steps").map(flowStep.bind(undefined, f));
}

function discoverMaps(disc, conn) {
  return {
    ...partyMaps(disc, conn), cmds: byId(get(disc, "commands")), evs: byId(get(disc, "events")),
    rms: byId(get(disc, "read_models")),
  };
}

function connectMaps(conn) {
  return {
    messages: byId(get(conn, "messages")), mechByRel: keyedMap(getList(conn, "integration_patterns"), "relationship"),
    steps: getList(conn, "flows").flatMap(flowSteps),
  };
}

function ownershipMaps(bcs, deployables) {
  return {
    depOf: reverseIndex(deployables, "contexts"), ownerOfCmd: reverseIndex(bcs, "owns_commands"),
    ownerOfEv: reverseIndex(bcs, "owns_events"),
  };
}

const BRIEF_STEPS = { disc: "discover", dec: "decompose", strat: "strategize", conn: "connect", org: "organise", dfn: "define" };

function stepEntry(A, [name, step]) {
  return [name, stepOf(A, step)];
}

function briefSteps(A) {
  const steps = Object.fromEntries(Object.entries(BRIEF_STEPS).map(stepEntry.bind(undefined, A)));
  return { ...steps, bcs: getList(steps.dec, "bounded_contexts"), deployables: getList(steps.org, "deployables") };
}

function designMaps(steps) {
  return {
    cls: keyedMap(getList(steps.strat, "classifications"), "subdomain"),
    canvases: keyedMap(getList(steps.dfn, "canvases"), "context"),
  };
}

function briefIndex(A) {
  const steps = briefSteps(A);
  return {
    ...steps, ...discoverMaps(steps.disc, steps.conn), ...designMaps(steps), ...connectMaps(steps.conn),
    existing: keyedMap(getList(stepOf(A, "code"), "contexts"), "context"), ...ownershipMaps(steps.bcs, steps.deployables),
    notesAll: notesForCode(A),
  };
}

function isViaStep(src, dst, mid, [, st]) {
  return get(st, "from") === src && get(st, "to") === dst && get(st, "message") === mid && truthy(get(st, "via"));
}

function flowVia([f, st]) {
  return [st.via, `flow ${S(get(f, "id"))} step ${S(get(st, "seq"))}`];
}

function isPairOf(src, dst, r) {
  const pair = new Set([get(r, "upstream"), get(r, "downstream")]);
  const want = new Set([src, dst]);
  return pair.size === want.size && [...want].every(pair.has.bind(pair));
}

function mechanismOf(mechByRel, r) {
  return get(mapGet(mechByRel, get(r, "id")) ?? {}, "mechanism");
}

function hasMechanismVia(mechByRel, src, dst, r) {
  return isPairOf(src, dst, r) && truthy(MECH_VIA[mechanismOf(mechByRel, r)]);
}

function mechanismVia(mechByRel, r) {
  const mech = mechanismOf(mechByRel, r);
  return [MECH_VIA[mech], `${S(get(r, "id"))} ${S(mech)}`];
}

function deployablePairVia(a, b) {
  return a === b ? ["in-process", "same deployable"] : ["message-bus", `different deployables ${S(a)} → ${S(b)}`];
}

function deployableVia(depOf, src, dst) {
  const a = mapGet(depOf, src);
  const b = mapGet(depOf, dst);
  return truthy(a) && truthy(b) ? deployablePairVia(a, b) : [null, "no flow step"];
}

function relationVia(idx, src, dst) {
  const r = getList(idx.dec, "relationships").find(hasMechanismVia.bind(undefined, idx.mechByRel, src, dst));
  return r === undefined ? deployableVia(idx.depOf, src, dst) : mechanismVia(idx.mechByRel, r);
}

function resolveVia(idx, src, dst, mid) {
  const hit = idx.steps.find(isViaStep.bind(undefined, src, dst, mid));
  return hit ? flowVia(hit) : relationVia(idx, src, dst);
}

function crossesDeployables(depOf, src, dst) {
  const a = mapGet(depOf, src);
  const b = mapGet(depOf, dst);
  return Boolean(truthy(a) && truthy(b) && a !== b);
}

function edge(idx, spec) {
  const [via, basis] = resolveVia(idx, spec.from, spec.to, spec.id);
  const cross = crossesDeployables(idx.depOf, spec.from, spec.to);
  return {
    id: spec.id, kind: spec.kind, from: spec.from, to: spec.to, via, via_basis: basis, delivery: spec.delivery,
    payload: truthy(spec.payload) ? spec.payload : [], contract: spec.contract, cross_deployable: cross,
    conflict: Boolean(cross && via === "in-process"), source: spec.source,
  };
}

function edgeCandidate(always, other, spec) {
  return { always, key: JSON.stringify([other, spec.id]), spec };
}

function isNotResponse(x) {
  return get(x, "kind") !== "response";
}

function messageSpec(m, from, to, source) {
  return {
    from, to, id: get(m, "id"), kind: get(m, "kind"), delivery: get(m, "delivery"), payload: get(m, "payload"),
    contract: get(m, "contract"), source,
  };
}

function consumedBy(cid, m) {
  return getList(m, "consumers").includes(cid);
}

function inboundMessage(cid, m) {
  return edgeCandidate(true, get(m, "producer"), messageSpec(m, get(m, "producer"), cid, "connect"));
}

function sentMessages(scope) {
  return [...scope.idx.messages.values()].filter(isNotResponse);
}

function inboundMessageCandidates(scope) {
  return sentMessages(scope).filter(consumedBy.bind(undefined, scope.cid)).map(inboundMessage.bind(undefined, scope.cid));
}

function hasId(id, x) {
  return get(x, "id") === id;
}

function isConsumer(c, [name]) {
  return name === c;
}

function isUnlistedCollaborator(mid, consumers, entry) {
  return getList(entry, "messages").some(hasId.bind(undefined, mid)) && !consumers.some(isConsumer.bind(undefined, get(entry, "collaborator")));
}

function addCanvasConsumer(mid, consumers, entry) {
  return isUnlistedCollaborator(mid, consumers, entry)
    ? [...consumers, [get(entry, "collaborator"), "define-canvas (no connect consumer row)"]] : consumers;
}

function connectConsumer(c) {
  return [c, "connect"];
}

function messageConsumers(scope, m) {
  const listed = getList(m, "consumers").map(connectConsumer);
  return getList(scope.canvas, "outbound").reduce(addCanvasConsumer.bind(undefined, get(m, "id")), listed);
}

function outboundTo(cid, m, [c, source]) {
  return edgeCandidate(true, c, messageSpec(m, cid, c, source));
}

function outboundMessage(scope, m) {
  return messageConsumers(scope, m).map(outboundTo.bind(undefined, scope.cid, m));
}

function producedBy(cid, m) {
  return get(m, "producer") === cid;
}

function outboundMessageCandidates(scope) {
  return sentMessages(scope).filter(producedBy.bind(undefined, scope.cid)).flatMap(outboundMessage.bind(undefined, scope));
}

function canvasCandidate(cid, side, entry, msg) {
  const other = get(entry, "collaborator");
  return edgeCandidate(false, other, {
    [SIDES[side].there]: other, [SIDES[side].here]: cid, id: get(msg, "id"), kind: get(msg, "kind"), delivery: null,
    payload: get(msg, "payload"), contract: get(entry, "relationship"), source: "define-canvas",
  });
}

function entryCandidates(cid, side, entry) {
  return getList(entry, "messages").filter(isNotResponse).map(canvasCandidate.bind(undefined, cid, side, entry));
}

function canvasCandidates(scope, side) {
  return getList(scope.canvas, side).flatMap(entryCandidates.bind(undefined, scope.cid, side));
}

function isNotResponseStep([, st]) {
  return isNotResponse(st);
}

function stepTouches(cid, field, [, st]) {
  return get(st, field) === cid;
}

function flowCandidate(there, [f, st]) {
  return edgeCandidate(false, get(st, there), {
    from: get(st, "from"), to: get(st, "to"), id: get(st, "message"), kind: get(st, "kind"), delivery: null,
    payload: null, contract: null, source: `flow ${S(get(f, "id"))}`,
  });
}

function flowCandidates(scope, side) {
  return scope.idx.steps.filter(isNotResponseStep).filter(stepTouches.bind(undefined, scope.cid, SIDES[side].here))
    .map(flowCandidate.bind(undefined, SIDES[side].there));
}

function admitted(state, candidate) {
  state.seen.add(candidate.key);
  state.specs.push(candidate.spec);
  return state;
}

function admit(state, candidate) {
  return candidate.always || !state.seen.has(candidate.key) ? admitted(state, candidate) : state;
}

const SIDES = {
  inbound: { here: "to", there: "from", messages: inboundMessageCandidates },
  outbound: { here: "from", there: "to", messages: outboundMessageCandidates },
};

function sideEdges(scope, side) {
  const candidates = [...SIDES[side].messages(scope), ...canvasCandidates(scope, side), ...flowCandidates(scope, side)];
  return candidates.reduce(admit, { seen: new Set(), specs: [] }).specs.map(edge.bind(undefined, scope.idx));
}

function subdomainFact(cls, s) {
  const c = mapGet(cls, s) ?? {};
  return {
    id: s, type: get(c, "type"), implementation_pattern: get(c, "implementation_pattern"),
    sourcing: get(c, "sourcing"), investment: get(c, "investment"), evolution: get(c, "evolution"),
    rationale: get(c, "rationale"),
  };
}

function subValues(subs, field) {
  return subs.map(prop.bind(undefined, field)).filter(truthy);
}

function rankedTop(values, rank) {
  return values.length ? maxBy(values, rank) : null;
}

function needsAggregates(pattern) {
  return AGG_PATTERNS.includes(pattern);
}

function resolvedFacts(subs) {
  const pats = subValues(subs, "implementation_pattern");
  const rpat = rankedTop(pats, PATTERN_RANK);
  return {
    type: rankedTop(subValues(subs, "type"), TYPE_RANK), implementation_pattern: rpat, pattern_mixed: new Set(pats).size > 1,
    sourcing: uniq(subValues(subs, "sourcing")), needs_aggregates: needsAggregates(rpat),
  };
}

function deployableFact(dep) {
  return {
    id: get(dep, "id"), name: get(dep, "name"), kind: get(dep, "kind"), data_store: get(dep, "data_store"),
    independent_deploy: get(dep, "independent_deploy"), contexts: get(dep, "contexts"),
  };
}

function teamFact(team) {
  return { id: get(team, "id"), name: get(team, "name"), type: get(team, "type") };
}

function listsContext(key, cid, item) {
  return getList(item, key).includes(cid);
}

function hostsRuntime(cid, d) {
  return (get(d, "hosts_runtime_of") ?? []).includes(cid);
}

function placementFacts(scope) {
  const { idx, cid } = scope;
  const dep = idx.deployables.find(listsContext.bind(undefined, "contexts", cid)) ?? null;
  const team = getList(idx.org, "teams").find(listsContext.bind(undefined, "owns_contexts", cid)) ?? null;
  return {
    deployable: dep ? deployableFact(dep) : null, hosted_by: idx.deployables.filter(hostsRuntime.bind(undefined, cid)).map(idOf),
    team: team ? teamFact(team) : null,
  };
}

function headFacts(scope) {
  const { bc, canvas } = scope;
  const subs = getList(bc, "subdomains").map(subdomainFact.bind(undefined, scope.idx.cls));
  return {
    context: scope.cid, name: get(bc, "name"), rationale: get(bc, "rationale"), subdomains: subs, resolved: resolvedFacts(subs),
    ...placementFacts(scope), purpose: get(canvas, "purpose"), domain_roles: getList(canvas, "domain_roles"),
    strategic_classification: get(canvas, "strategic_classification"),
  };
}

function commandFact(idx, c) {
  const cm = mapGet(idx.cmds, c) ?? {};
  return {
    id: c, name: get(cm, "name"), actor: get(cm, "actor"), actor_name: get(mapGet(idx.actors, get(cm, "actor")) ?? {}, "name"),
    actor_is_external: idx.externals.has(get(cm, "actor")), produces: getList(cm, "produces"), description: get(cm, "description"),
  };
}

function eventFact(idx, e) {
  const ev = mapGet(idx.evs, e) ?? {};
  return {
    id: e, name: get(ev, "name"), pivotal: get(ev, "pivotal", false), data: getList(ev, "data"),
    triggered_by: get(ev, "triggered_by"), sequence: get(ev, "sequence"), description: get(ev, "description"),
  };
}

function thenHere(scope, p) {
  return getList(p, "then").filter(isIn.bind(undefined, scope.ownCmds));
}

function reactsHere(scope, p) {
  return thenHere(scope, p).length > 0;
}

function reactFact(scope, p) {
  const w = get(p, "when");
  return {
    id: get(p, "id"), name: get(p, "name"), when: w, when_owned_by: mapGet(scope.idx.ownerOfEv, w), then: thenHere(scope, p),
    kind: get(p, "kind"),
  };
}

function commandOwner(idx, c) {
  return mapGet(idx.ownerOfCmd, c);
}

function ownedElsewhere(scope, c) {
  return ![null, scope.cid].includes(commandOwner(scope.idx, c));
}

function thenElsewhere(scope, p) {
  return getList(p, "then").filter(ownedElsewhere.bind(undefined, scope));
}

function feedsElsewhere(scope, p) {
  return scope.ownEvs.includes(get(p, "when")) && thenElsewhere(scope, p).length > 0;
}

function feedFact(scope, p) {
  const elsewhere = thenElsewhere(scope, p);
  return {
    id: get(p, "id"), name: get(p, "name"), when: get(p, "when"), then: elsewhere,
    in_contexts: uniq(elsewhere.map(commandOwner.bind(undefined, scope.idx))),
  };
}

function policyFacts(scope) {
  const policies = getList(scope.idx.disc, "policies");
  return {
    reacts_here: policies.filter(reactsHere.bind(undefined, scope)).map(reactFact.bind(undefined, scope)),
    feeds_elsewhere: policies.filter(feedsElsewhere.bind(undefined, scope)).map(feedFact.bind(undefined, scope)),
  };
}

function isLocalReadModel(ownCmds, asked, r) {
  return ownCmds.includes(get(r, "informs")) && !asked.has(get(r, "id"));
}

function readModelFact(r) {
  return { id: get(r, "id"), name: get(r, "name"), informs: get(r, "informs"), used_by: get(r, "used_by") };
}

function answeredReadModel(rms, e) {
  return { id: e.id, name: get(mapGet(rms, e.id) ?? {}, "name") || e.id, informs: null, used_by: e.from };
}

function hasSameId(id, r) {
  return r.id === id;
}

function addAnsweredQuery(rms, list, e) {
  return list.some(hasSameId.bind(undefined, e.id)) ? list : [...list, answeredReadModel(rms, e)];
}

function readModelFacts(scope, asked, answered) {
  const askedIds = new Set(asked.map(prop.bind(undefined, "id")));
  const owned = [...scope.idx.rms.values()].filter(isLocalReadModel.bind(undefined, scope.ownCmds, askedIds)).map(readModelFact);
  return answered.reduce(addAnsweredQuery.bind(undefined, scope.idx.rms), owned);
}

function isKind(kind, e) {
  return e.kind === kind;
}

function isRequest(e) {
  return e.kind === "command" || e.kind === "query";
}

function isInternalEvent(externals, e) {
  return e.kind === "event" && !externals.has(e.from);
}

function isInternalRequest(externals, e) {
  return isRequest(e) && truthy(e.via) && !externals.has(e.from);
}

function callsExternal(externals, e) {
  return externals.has(e.to) && isRequest(e);
}

function isExternalInitiator(externals, e) {
  return externals.has(e.from) && INITIATES.includes(e.kind);
}

function externalRef(externals, x) {
  return { id: x, name: get(mapGet(externals, x) ?? {}, "name") };
}

function externalRefs(externals, ids) {
  return uniq(ids).map(externalRef.bind(undefined, externals));
}

function externalFacts(externals, edges) {
  return {
    called: externalRefs(externals, edges.outbound.filter(callsExternal.bind(undefined, externals)).map(prop.bind(undefined, "to"))),
    calling: externalRefs(externals, edges.inbound.filter(isExternalInitiator.bind(undefined, externals)).map(prop.bind(undefined, "from"))),
  };
}

function transportFacts(externals, edges) {
  return {
    event_edges: { in: edges.inbound.filter(isInternalEvent.bind(undefined, externals)), out: edges.outbound.filter(isKind.bind(undefined, "event")) },
    command_vias: uniq(edges.inbound.filter(isInternalRequest.bind(undefined, externals)).map(prop.bind(undefined, "via"))),
    external_systems: externalFacts(externals, edges),
  };
}

function flowFacts(scope, edges, aggs) {
  const asked = edges.outbound.filter(isKind.bind(undefined, "query"));
  const answered = edges.inbound.filter(isKind.bind(undefined, "query"));
  return {
    commands: scope.ownCmds.map(commandFact.bind(undefined, scope.idx)), events: scope.ownEvs.map(eventFact.bind(undefined, scope.idx)),
    aggregate_candidates: aggs, policies: policyFacts(scope), read_models: readModelFacts(scope, asked, answered),
    queries_asked: asked, inbound: edges.inbound, outbound: edges.outbound, ...transportFacts(scope.idx.externals, edges),
  };
}

function isContextAggregate(scope, a) {
  return getList(scope.bc, "owns_aggregates").includes(get(a, "id")) || intersects(getList(a, "handles"), scope.ownCmds) ||
    intersects(getList(a, "emits"), scope.ownEvs);
}

function isOutside(scope, x) {
  return !scope.ownCmds.includes(x) && !scope.ownEvs.includes(x);
}

function aggregateFact(scope, a) {
  const handles = getList(a, "handles");
  const emits = getList(a, "emits");
  return {
    id: get(a, "id"), name: cleanName(get(a, "name")) || pascal(get(a, "id")), raw_name: get(a, "name"), root: pascal(get(a, "id")),
    handles: handles.filter(isIn.bind(undefined, scope.ownCmds)), emits: emits.filter(isIn.bind(undefined, scope.ownEvs)),
    outside_this_context: [...handles, ...emits].filter(isOutside.bind(undefined, scope)),
  };
}

function aggregateFacts(scope) {
  return getList(scope.idx.disc, "aggregate_candidates").filter(isContextAggregate.bind(undefined, scope)).map(aggregateFact.bind(undefined, scope));
}

function touches(cid, r) {
  return get(r, "upstream") === cid || get(r, "downstream") === cid;
}

function relationFact(scope, r) {
  const ip = mapGet(scope.idx.mechByRel, get(r, "id")) ?? {};
  const up = get(r, "upstream") === scope.cid;
  return {
    ...r, role: up ? "upstream" : "downstream", other: up ? get(r, "downstream") : get(r, "upstream"),
    mechanism: get(ip, "mechanism"), mechanism_rationale: get(ip, "rationale"),
  };
}

function sharesEvents(ownEvs, s) {
  return intersects(getList(s, "events"), ownEvs);
}

function isNearOwned(scope, h) {
  return scope.ownEvs.includes(get(h, "near")) || scope.ownCmds.includes(get(h, "near"));
}

function linkFacts(scope) {
  const { idx, cid } = scope;
  return {
    relationships: getList(idx.dec, "relationships").filter(touches.bind(undefined, cid)).map(relationFact.bind(undefined, scope)),
    coupling_concerns: getList(idx.conn, "coupling_concerns").filter(listsContext.bind(undefined, "contexts", cid)),
    scenarios: getList(idx.disc, "scenarios").filter(sharesEvents.bind(undefined, scope.ownEvs)).map(idOf),
    hotspots: getList(idx.disc, "hotspots").filter(isNearOwned.bind(undefined, scope)),
  };
}

function termEntry(field, t) {
  return [get(t, "term"), get(t, field)];
}

function setTerm(terms, [t, d]) {
  terms[t] = d;
  return terms;
}

function addMissingTerm(terms, entry) {
  return Object.prototype.hasOwnProperty.call(terms, entry[0]) ? terms : setTerm(terms, entry);
}

function hasIdIn(ids, s) {
  return ids.includes(get(s, "id"));
}

function termsOf(s) {
  return getList(s, "terms");
}

function isGlossaryHere(cid, subTerms, g) {
  const gc = get(g, "context");
  return gc === cid || ((gc === null || gc === "") && subTerms.has(get(g, "term")));
}

function glossaryEntries(scope) {
  const subdomains = getList(scope.idx.dec, "subdomains").filter(hasIdIn.bind(undefined, getList(scope.bc, "subdomains")));
  const subTerms = new Set(subdomains.flatMap(termsOf));
  return getList(scope.idx.disc, "glossary").filter(isGlossaryHere.bind(undefined, scope.cid, subTerms)).map(termEntry.bind(undefined, "definition"));
}

function termFacts(scope) {
  const own = getList(scope.bc, "terms").map(termEntry.bind(undefined, "meaning_here")).reduce(setTerm, {});
  const canvas = getList(scope.canvas, "ubiquitous_language").map(termEntry.bind(undefined, "definition"));
  return [...canvas, ...glossaryEntries(scope)].reduce(addMissingTerm, own);
}

function isForContext(cid, q) {
  return get(q, "context") === cid;
}

function canvasFacts(scope) {
  const { canvas } = scope;
  return {
    terms: termFacts(scope), business_decisions: getList(canvas, "business_decisions"), canvas_assumptions: getList(canvas, "assumptions"),
    verification_metrics: getList(canvas, "verification_metrics"), canvas_open_questions: getList(canvas, "open_questions"),
    quality_attributes: getList(scope.idx.dfn, "quality_attributes").filter(isForContext.bind(undefined, scope.cid)),
    canvas_path: get(canvas, "canvas_path"),
  };
}

function lowered(k) {
  return pyStr(k).toLowerCase();
}

function namesKey(text, k) {
  return new RegExp(`(?<![a-z0-9-])${escapeRe(k)}(?![a-z0-9-])`).test(text);
}

function namesAnyKey(keys, [, n]) {
  return keys.some(namesKey.bind(undefined, (get(n, "text") || "").toLowerCase()));
}

function noteFact([s, n]) {
  return { step: s, ...n };
}

function contextNotes(scope, aggs) {
  const ownIds = [...scope.ownCmds, ...scope.ownEvs, ...aggs.map(prop.bind(undefined, "id"))];
  const keys = [scope.cid, get(scope.bc, "name") || "", ...ownIds].filter(truthy).map(lowered);
  return scope.idx.notesAll.filter(namesAnyKey.bind(undefined, keys)).map(noteFact);
}

function conflictText(depOf, e) {
  return `edge ${S(e.from)} → ${S(e.to)} '${S(e.id)}' is in-process (${S(e.via_basis)}) but they sit in different deployables ` +
    `(${S(mapGet(depOf, e.from))} / ${S(mapGet(depOf, e.to))}) — needs a bus/HTTP transport: record an assumption and an open question for ddd-connect`;
}

function reviewFacts(scope, edges, aggs) {
  const conflicts = [...edges.inbound, ...edges.outbound].filter(prop.bind(undefined, "conflict"));
  return {
    notes: contextNotes(scope, aggs), warnings: uniq(conflicts.map(conflictText.bind(undefined, scope.idx.depOf))),
    existing_design: mapGet(scope.idx.existing, scope.cid),
  };
}

function briefScope(idx, bc) {
  const cid = get(bc, "id");
  return {
    idx, bc, cid, ownCmds: getList(bc, "owns_commands"), ownEvs: getList(bc, "owns_events"),
    canvas: mapGet(idx.canvases, cid) ?? {},
  };
}

function contextBrief(idx, bc) {
  const scope = briefScope(idx, bc);
  const edges = { inbound: sideEdges(scope, "inbound"), outbound: sideEdges(scope, "outbound") };
  const aggs = aggregateFacts(scope);
  return { ...headFacts(scope), ...flowFacts(scope, edges, aggs), ...linkFacts(scope), ...canvasFacts(scope), ...reviewFacts(scope, edges, aggs) };
}

function isWanted(only, bc) {
  return !truthy(only) || get(bc, "id") === only;
}

function buildBriefs(ws, only = null) {
  const idx = briefIndex(ws.A);
  return idx.bcs.filter(isWanted.bind(undefined, only)).map(contextBrief.bind(undefined, idx));
}

function escapeRe(s) {
  return s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

function systemFacts(ws, briefs) {
  const A = ws.A;
  const named = new Set();
  for (const b of briefs) for (const n of b.notes) named.add(JSON.stringify([n.step, get(n, "id")]));
  const notes = [];
  for (const s of STEPS) {
    if (!(s in A)) continue;
    for (const n of getList(A[s], "notes_for_downstream")) {
      if ((get(n, "for") ?? []).includes("code") && !named.has(JSON.stringify([s, get(n, "id")]))) notes.push({ step: s, ...n });
    }
  }
  const qas = getList(A.define ?? {}, "quality_attributes").filter((q) => get(q, "context") === "system");
  return [notes, qas];
}

function cell(v, cap) {
  let s;
  if (v === null || v === undefined) s = "";
  else if (typeof v === "boolean") s = v ? "yes" : "no";
  else if (Array.isArray(v)) s = v.map(pyStr).join(", ");
  else s = pyStr(v);
  s = s.replace(/\s+/g, " ").replace(/\|/g, "/").trim();
  if (plen(s) <= cap) return s;
  return [...s].slice(0, cap - 1).join("").trimEnd() + "…";
}

function tbl(rows, cols, cap, labels = null) {
  if (!rows.length) return "_none_\n";
  labels = labels ?? cols;
  let out = "| " + labels.join(" | ") + " |\n|" + "---|".repeat(cols.length) + "\n";
  for (const r of rows) out += "| " + cols.map((c) => cell(get(r, c), cap)).join(" | ") + " |\n";
  return out;
}

function viaCell(e) {
  return `${e.via || "?"} (${S(e.via_basis)})`;
}

function groupEdges(edges, side) {
  const rows = [];
  const seen = new Map();
  for (const e of edges) {
    const k = JSON.stringify([e.id, e.kind]);
    if (!seen.has(k)) {
      seen.set(k, { id: e.id, kind: e.kind, parties: [], delivery: get(e, "delivery"), payload: get(e, "payload"), source: get(e, "source") });
      rows.push(seen.get(k));
    }
    seen.get(k).parties.push(`${S(e[side])}: ${viaCell(e)}`);
  }
  for (const r of rows) r.parties = r.parties.join("; ");
  return rows;
}

function capped(rows, limit, where) {
  if (limit && rows.length > limit) return [rows.slice(0, limit), `… ${rows.length - limit} more rows — full list in ${where}\n`];
  return [rows, ""];
}

function renderBrief(ws, b, repo) {
  let text = "";
  for (const level of [0, 1, 2, 3, 4]) {
    text = renderBriefAt(ws, b, repo, level);
    if (Buffer.byteLength(text, "utf8") <= BRIEF_BUDGET) break;
  }
  return text;
}

function renderBriefAt(ws, b, repo, level) {
  const cap = { 0: 160, 1: 100, 2: 70, 3: 50, 4: 40 }[level];
  const maxTerms = { 0: 60, 1: 30, 2: 15, 3: 8, 4: 8 }[level];
  const maxRows = { 0: 0, 1: 0, 2: 0, 3: 30, 4: 15 }[level];
  const r = b.resolved;
  const dep = b.deployable ?? {};
  const L = [];
  const P = (s) => L.push(s);
  P(`# ${S(b.name)} (\`${S(b.context)}\`) — ${S(r.type)}, pattern **${S(r.implementation_pattern)}**` +
    `${r.pattern_mixed ? " (MIXED across subdomains — most demanding chosen; log an assumption)" : ""}, sourcing ${r.sourcing.join(", ") || "?"}`);
  P(wrap(`Deployable \`${S(get(dep, "id"))}\` (${S(get(dep, "kind"))}, data store ${S(get(dep, "data_store"))}) · team \`${S(get(b.team ?? {}, "id"))}\`` +
    (b.hosted_by.length ? ` · runtime also hosted by frontend ${b.hosted_by.map((x) => "`" + S(x) + "`").join(", ")} → module_path = shared domain package, ` +
      `deployable stays \`${S(get(dep, "id"))}\`, \`also_compiled_into\` (contract §4.8)` : "") +
    ` · canvas \`${b.canvas_path || "-"}\``));
  P(wrap(`Aggregates needed: **${r.needs_aggregates ? "yes" : "NO — use cases + persistence only"}**. ` +
    `Purpose: ${b.purpose || "(no canvas purpose)"} Domain roles: ${b.domain_roles.map(S).join(", ") || "-"}. ` +
    `Scenarios: ${b.scenarios.map(S).join(", ") || "-"}.`));
  if (level < 3) {
    P(wrap("Subdomains: " + (b.subdomains.map((s) => `\`${S(s.id)}\` ${S(s.type)}/${S(s.implementation_pattern)} — ${cell(s.rationale, cap)}`).join("; ") || "-")));
  }
  for (const w of b.warnings) P(wrap(`**Warning:** ${w}`));
  P("");
  let [rows, more] = capped(b.commands, maxRows, "discover.json commands[] / decompose owns_commands");
  P("## Commands owned\n" + tbl(rows, ["id", "actor", "produces", ...(level < 3 ? ["description"] : [])], cap) + more);
  [rows, more] = capped(b.events, maxRows, "discover.json events[] / decompose owns_events");
  P("## Events owned\n" + tbl(rows, ["id", "pivotal", ...(level < 3 ? ["data"] : []), "triggered_by"], cap) + more);
  const aggs = b.aggregate_candidates.map((a) => ({ ...a, note: (a.raw_name || "") !== a.name ? `name cleaned from '${S(a.raw_name)}'` : "" }));
  P("## Aggregate candidates (discover) — root = discover id, pascal-cased\n" + tbl(aggs, ["id", "name", "root", "handles", "emits", "outside_this_context", "note"], cap));
  P("## Policies\nRuns here (when → then):\n" + tbl(b.policies.reacts_here, ["id", "when", "when_owned_by", "then", "kind"], cap) +
    "Feeds elsewhere (owned event → their command):\n" + tbl(b.policies.feeds_elsewhere, ["id", "when", "then", "in_contexts"], cap));
  const extra = level < 3 ? ["delivery", "payload", "source"] : ["delivery"];
  const [inb, moreIn] = capped(groupEdges(b.inbound, "from"), maxRows, "connect.json messages[] / flows[] and the canvas inbound table");
  const [outb, moreOut] = capped(groupEdges(b.outbound, "to"), maxRows, "connect.json messages[] / flows[] and the canvas outbound table");
  P("## Message edges (one row per message; every producer → consumer edge keeps its own transport; `response` steps folded away)\n" +
    "Transport per edge: flow step > integration decision of the relationship > deployables. Only an in-process edge across\n" +
    "deployables is a problem (see Warnings); mixed transports on one context are normal.\n" +
    "### Inbound\n" + tbl(inb, ["id", "kind", "parties", ...extra], cap * 2, ["id", "kind", "from: via (basis)", ...extra]) + moreIn +
    "### Outbound\n" + tbl(outb, ["id", "kind", "parties", ...extra], cap * 2, ["id", "kind", "to: via (basis)", ...extra]) + moreOut);
  const ext = b.external_systems;
  P(wrap(`Command transports in: ${b.command_vias.map(S).join(", ") || "none in flows (human actors → assume http)"} · external systems we call (→ gateway port): ` +
    `${ext.called.map((x) => S(x.id)).join(", ") || "-"} · external systems that initiate a command/event toward us (→ callbacks port): ` +
    `${ext.calling.map((x) => S(x.id)).join(", ") || "none"}`));
  P("");
  P("## Read models\nLocal (owned by this context — become `read_models[]`, fill `source_events`):\n" + tbl(b.read_models, ["id", "name", "informs", "used_by"], cap) +
    "Queries this context sends to others (→ driven gateway port, not a local read model):\n" +
    tbl(groupEdges(b.queries_asked, "to"), ["id", "parties", "payload"], cap * 2, ["id", "to: via (basis)", "payload"]));
  P("## Relationships & integration mechanism\n" + tbl(b.relationships, ["id", "role", "other", "pattern", "mechanism"], cap));
  const terms = Object.entries(b.terms);
  if (level < 3) {
    P("## Language here\n" + (terms.slice(0, maxTerms).map(([t, d]) => wrap(`- **${t}** — ${cell(d, cap)}`)).join("\n") || "_none_") +
      (terms.length > maxTerms ? `\n- … ${terms.length - maxTerms} more in glossary.md / the canvas` : ""));
    P("## Business decisions (canvas)\n" + (b.business_decisions.slice(0, level >= 2 ? 10 : 40).map((x) => wrap(`- ${cell(x, cap * 2)}`)).join("\n") || "_none_"));
  } else {
    P(wrap(`Language: ${terms.length} terms and ${b.business_decisions.length} business decisions — read the canvas \`${S(b.canvas_path)}\`.`));
  }
  [rows, more] = capped(b.quality_attributes, maxRows, "define.json quality_attributes[]");
  P("## Quality attributes (this context; system-wide ones are in the index)\n" +
    tbl(rows, ["attribute", "requirement", "priority", ...(level < 2 ? ["scenario"] : [])], cap) + more);
  [rows, more] = capped(b.hotspots, maxRows, "discover.json hotspots[]");
  P("## Hotspots near owned events/commands\n" + tbl(rows, ["id", "kind", "near", "text"], cap * 2) + more);
  P("## Coupling concerns\n" + tbl(b.coupling_concerns, ["id", "severity", "text"], cap * 2));
  if (b.notes.length) {
    P("## Upstream notes addressed to ddd-code that name this context\n" +
      b.notes.map((n) => wrap(get(n, "kind") === "decision"
        ? `- [${S(n.step)} ${S(get(n, "id"))}] (${S(get(n, "kind") ?? "other")}) ${S(get(n, "text"))} — a \`decision\` note wins: a command it vetoes ` +
          "as aggregate material becomes an application service with `handled_by: \"transaction-script\"`"
        : `- [${S(n.step)} ${S(get(n, "id"))}] (${S(get(n, "kind") ?? "other")}) ${S(get(n, "text"))}`)).join("\n"));
  }
  if (b.canvas_open_questions.length) {
    P("## Open questions carried from the canvas\n" + b.canvas_open_questions.map((x) => wrap(`- ${cell(x, cap * 2)}`)).join("\n"));
  }
  if (truthy(b.existing_design)) {
    const ex = b.existing_design;
    P(wrap(`## Existing design (re-run — keep ids)\naggregates: ${pyRepr(getList(ex, "aggregates").map((a) => get(a, "id")))}; ` +
      `services: ${pyRepr(getList(ex, "application_services").map((s) => get(s, "name")))}; module_path: ${S(get(ex, "module_path"))}`));
  }
  return L.join("\n") + "\n";
}

function repoLine(repo) {
  const h = repo.hint;
  return `repo: language=${S(repo.language)} framework=${S(repo.framework)} orm=${S(repo.orm)} bus=${S(repo.bus)} ` +
    `tests=${S(repo.test_framework)} src_dirs=${pyRepr(repo.src_dirs)} (evidence: ${repo.evidence.join(", ") || "none — no source detected"})` +
    (h ? ` · stack named in ${S(h.source)}: ${S(h.language)}` + (truthy(h.framework) ? `/${S(h.framework)}` : "") +
      (truthy(h.others) ? ` (also mentions ${h.others.join(", ")})` : "") + " — counts as an instruction (medium confidence)"
      : " · no stack named in README / manifest / understand constraints");
}

function renderIndex(ws, briefs, repo, paths) {
  const m = ws.manifest;
  const [notes, qas] = systemFacts(ws, briefs);
  const pre = path.join(ws.ddd_dir, "09-code", ".prefill");
  const L = [
    `# ddd-code pre-fill — ${S(get(m, "title") || get(m, "project") || ws.ddd_dir)}`,
    wrap(`workspace \`${ws.ddd_dir}\` · mode ${S(get(m, "mode"))} · depth ${S(get(m, "depth"))} · scale_target ${pyDumps(get(m, "scale_target"))}`),
    wrap(repoLine(repo)),
  ];
  if (ws.missing.length) L.push(wrap(`**Missing upstream artifacts:** ${ws.missing.join(", ")} — follow modes.md §0.`));
  L.push(wrap(`Briefs: \`${pre}/<context>.md\` — read one at a time, core first. \`--context <id>\` regenerates one (\`--print\` echoes it); ` +
    "`--format json` prints the facts. ddd code check removes the folder once the deliverable passes."));
  L.push("");
  L.push("| context | type | pattern | deployable | cmds/evs/aggs | edges in/out | warn | brief |");
  L.push("|---|---|---|---|---|---|---|---|");
  const order = briefs.map((b, i) => [b, i]).sort((x, y) => {
    const rx = -(TYPE_RANK[x[0].resolved.type] ?? -1);
    const ry = -(TYPE_RANK[y[0].resolved.type] ?? -1);
    return rx - ry || x[1] - y[1];
  }).map(([b]) => b);
  for (const b of order) {
    const r = b.resolved;
    const dep = b.deployable ?? {};
    const [, size] = paths.get(b.context) ?? ["", 0];
    L.push(`| \`${S(b.context)}\` | ${S(r.type)} | ${S(r.implementation_pattern)}${r.pattern_mixed ? " (mixed)" : ""} | ` +
      `\`${S(get(dep, "id"))}\`${b.hosted_by.length ? " +" + b.hosted_by.map(S).join(",") : ""} | ${b.commands.length}/${b.events.length}/${b.aggregate_candidates.length} | ` +
      `${b.inbound.length}/${b.outbound.length} | ${b.warnings.length || "-"} | ${pyFixed(size / 1000, 1)} KB${size > BRIEF_BUDGET ? " (!)" : ""} |`);
  }
  const warnSet = new Set();
  for (const b of briefs) for (const e of [...b.inbound, ...b.outbound]) if (e.conflict) warnSet.add(JSON.stringify([e.from, e.to, e.id]));
  const nWarn = warnSet.size;
  L.push("");
  L.push(wrap(nWarn ? `${nWarn} edge(s) in-process across deployables (see the briefs' Warnings).`
    : "No edge is in-process across deployables — transports need no ddd-connect fix."));
  if (notes.length) {
    L.push("Upstream notes addressed to ddd-code that name no single context:");
    for (const n of notes) L.push(wrap(`- [${S(n.step)} ${S(get(n, "id"))}] (${S(get(n, "kind") ?? "other")}) ${S(get(n, "text"))}`));
  }
  if (qas.length) {
    L.push("System-wide quality attributes:");
    for (const q of qas) L.push(wrap(`- ${S(get(q, "attribute"))} (${S(get(q, "priority"))}): ${S(get(q, "requirement"))}`));
  }
  return L.join("\n") + "\n";
}

function writeBriefs(ws, briefs, repo, only = null) {
  const pre = path.join(ws.ddd_dir, "09-code", ".prefill");
  fs.mkdirSync(pre, { recursive: true });
  if (!truthy(only)) {
    for (const fn of fs.readdirSync(pre)) {
      if (fn.endsWith(".md")) fs.rmSync(path.join(pre, fn), { force: true });
    }
  }
  const paths = new Map();
  for (const b of briefs) {
    const text = renderBrief(ws, b, repo);
    const p = path.join(pre, `${S(b.context)}.md`);
    fs.writeFileSync(p, text);
    paths.set(b.context, [p, Buffer.byteLength(text, "utf8")]);
  }
  return paths;
}

function edgesText(edges, side) {
  const arrow = side === "from" ? "from" : "→";
  return edges.map((e) => `${S(e.id)} ${arrow} ${S(e[side])} via ${e.via || "?"}`).join("; ");
}

function always() {
  return true;
}

function runRule(subject, rule) {
  return rule.when(subject) ? rule.act(subject) : null;
}

function runRules(subject, rules) {
  rules.forEach(runRule.bind(undefined, subject));
}

function hasText(text, x) {
  return get(x, "text") === text;
}

function addAssumption(log, text, confidence) {
  log.nA += 1;
  log.assumptions.push({ id: `A${log.nA}`, text, confidence });
  return log;
}

function assume(log, text, confidence) {
  return log.assumptions.some(hasText.bind(undefined, text)) ? log : addAssumption(log, text, confidence);
}

function freeQuestionId(questions, n) {
  return questions.some(hasId.bind(undefined, `Q${n}`)) ? freeQuestionId(questions, n + 1) : `Q${n}`;
}

function addQuestion(log, text, blocking, owner) {
  log.questions.push({ id: freeQuestionId(log.questions, log.questions.length + 1), text, blocking, owner });
  return log;
}

function ask(log, text, blocking, owner) {
  return log.questions.some(hasText.bind(undefined, text)) ? log : addQuestion(log, text, blocking, owner);
}

function setFirst(map, [k, v]) {
  return map.has(k) ? map : map.set(k, v);
}

function hasPayload(msg) {
  return truthy(get(msg, "payload"));
}

function payloadEntry(context, msg) {
  return [JSON.stringify([context, get(msg, "id")]), get(msg, "payload")];
}

function entryPayloads(context, entry) {
  return getList(entry, "messages").filter(hasPayload).map(payloadEntry.bind(undefined, context));
}

function canvasPayloadEntries(c) {
  return getList(c, "outbound").flatMap(entryPayloads.bind(undefined, get(c, "context")));
}

function canvasPayloadMap(dfn) {
  return getList(dfn, "canvases").flatMap(canvasPayloadEntries).reduce(setFirst, new Map());
}

function droppedKey(x) {
  return JSON.stringify([get(x, "collection"), get(x, "id")]);
}

function isDropped(dropped, coll, id) {
  return dropped.has(JSON.stringify([coll, id]));
}

function isExternalParty(p) {
  return get(p, "kind") === "external-system";
}

function externalIds(A) {
  const parties = getList(stepOf(A, "connect"), "parties").filter(isExternalParty);
  return new Set([...getList(stepOf(A, "discover"), "external_systems"), ...parties].map(idOf));
}

function chosenFramework(repo, args, prevCode, hint) {
  return args.framework || repo.framework || get(prevCode, "framework") || (!truthy(repo.language) ? get(hint, "framework") : null) || "none";
}

function stackChoice(repo, args, prevCode, hint) {
  return {
    language: args.language || repo.language || get(prevCode, "language") || get(hint, "language") || "undecided",
    framework: chosenFramework(repo, args, prevCode, hint), db: args.db || repo.orm || "postgres",
    bus: pascal(repo.bus || "MessageBus"),
  };
}

function noteLog(prevCode) {
  const assumptions = [...getList(prevCode, "assumptions")];
  return { assumptions, questions: [...getList(prevCode, "open_questions")], nA: assumptions.length };
}

function skeletonEnv(ws, repo, args) {
  const prevCode = stepOf(ws.A, "code");
  const hint = repo.hint ?? {};
  return {
    ws, repo, args, prevCode, hint, ...stackChoice(repo, args, prevCode, hint), log: noteLog(prevCode),
    multi: getList(stepOf(ws.A, "organise"), "deployables").length > 1, externals: externalIds(ws.A),
    canvasPayloads: canvasPayloadMap(stepOf(ws.A, "define")), existingCtx: keyedMap(getList(prevCode, "contexts"), "context"),
    dropped: new Set(getList(prevCode, "deprecated").map(droppedKey)),
  };
}

function lacksStack(env) {
  return !truthy(env.repo.language) && !truthy(env.args.language) && !truthy(get(env.prevCode, "language"));
}

function namesHintedStack(env) {
  return lacksStack(env) && truthy(get(env.hint, "language"));
}

function namesNoStack(env) {
  return lacksStack(env) && !truthy(get(env.hint, "language"));
}

function noteHintedStack(env) {
  assume(env.log, `No source code detected in ${env.ws.project_root}; language ${env.language} (framework ${env.framework}) taken from ${S(env.hint.source)}, which names it`, "medium");
}

function noteNoStack(env) {
  assume(env.log, `No source code detected in ${env.ws.project_root} and no stack named in README / manifest / ` +
    "understand constraints; language left 'undecided' and module paths kept neutral rather than " +
    "inferred, because a language is baked into every path in this artifact", "high");
  ask(env.log, "Name the implementation language, framework and persistence. Nothing upstream states them and " +
    "they were deliberately not inferred: every module path, port name and test name in this plan " +
    "depends on the answer", true, "tech lead");
}

function lacksPersistence(env) {
  return !truthy(env.repo.orm) && !truthy(env.args.db);
}

function notePersistence(env) {
  assume(env.log, `Persistence not detected; adapters assume ${env.db}`, "low");
}

function layoutName(multi) {
  return multi ? "multi-deployable" : "single deployable";
}

function langReference(language) {
  return language === "java" || language === "kotlin" ? "java-kotlin" : language;
}

function noteModulePaths(env) {
  return env.language === "undecided"
    ? assume(env.log, `Module paths are language-neutral (src/<context>) until the language is named (${layoutName(env.multi)} layout)`, "high")
    : assume(env.log, `Module paths follow the ${env.language} default convention from references/lang-${langReference(env.language)}.md (${layoutName(env.multi)} layout)`, "medium");
}

const STACK_NOTES = [
  { when: namesHintedStack, act: noteHintedStack },
  { when: namesNoStack, act: noteNoStack },
  { when: lacksPersistence, act: notePersistence },
  { when: always, act: noteModulePaths },
];

function designBase(env, b) {
  const r = b.resolved;
  return {
    env, b, r, cid: b.context, Ctx: pascal(b.context), pattern: r.implementation_pattern || "transaction-script",
    depId: get(b.deployable ?? {}, "id"), prev: mapGet(env.existingCtx, b.context) ?? {}, ports: [], adapters: [],
  };
}

function isPatternMixed(d) {
  return d.r.pattern_mixed;
}

function notePatternMixed(d) {
  assume(d.env.log, `Context '${S(d.cid)}' spans subdomains with different implementation patterns; the most demanding (${d.pattern}) was chosen for the whole context`, "medium");
}

function lacksPattern(d) {
  return !truthy(d.r.implementation_pattern);
}

function notePatternMissing(d) {
  assume(d.env.log, `Context '${S(d.cid)}' has no implementation pattern in strategize; assumed transaction-script`, "low");
}

function lacksDeployable(d) {
  return !truthy(d.depId);
}

function noteDeployableMissing(d) {
  assume(d.env.log, `Context '${S(d.cid)}' is not placed in any deployable by organise; module path assumes a single deployable`, "low");
}

const PATTERN_NOTES = [
  { when: isPatternMixed, act: notePatternMixed },
  { when: lacksPattern, act: notePatternMissing },
  { when: lacksDeployable, act: noteDeployableMissing },
];

function sharedModulePath(d) {
  const modulePath = get(d.prev, "module_path") || sharedPackagePath(d.env.language, get(d.env.ws.manifest, "project"), d.cid);
  assume(d.env.log, `'${S(d.cid)}' runtime is also hosted by ${d.b.hosted_by.map(S).join(", ")} (organise hosts_runtime_of): module_path is the shared domain package '${modulePath}', deployable stays '${S(d.depId)}' (contract §4.8)`, "medium");
  return modulePath;
}

function ownModulePath(d) {
  return get(d.prev, "module_path") || suggestModulePath(d.env.language, get(d.env.ws.manifest, "project"), d.cid, d.depId, d.env.multi);
}

function modulePathOf(d) {
  return d.b.hosted_by.length ? sharedModulePath(d) : ownModulePath(d);
}

function isKeptAggregate(dropped, a) {
  return !isDropped(dropped, "aggregate_candidates", a.id);
}

function aggregateDesign(d, prevAggs, a) {
  const pa = prevAggs.get(a.id) ?? {};
  return {
    id: a.id, name: get(pa, "name") || a.name, root_entity: get(pa, "root_entity") || a.root,
    entities: getList(pa, "entities"), value_objects: getList(pa, "value_objects"),
    invariants: getList(pa, "invariants"), commands: a.handles, events: a.emits,
    state_transitions: getList(pa, "state_transitions"),
    canvas_path: `${d.env.ws.rel}/09-code/${S(d.cid)}/aggregate-canvas-${S(a.id)}.md`,
  };
}

function isScripted(handledBy, c) {
  return truthy(get(handledBy.get(c.id) ?? {}, "handled_by"));
}

function handlesCommand(id, a) {
  return a.commands.includes(id);
}

function isUnhandled(handledBy, aggregates, c) {
  return !aggregates.some(handlesCommand.bind(undefined, c.id)) && !isScripted(handledBy, c);
}

function emptyGap(commands, handledBy) {
  return commands.length && commands.every(isScripted.bind(undefined, handledBy)) ? "scripted" : "missing";
}

function askScripted(d) {
  ask(d.env.log, `'${S(d.cid)}' is a ${d.pattern} context but every owned command is handled by a transaction script (upstream decision) — ask ddd-strategize whether the pattern should change`, false, "ddd-strategize");
}

function askMissingAggregate(d) {
  ask(d.env.log, `'${S(d.cid)}' is a ${d.pattern} context but discover has no aggregate candidate for it — name the aggregate after the noun its commands act on`, true, "ddd-code");
}

function askUnhandled(d, unhandled) {
  ask(d.env.log, `Commands ${pyRepr(unhandled)} in '${S(d.cid)}' are handled by no aggregate candidate — assign them to an aggregate, or record each as an application service with handled_by: "transaction-script" when an upstream decision note vetoes an aggregate (contract §4.8)`, false, "ddd-code");
}

function noGap() {
  return null;
}

const AGGREGATE_GAPS = { scripted: askScripted, missing: askMissingAggregate, unhandled: askUnhandled, none: noGap };

function askAggregateGap(d, aggregates) {
  const handledBy = keyedMap(getList(d.prev, "application_services"), "command");
  const unhandled = d.b.commands.filter(isUnhandled.bind(undefined, handledBy, aggregates)).map(prop.bind(undefined, "id"));
  const gap = aggregates.length ? (unhandled.length ? "unhandled" : "none") : emptyGap(d.b.commands, handledBy);
  AGGREGATE_GAPS[gap](d, unhandled);
}

function checkedAggregates(d) {
  const prevAggs = keyedMap(getList(d.prev, "aggregates"), "id");
  const kept = d.b.aggregate_candidates.filter(isKeptAggregate.bind(undefined, d.env.dropped));
  const aggregates = kept.map(aggregateDesign.bind(undefined, d, prevAggs));
  askAggregateGap(d, aggregates);
  return aggregates;
}

function aggregatesOf(d) {
  return d.r.needs_aggregates ? checkedAggregates(d) : [];
}

function serviceSummary(c) {
  return `${c.name || pascal(c.id)} (${truthy(c.actor) ? "actor: " + S(c.actor_name || c.actor) : "policy-triggered"}) → emits ${c.produces.map(S).join(", ") || "nothing"}`;
}

function serviceDesign(prevSvc, c) {
  return prevSvc.has(c.id) ? prevSvc.get(c.id) : { name: pascal(c.id), command: c.id, description: c.description || serviceSummary(c) };
}

function isUnlistedService(cmdIds, x) {
  return !cmdIds.has(get(x, "command"));
}

function servicesOf(d) {
  const prevServices = getList(d.prev, "application_services");
  const cmdIds = new Set(d.b.commands.map(prop.bind(undefined, "id")));
  const listed = d.b.commands.map(serviceDesign.bind(undefined, keyedMap(prevServices, "command")));
  return listed.concat(prevServices.filter(isUnlistedService.bind(undefined, cmdIds)));
}

function hasActor(c) {
  return truthy(c.actor);
}

function isHumanCommand(c) {
  return hasActor(c) && !c.actor_is_external;
}

function actorLabel(c) {
  return c.actor_name || c.actor;
}

function assumeHttp(d, humans) {
  assume(d.env.log, `'${S(d.cid)}' commands from ${uniq(humans.map(actorLabel)).map(S).join(", ")} enter over HTTP — no flow step names a transport`, "medium");
  return ["http"];
}

function commandViasOf(d) {
  const humans = d.b.commands.filter(isHumanCommand);
  return humans.length && !d.b.command_vias.length ? assumeHttp(d, humans) : [...d.b.command_vias];
}

function addAdapter(d, port, implementation) {
  d.adapters.push({ port, implementation });
  return d.adapters;
}

function hasImplementation(implementation, a) {
  return a.implementation === implementation;
}

function addMissingAdapter(d, port, implementation) {
  return d.adapters.some(hasImplementation.bind(undefined, implementation)) ? d.adapters : addAdapter(d, port, implementation);
}

function hasServices(d) {
  return d.services.length > 0;
}

function serviceName(s) {
  return S(get(s, "name"));
}

function addCommandsPort(d) {
  const actorsHere = uniq(d.b.commands.filter(hasActor).map(actorLabel));
  d.ports.push({ name: `${d.Ctx}Commands`, kind: "driving", description: `use cases ${d.services.map(serviceName).join(", ")}; driven by ${actorsHere.map(S).join(", ") || "policies"} via ${d.cmdVias.map(S).join(", ") || "policies only"}` });
}

function servesHttpCommands(d) {
  return hasServices(d) && d.cmdVias.includes("http");
}

function addHttpController(d) {
  addAdapter(d, `${d.Ctx}Commands`, `Http${d.Ctx}Controller`);
}

function servesGrpcCommands(d) {
  return hasServices(d) && d.cmdVias.includes("grpc");
}

function addGrpcService(d) {
  addAdapter(d, `${d.Ctx}Commands`, `Grpc${d.Ctx}Service`);
}

function hasReadModels(d) {
  return d.b.read_models.length > 0;
}

function rmName(x) {
  return pascal(x.id);
}

function addQueriesPort(d) {
  d.ports.push({ name: `${d.Ctx}Queries`, kind: "driving", description: `read models ${d.b.read_models.map(rmName).join(", ")}` });
}

function servesHttpQueries(d) {
  return hasReadModels(d) && d.cmdVias.includes("http");
}

function addQueryController(d) {
  addAdapter(d, `${d.Ctx}Queries`, `Http${d.Ctx}QueryController`);
}

function hasEventsIn(d) {
  return d.b.event_edges.in.length > 0;
}

function policyId(p) {
  return S(p.id);
}

function addEventHandlersPort(d) {
  const evIn = d.b.event_edges.in;
  d.ports.push({
    name: `${d.Ctx}EventHandlers`, kind: "driving",
    description: `reacts to ${uniq(evIn.map(prop.bind(undefined, "id"))).map(S).join(", ")} (policies ${d.b.policies.reacts_here.map(policyId).join(", ") || "-"}); ` +
      `transports: ${edgesText(evIn, "from")}`,
  });
}

function viaOrBus(e) {
  return e.via || "message-bus";
}

function consumerAdapter(bus, Ctx, via) {
  return ({ "in-process": `InProcess${Ctx}EventConsumer`, "message-bus": `${bus}${Ctx}EventConsumer` })[via] ?? `${pascal(via)}${Ctx}EventConsumer`;
}

function adapterFor(port, implementation) {
  return { port, implementation };
}

function addConsumerAdapters(d) {
  const implementations = uniq(d.b.event_edges.in.map(viaOrBus)).map(consumerAdapter.bind(undefined, d.env.bus, d.Ctx));
  d.adapters.push(...implementations.map(adapterFor.bind(undefined, `${d.Ctx}EventHandlers`)));
}

function noteInboundConflict(d, e) {
  assume(d.env.log, `'${S(d.cid)}' consumes '${S(e.id)}' from '${S(e.from)}' in-process (${S(e.via_basis)}) although they sit in different deployables; the consumer adapter assumes a message bus`, "medium");
  ask(d.env.log, `Edge ${S(e.from)} → ${S(d.cid)} '${S(e.id)}' is in-process across deployables — ddd-connect should decide the transport (bus/HTTP)`, false, "ddd-connect");
  addMissingAdapter(d, `${d.Ctx}EventHandlers`, `${d.env.bus}${d.Ctx}EventConsumer`);
}

function noteInboundConflicts(d) {
  d.b.event_edges.in.filter(prop.bind(undefined, "conflict")).forEach(noteInboundConflict.bind(undefined, d));
}

function callbackPort(Ctx, ext) {
  return { name: `${Ctx}Callbacks`, kind: "driving", description: `commands/events initiated by ${S(ext.name || ext.id)} (webhooks); responses to our own calls are not callbacks` };
}

function callbackAdapter(Ctx, ext) {
  return { port: `${Ctx}Callbacks`, implementation: `${pascal(ext.id)}WebhookHandler` };
}

function addCallbacks(d) {
  const calling = d.b.external_systems.calling;
  d.ports.push(...calling.map(callbackPort.bind(undefined, d.Ctx)));
  d.adapters.push(...calling.map(callbackAdapter.bind(undefined, d.Ctx)));
}

function isEventSourced(pattern) {
  return pattern === "event-sourced-domain-model";
}

function repositoryPort(pattern, a) {
  return { name: `${S(a.root_entity)}Repository`, kind: "driven", description: `load/save ${S(a.name)} by id; optimistic concurrency` + (isEventSourced(pattern) ? "; event stream per instance" : "") };
}

function repositoryAdapters(d, a) {
  const port = `${S(a.root_entity)}Repository`;
  const store = isEventSourced(d.pattern) ? "EventStore" : pascal(d.env.db);
  return [{ port, implementation: `InMemory${S(a.root_entity)}Repository` }, { port, implementation: `${store}${S(a.root_entity)}Repository` }];
}

function addRepositories(d) {
  d.ports.push(...d.aggregates.map(repositoryPort.bind(undefined, d.pattern)));
  d.adapters.push(...d.aggregates.flatMap(repositoryAdapters.bind(undefined, d)));
}

function needsStore(d) {
  return !d.r.needs_aggregates && hasServices(d);
}

function addStore(d) {
  d.ports.push({ name: `${d.Ctx}Store`, kind: "driven", description: `data access for the ${d.pattern} use cases (tables/records of this context only)` });
  addAdapter(d, `${d.Ctx}Store`, `InMemory${d.Ctx}Store`);
  addAdapter(d, `${d.Ctx}Store`, `${pascal(d.env.db)}${d.Ctx}Store`);
}

function publishes(d) {
  return d.b.event_edges.out.length || d.b.policies.feeds_elsewhere.length;
}

function deliveryOf(e) {
  return get(e, "delivery");
}

function hasDelivery(e) {
  return truthy(deliveryOf(e));
}

function addPublisherPort(d) {
  const evOut = d.b.event_edges.out;
  const evIds = uniq([...evOut.map(prop.bind(undefined, "id")), ...d.b.policies.feeds_elsewhere.map(prop.bind(undefined, "when"))]);
  const deliveries = uniq(evOut.filter(hasDelivery).map(deliveryOf));
  d.ports.push({
    name: "EventPublisher", kind: "driven",
    description: `publishes ${evIds.map(S).join(", ")} (delivery: ${deliveries.map(S).join(", ") || "unspecified"}); ` +
      `edges: ${edgesText(evOut, "to") || "policies elsewhere"}`,
  });
}

function publisherAdapter(bus, via) {
  return ({ "in-process": "InProcessEventPublisher", "message-bus": `${bus}EventPublisher` })[via] ?? `${pascal(via)}EventPublisher`;
}

function addPublisherAdapters(d) {
  const viasOut = uniq(d.b.event_edges.out.map(viaOrBus));
  const implementations = (viasOut.length ? viasOut : ["in-process"]).map(publisherAdapter.bind(undefined, d.env.bus));
  d.adapters.push(...["InMemoryEventPublisher", ...implementations].map(adapterFor.bind(undefined, "EventPublisher")));
}

function noteOutboundConflict(d, e) {
  assume(d.env.log, `'${S(d.cid)}' publishes '${S(e.id)}' to '${S(e.to)}' in-process (${S(e.via_basis)}) although they sit in different deployables; the publisher adapter assumes a message bus`, "medium");
  ask(d.env.log, `Edge ${S(d.cid)} → ${S(e.to)} '${S(e.id)}' is in-process across deployables — ddd-connect should decide the transport (bus/HTTP)`, false, "ddd-connect");
  addMissingAdapter(d, "EventPublisher", `${d.env.bus}EventPublisher`);
}

function noteOutboundConflicts(d) {
  d.b.event_edges.out.filter(prop.bind(undefined, "conflict")).forEach(noteOutboundConflict.bind(undefined, d));
}

function externalGatewayPort(ext) {
  return { name: `${pascal(ext.id)}Gateway`, kind: "driven", description: `anti-corruption layer to ${S(ext.name || ext.id)} — rename by purpose (e.g. PaymentGateway); translate their model to ours here`, _ext: [ext.id, ext.name || ext.id] };
}

function externalGatewayAdapters(ext) {
  const port = `${pascal(ext.id)}Gateway`;
  return [{ port, implementation: `Fake${pascal(ext.id)}Gateway` }, { port, implementation: `Http${pascal(ext.id)}Gateway` }];
}

function addExternalGateways(d) {
  const called = d.b.external_systems.called;
  d.ports.push(...called.map(externalGatewayPort));
  d.adapters.push(...called.flatMap(externalGatewayAdapters));
}

function isInternalQuery(externals, e) {
  return !externals.has(e.to);
}

function isTo(other, e) {
  return e.to === other;
}

function queriesTo(d, other) {
  return d.b.queries_asked.filter(isTo.bind(undefined, other));
}

function queryGatewayPort(d, other) {
  const qs = queriesTo(d, other);
  const via = qs[0].via || "http";
  return { name: `${pascal(other)}Gateway`, kind: "driven", description: `asks ${S(other)} for ${uniq(qs.map(prop.bind(undefined, "id"))).map(S).join(", ")} (sync query via ${S(via)}) — ACL: translate their answer into our terms; rename by purpose`, _ext: [other] };
}

function queryGatewayAdapters(d, other) {
  const via = queriesTo(d, other)[0].via || "http";
  const port = `${pascal(other)}Gateway`;
  return [{ port, implementation: `Fake${pascal(other)}Gateway` }, { port, implementation: `${via === "in-process" ? "InProcess" : pascal(via)}${pascal(other)}Gateway` }];
}

function addQueryGateways(d) {
  const others = uniq(d.b.queries_asked.filter(isInternalQuery.bind(undefined, d.env.externals)).map(prop.bind(undefined, "to")));
  d.ports.push(...others.map(queryGatewayPort.bind(undefined, d)));
  d.adapters.push(...others.flatMap(queryGatewayAdapters.bind(undefined, d)));
}

const PORT_RULES = [
  { when: hasServices, act: addCommandsPort },
  { when: servesHttpCommands, act: addHttpController },
  { when: servesGrpcCommands, act: addGrpcService },
  { when: hasReadModels, act: addQueriesPort },
  { when: servesHttpQueries, act: addQueryController },
  { when: hasEventsIn, act: addEventHandlersPort },
  { when: hasEventsIn, act: addConsumerAdapters },
  { when: always, act: noteInboundConflicts },
  { when: always, act: addCallbacks },
  { when: always, act: addRepositories },
  { when: needsStore, act: addStore },
  { when: publishes, act: addPublisherPort },
  { when: publishes, act: addPublisherAdapters },
  { when: always, act: noteOutboundConflicts },
  { when: always, act: addExternalGateways },
  { when: always, act: addQueryGateways },
];

function lacksContract(have, eid) {
  return !have.has(`contract: ${S(eid)}`);
}

function carriesPayload(eid, e) {
  return e.id === eid && truthy(e.payload);
}

function contractPayload(d, eid) {
  const payload = d.b.event_edges.out.find(carriesPayload.bind(undefined, eid))?.payload ?? null;
  const fromCanvas = d.env.canvasPayloads.get(JSON.stringify([d.cid, eid]));
  return !truthy(payload) && truthy(fromCanvas) ? [fromCanvas, `the ${S(d.cid)} canvas`] : [payload, "connect.json"];
}

function missingContract(d, eid) {
  ask(d.env.log, `Payload of '${S(eid)}' published by '${S(d.cid)}' is in neither connect.json nor the canvas — ask ddd-connect to add the message row`, false, "ddd-connect");
  return { invariant: `contract: ${S(eid)}`, test: `published ${S(eid)} — payload: TBD — ask ddd-connect (no message row in connect.json and no payload on the ${S(d.cid)} canvas)` };
}

function contractTest(d, eid) {
  const [payload, src] = contractPayload(d, eid);
  return truthy(payload)
    ? { invariant: `contract: ${S(eid)}`, test: `published ${S(eid)} carries exactly ${payload.map(S).join(", ")} (${src} payload) and nothing consumers did not ask for` }
    : missingContract(d, eid);
}

function contractTests(d, have) {
  return uniq(d.b.event_edges.out.map(prop.bind(undefined, "id"))).filter(lacksContract.bind(undefined, have)).map(contractTest.bind(undefined, d));
}

function isUnsafeDelivery(e) {
  const delivery = deliveryOf(e);
  return delivery === "at-least-once" || delivery === null;
}

function idLabel(e) {
  return S(e.id);
}

function lacksIdempotence(have, label) {
  return !have.has(`idempotent: ${label}`);
}

function idempotentTest(label) {
  return { invariant: `idempotent: ${label}`, test: `handling ${label} twice (same message id) has the same effect as once` };
}

function idempotentTests(d, have) {
  const labels = d.b.event_edges.in.filter(isUnsafeDelivery).map(idLabel).filter(lacksIdempotence.bind(undefined, have));
  return uniq(labels).map(idempotentTest);
}

function invariantOf(t) {
  return get(t, "invariant");
}

function testsOf(d) {
  const prevTests = getList(d.prev, "tests");
  const have = new Set(prevTests.map(invariantOf));
  return [...prevTests, ...contractTests(d, have), ...idempotentTests(d, have)];
}

function isDriven(p) {
  return get(p, "kind") === "driven";
}

function drivenLine(p) {
  return (S(get(p, "name") ?? "") + " " + S(get(p, "description") ?? "")).toLowerCase();
}

function mentionedIn(text, x) {
  return text.includes(pyStr(x).toLowerCase());
}

function coveredBefore(prevDesc, p) {
  return truthy(p._ext) && p._ext.some(mentionedIn.bind(undefined, prevDesc));
}

function isNewPort(dropped, names, prevDesc, p) {
  return !names.has(p.name) && !isDropped(dropped, "ports", p.name) && !coveredBefore(prevDesc, p);
}

function nameOf(p) {
  return get(p, "name");
}

function dropExt(p) {
  delete p._ext;
}

function mergedPorts(d) {
  const prevPorts = getList(d.prev, "ports");
  const prevDesc = prevPorts.filter(isDriven).map(drivenLine).join(" ");
  const ports = [...prevPorts, ...d.ports.filter(isNewPort.bind(undefined, d.env.dropped, new Set(prevPorts.map(nameOf)), prevDesc))];
  ports.forEach(dropExt);
  return ports;
}

function adapterKey(a) {
  return JSON.stringify([get(a, "port"), get(a, "implementation")]);
}

function isNewAdapter(dropped, pairs, knownPorts, a) {
  return !pairs.has(adapterKey(a)) && knownPorts.has(a.port) && !isDropped(dropped, "adapters", a.implementation);
}

function mergedAdapters(d, ports) {
  const prevAdapters = getList(d.prev, "adapters");
  const keep = isNewAdapter.bind(undefined, d.env.dropped, new Set(prevAdapters.map(adapterKey)), new Set(ports.map(nameOf)));
  return [...prevAdapters, ...d.adapters.filter(keep)];
}

function isKeptReadModel(dropped, x) {
  return !isDropped(dropped, "read_models", rmName(x));
}

function readModelDesign(prevRm, x) {
  return prevRm.has(rmName(x)) ? prevRm.get(rmName(x)) : { name: rmName(x), source_events: [] };
}

function isUnlistedReadModel(rmNames, [n]) {
  return !rmNames.has(n);
}

function entryValue([, x]) {
  return x;
}

function readModelsOf(d) {
  const prevRm = keyedMap(getList(d.prev, "read_models"), "name");
  const listed = d.b.read_models.filter(isKeptReadModel.bind(undefined, d.env.dropped)).map(readModelDesign.bind(undefined, prevRm));
  const rmNames = new Set(d.b.read_models.map(rmName));
  return listed.concat([...prevRm.entries()].filter(isUnlistedReadModel.bind(undefined, rmNames)).map(entryValue));
}

function alsoCompiled(d) {
  return d.b.hosted_by.length ? { also_compiled_into: pyOrList(get(d.prev, "also_compiled_into"), d.b.hosted_by) } : {};
}

function designedContext(d, tests) {
  const ports = mergedPorts(d);
  return {
    context: d.cid, implementation_pattern: d.pattern, deployable: d.depId || "", module_path: d.modulePath,
    aggregates: d.aggregates, domain_services: getList(d.prev, "domain_services"),
    application_services: d.services, ports, adapters: mergedAdapters(d, ports),
    read_models: readModelsOf(d),
    tests, design_path: `${d.env.ws.rel}/09-code/${S(d.cid)}/design.md`, ...alsoCompiled(d),
  };
}

function contextDesign(env, b) {
  const d = designBase(env, b);
  runRules(d, PATTERN_NOTES);
  d.modulePath = modulePathOf(d);
  d.aggregates = aggregatesOf(d);
  d.services = servicesOf(d);
  d.cmdVias = commandViasOf(d);
  runRules(d, PORT_RULES);
  return designedContext(d, testsOf(d));
}

function moduleRoot(c) {
  return pyStr(c.module_path).split("/")[0] + "/";
}

function isAggregatePattern(c) {
  return AGG_PATTERNS.includes(c.implementation_pattern);
}

function hintInputs(env) {
  return Object.prototype.hasOwnProperty.call(env.ws.docs, get(env.hint, "source")) && !truthy(env.repo.language) ? [env.hint.source] : [];
}

function scaffoldOf(prevCode, contexts) {
  const roots = uniq(contexts.map(moduleRoot));
  return pyOrDict(get(prevCode, "scaffold"), { generated: false, root: roots.length === 1 ? roots[0] : "", files: [] });
}

function architectureStyle(prevCode, contexts) {
  return get(prevCode, "architecture_style") || (contexts.some(isAggregatePattern) ? "hexagonal" : "vertical-slice");
}

function handoffOf(rel) {
  return { plan_path: `${rel}/09-code/implementation-plan.md`, suggested_next: ["software:create-plan", "software:tdd"] };
}

function skeletonHead(env) {
  const m = env.ws.manifest;
  return {
    schema_version: 1, step: "code", produced_by: "ddd-code", produced_at: nowIso(),
    mode: env.args.mode || get(m, "mode") || "auto", depth: get(m, "depth") || "standard",
    inputs: [...env.ws.inputs, ...hintInputs(env)], assumptions: env.log.assumptions, open_questions: env.log.questions,
  };
}

function skeletonDoc(env, contexts) {
  const { prevCode } = env;
  return {
    ...skeletonHead(env), language: env.language, framework: env.framework, architecture_style: architectureStyle(prevCode, contexts),
    contexts, coined_terms: getList(prevCode, "coined_terms"), scaffold: scaffoldOf(prevCode, contexts),
    handoff: handoffOf(env.ws.rel), deprecated: getList(prevCode, "deprecated"),
  };
}

function buildSkeleton(ws, briefs, repo, args) {
  const env = skeletonEnv(ws, repo, args);
  runRules(env, STACK_NOTES);
  return skeletonDoc(env, briefs.map(contextDesign.bind(undefined, env)));
}

function pyOrList(a, b) {
  return Array.isArray(a) && a.length ? a : b;
}

function pyOrDict(a, b) {
  return truthy(a) ? a : b;
}

const SPEC = {
  usage: "ddd code prefill [ddd_dir] [--context ID] [--format {md,json}] [--print] [--detect] [--skeleton] [--language L] [--framework F] [--db D] [--mode {auto,interactive}] [--out PATH]",
  description: "deterministic per-context briefs for ddd-code, pulled from the upstream artifacts",
  options: {
    "--context": { dest: "context", help: "one bounded context id" },
    "--format": { dest: "format", choices: ["md", "json"], default: "md" },
    "--print": { dest: "print", action: "store_true", help: "echo the written brief(s) to stdout" },
    "--detect": { dest: "detect", action: "store_true" },
    "--skeleton": { dest: "skeleton", action: "store_true" },
    "--language": { dest: "language" },
    "--framework": { dest: "framework" },
    "--db": { dest: "db" },
    "--mode": { dest: "mode", choices: ["auto", "interactive"] },
    "--out": { dest: "out" },
  },
  positional: { dest: "ddd_dir", default: "ddd" },
};

function rethrow(e) {
  throw e;
}

function refuse(message) {
  process.stderr.write(message);
  return 2;
}

function usageError(spec, e) {
  return refuse(`usage: ${spec.usage}\nddd code prefill: error: ${e.message}\n`);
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

function printText(text) {
  process.stdout.write(text);
  return 0;
}

function writeOut(out, text) {
  const abs = path.resolve(out);
  fs.mkdirSync(path.dirname(abs), { recursive: true });
  fs.writeFileSync(out, text);
  return printText(`wrote ${abs}\n`);
}

function deliver(a, text) {
  return truthy(a.out) ? writeOut(a.out, text) : printText(text);
}

function jsonText(value) {
  return pyDumps(value, { indent: 2 }) + "\n";
}

function skeletonText(ws, repo, a, briefs) {
  return jsonText(buildSkeleton(ws, briefs, repo, a));
}

function factsText(ws, repo, a, briefs) {
  const [notes, qas] = systemFacts(ws, briefs);
  return jsonText({
    workspace: ws.ddd_dir, manifest: ws.manifest, missing_upstream: ws.missing,
    repo, system_notes_for_code: notes, system_quality_attributes: qas, contexts: briefs,
  });
}

function wroteLine([p, size]) {
  return `wrote ${p} (${pyFixed(size / 1000, 1)} KB)\n`;
}

function readBrief([p]) {
  return fs.readFileSync(p, "utf8");
}

function briefFilesText(ws, repo, a, briefs) {
  const paths = writeBriefs(ws, briefs, repo, a.context);
  const head = truthy(a.context) ? wroteLine(paths.get(a.context)) : renderIndex(ws, briefs, repo, paths);
  return a.print ? head + [...paths.values()].map(readBrief).join("") : head;
}

const OUTPUTS = { skeleton: skeletonText, json: factsText, briefs: briefFilesText };

function outputKind(a) {
  return a.skeleton ? "skeleton" : a.format === "json" ? "json" : "briefs";
}

function briefsResult(ws, repo, a) {
  const briefs = buildBriefs(ws, a.context);
  return truthy(a.context) && !briefs.length
    ? { code: refuse(`error: no bounded context '${a.context}' in decompose.json\n`) }
    : { text: OUTPUTS[outputKind(a)](ws, repo, a, briefs) };
}

function lacksStep(A, step) {
  return !(step in A);
}

function prefillResult(ws, repo, a) {
  const needed = ["discover", "decompose"].filter(lacksStep.bind(undefined, ws.A));
  return needed.length
    ? { code: refuse(`error: cannot pre-fill without ${needed.join(", ")}.json — run those steps first (modes.md §0)\n`) }
    : briefsResult(ws, repo, a);
}

function runPrefill(a) {
  const ws = loadWorkspace(a.ddd_dir);
  const repo = detectRepo(ws.project_root);
  repo.hint = hintStack(ws);
  const result = a.detect ? { text: jsonText(repo) } : prefillResult(ws, repo, a);
  return "code" in result ? result.code : deliver(a, result.text);
}

function runParsed(spec, a) {
  return a.help ? printText(helpText(spec)) : isDir(a.ddd_dir) ? runPrefill(a) : refuse(`error: ${a.ddd_dir} is not a directory\n`);
}

export async function main(argv) {
  const parsed = parseCli(SPEC, argv);
  return "code" in parsed ? parsed.code : runParsed(SPEC, parsed.args);
}
