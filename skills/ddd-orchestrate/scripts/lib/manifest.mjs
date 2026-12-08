import fs from "node:fs";
import path from "node:path";
import { pyDumps } from "./jsonschema.mjs";

export const STEPS = ["understand", "discover", "decompose", "strategize", "connect", "organise", "balance", "define", "code", "contracts"];
export const STATUSES = ["pending", "draft", "done", "skipped", "stale"];

export function now() {
  return new Date().toISOString().replace(/\.\d{3}Z$/, "Z");
}

export function readManifest(file) {
  return JSON.parse(fs.readFileSync(file, "utf8"));
}

export function writeManifest(file, manifest) {
  fs.writeFileSync(file, JSON.stringify(manifest, null, 2) + "\n");
}

export function writeJson(file, value) {
  fs.writeFileSync(file, JSON.stringify(value, null, 2) + "\n");
}

export class ExitError extends Error {
  constructor(message, code = 1) {
    super(message);
    this.exitCode = code;
  }
}

const SCALE_KEYS = ["deployables_min", "deployables_max", "teams", "notes"];
const SCALE_FLAGS = [["deployablesMin", "deployables_min"], ["deployablesMax", "deployables_max"], ["teams", "teams"], ["notes", "notes"]];
const IDENTITY_KEYS = ["project", "title", "mode", "depth"];

function isGiven(value) {
  return value !== undefined && value !== null;
}

function pendingEntry(step) {
  return [step, { status: "pending" }];
}

function manifestDefaults(steps) {
  return {
    created: now(),
    updated: now(),
    mode: "interactive",
    depth: "standard",
    scale_target: { deployables_min: 1, deployables_max: 3, teams: 1, notes: "" },
    sources: [],
    steps: Object.fromEntries(steps.map(pendingEntry)),
  };
}

function exitFailure(message) {
  throw new ExitError(message);
}

function freshManifest(opts, dddDir) {
  const project = opts.project || exitFailure("error: --project is required when creating a new manifest");
  const identity = { schema_version: 1, project, title: opts.title || project, ddd_dir: relToCwd(dddDir) };
  return { ...identity, ...manifestDefaults(STEPS) };
}

function isScaleEntry([key]) {
  return SCALE_KEYS.includes(key);
}

function mergeScaleTarget(m, source) {
  const entries = isDict(source) ? Object.entries(source) : null;
  const target = entries ? setdefault(m, "scale_target", {}) : {};
  Object.assign(target, Object.fromEntries((entries ?? []).filter(isScaleEntry)));
}

function adoptSystemName(m, system) {
  const name = isDict(system) ? system.name : undefined;
  const adopt = (!m.title || m.title === m.project) && name;
  Object.assign(m, adopt ? { title: name } : {});
}

function applyUnderstand(m, file) {
  let u;
  try {
    u = JSON.parse(fs.readFileSync(file, "utf8"));
  } catch (e) {
    throw new ExitError(`error: cannot read ${file}: ${e.message}`);
  }
  mergeScaleTarget(m, u.scale_target);
  adoptSystemName(m, u.system);
}

function hasOption(opts, key) {
  return Boolean(opts[key]);
}

function optionEntry(opts, key) {
  return [key, opts[key]];
}

function isGivenFlag(opts, [flag]) {
  return isGiven(opts[flag]);
}

function scaleEntry(opts, [flag, key]) {
  return [key, opts[flag]];
}

function isNewSource(existing, source, i, all) {
  return !existing.includes(source) && all.indexOf(source) === i;
}

function addSources(m, sources) {
  const existing = sources.length ? setdefault(m, "sources", []) : [];
  existing.push(...sources.filter(isNewSource.bind(undefined, existing)));
}

function addPendingStep(steps, step) {
  setdefault(steps, step, { status: "pending" });
}

function applyIdentity(m, opts) {
  Object.assign(m, Object.fromEntries(IDENTITY_KEYS.filter(hasOption.bind(undefined, opts)).map(optionEntry.bind(undefined, opts))));
}

function applyScaleFlags(m, opts) {
  Object.assign(setdefault(m, "scale_target", {}), Object.fromEntries(SCALE_FLAGS.filter(isGivenFlag.bind(undefined, opts)).map(scaleEntry.bind(undefined, opts))));
}

function applyOptions(m, opts) {
  applyIdentity(m, opts);
  applyScaleFlags(m, opts);
  addSources(m, opts.source ?? []);
  STEPS.forEach(addPendingStep.bind(undefined, setdefault(m, "steps", {})));
  m.updated = now();
}

function buildManifest(file, created, opts, dddDir) {
  const m = created ? freshManifest(opts, dddDir) : readManifest(file);
  if (opts.fromUnderstand) applyUnderstand(m, opts.fromUnderstand);
  applyOptions(m, opts);
  return m;
}

function glossarySeed(title) {
  return `# Ubiquitous language: ${title}\n\n## Shared\n\n_(seeded by ddd-discover, refined by ddd-define)_\n`;
}

function initReport(created, file, m) {
  return [(created ? "created " : "updated ") + file, `mode=${m.mode} depth=${m.depth} scale_target=${pyDumps(m.scale_target)}`];
}

export function initWorkspace(opts) {
  const dddDir = path.resolve(opts.dir ?? "ddd");
  fs.mkdirSync(dddDir, { recursive: true });
  const file = path.join(dddDir, "manifest.json");
  const created = !fs.existsSync(file);
  const m = buildManifest(file, created, opts, dddDir);
  writeManifest(file, m);
  const glossary = path.join(dddDir, "glossary.md");
  if (!fs.existsSync(glossary)) fs.writeFileSync(glossary, glossarySeed(m.title));
  return { path: file, stdout: initReport(created, file, m) };
}

function relToCwd(dir) {
  const rel = path.relative(process.cwd(), dir) || ".";
  return rel.split(path.sep).join("/");
}

const WALKED_STATUSES = ["done", "draft"];

function requireManifest(file) {
  return fs.existsSync(file) ? file : exitFailure(`error: ${file} not found — run ddd init first`);
}

function questionCount(oq) {
  return Array.isArray(oq) ? oq.length : (isDict(oq) ? Object.keys(oq).length : 0);
}

function countOf(doc) {
  return questionCount(isDict(doc) ? doc.open_questions : undefined);
}

function readQuestionCount(file) {
  let found = {};
  try {
    found = { open_questions: countOf(JSON.parse(fs.readFileSync(file, "utf8"))) };
  } catch {
    found = {};
  }
  return found;
}

function foundQuestions(stepJson) {
  return fs.existsSync(stepJson) ? readQuestionCount(stepJson) : {};
}

function questionsField(dir, step, opts) {
  return isGiven(opts.openQuestions) ? { open_questions: opts.openQuestions } : foundQuestions(path.join(dir, stepFolder(step), `${step}.json`));
}

function walkedField(dir, step, status, opts) {
  const walk = !isGiven(opts.artifacts) && WALKED_STATUSES.includes(status);
  const found = walk ? walkArtifacts(dir, path.join(dir, stepFolder(step))) : [];
  return found.length ? { artifacts: found } : {};
}

function markedFields(step, status, opts, dir) {
  return [
    { status, updated: now() },
    opts.mode ? { mode: opts.mode } : {},
    isGiven(opts.artifacts) ? { artifacts: opts.artifacts } : {},
    questionsField(dir, step, opts),
    walkedField(dir, step, status, opts),
    isGiven(opts.note) ? { note: opts.note } : {},
  ];
}

function markLine(step, status, entry) {
  const questions = isGiven(entry.open_questions) ? ` (${entry.open_questions} open questions)` : "";
  const n = Array.isArray(entry.artifacts) ? entry.artifacts.length : 0;
  return `${step}: ${status}${questions}${n ? `, ${n} artifacts` : ""}`;
}

function markEntry(m, fields) {
  const [step] = fields;
  return Object.assign(setdefault(setdefault(m, "steps", {}), step, {}), ...markedFields(...fields));
}

function markManifest(file, fields) {
  const m = readManifest(file);
  const entry = markEntry(m, fields);
  m.updated = now();
  writeManifest(file, m);
  return entry;
}

export function markStep(dir, step, status, opts = {}) {
  const file = requireManifest(path.join(dir, "manifest.json"));
  const entry = markManifest(file, [step, status, opts, dir]);
  return { path: file, entry, stdout: [markLine(step, status, entry)] };
}

export function stepFolder(step) {
  return `${String(STEPS.indexOf(step) + 1).padStart(2, "0")}-${step}`;
}

function walkArtifacts(dir, folder) {
  const base = /[\\/]$/.test(dir) ? dir : path.dirname(path.resolve(dir));
  const out = [];
  const walk = (d) => {
    let entries;
    try { entries = fs.readdirSync(d, { withFileTypes: true }); } catch { return; }
    for (const ent of entries) {
      const p = path.join(d, ent.name);
      if (ent.isDirectory()) walk(p);
      else if (ent.isFile() && !ent.name.startsWith(".")) out.push(path.relative(base, p).split(path.sep).join("/"));
    }
  };
  walk(folder);
  return out.sort(cmpStr);
}

export function stamp(file, ts = now()) {
  const d = JSON.parse(fs.readFileSync(file, "utf8"));
  d.produced_at = ts;
  writeJson(file, d);
  return `${file}: produced_at=${ts}`;
}

function isDict(v) {
  return v !== null && typeof v === "object" && !Array.isArray(v);
}

function setdefault(obj, key, value) {
  if (!Object.prototype.hasOwnProperty.call(obj, key)) obj[key] = value;
  return obj[key];
}

function cmpStr(a, b) {
  return a < b ? -1 : a > b ? 1 : 0;
}
