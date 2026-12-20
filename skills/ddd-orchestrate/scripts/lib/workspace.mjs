import fs from "node:fs";
import path from "node:path";

export const STEPS = ["understand", "discover", "decompose", "strategize", "connect", "organise", "balance", "define", "code", "contracts"];
export const FOLDER = Object.fromEntries(STEPS.map((s, i) => [s, `${String(i + 1).padStart(2, "0")}-${s}`]));
export const STEP_NO = Object.fromEntries(STEPS.map((s, i) => [s, i + 1]));

const CONTEXT_KEYED = new Set(["define.canvases", "code.contexts"]);

export function loadJson(file) {
  try {
    return JSON.parse(fs.readFileSync(file, "utf8"));
  } catch {
    return null;
  }
}

export function projectRoot(dddDir, manifest) {
  const rel = String((manifest && manifest.ddd_dir) || "ddd").replace(/^\/+|\/+$/g, "");
  const d = dddDir.replace(/[\\/]+$/, "");
  const unix = d.split(path.sep).join("/");
  if (unix.endsWith("/" + rel)) return d.slice(0, d.length - rel.length - 1);
  return path.dirname(d);
}

export function resolvePath(p, dddDir, manifest) {
  if (!p) return null;
  if (path.isAbsolute(p)) return p;
  return path.join(projectRoot(dddDir, manifest), p);
}

export function pathExists(p, dddDir, manifest) {
  if (!p) return true;
  return fs.existsSync(resolvePath(p, dddDir, manifest));
}

export function loadWorkspace(dddDirIn) {
  const dddDir = path.resolve(dddDirIn);
  const manifest = loadJson(path.join(dddDir, "manifest.json"));
  const root = projectRoot(dddDir, manifest);
  const steps = {};
  const files = {};
  const problems = [];
  for (const s of STEPS) {
    const file = path.join(dddDir, FOLDER[s], `${s}.json`);
    if (!fs.existsSync(file)) continue;
    try {
      steps[s] = JSON.parse(fs.readFileSync(file, "utf8"));
      files[s] = file;
    } catch (e) {
      problems.push({ step: s, path: file, error: e.message });
    }
  }
  const glossaryPath = path.join(dddDir, "glossary.md");
  const glossary = fs.existsSync(glossaryPath) ? fs.readFileSync(glossaryPath, "utf8") : null;
  const schemas = loadSchemas(dddDir, manifest, steps.contracts);
  const index = buildIndex(steps);
  return { dddDir, projectRoot: root, manifest, steps, files, problems, schemas, glossary, glossaryPath, index };
}

function loadSchemas(dddDir, manifest, contracts) {
  const out = {};
  const schemaDir = path.join(dddDir, FOLDER.contracts, "schemas");
  const exampleDir = path.join(dddDir, FOLDER.contracts, "examples");
  const add = (id, schemaPath) => {
    if (out[id]) return out[id];
    const examplePath = path.join(exampleDir, `${id}.json`);
    const invalidPath = path.join(exampleDir, `${id}.invalid.json`);
    out[id] = {
      id,
      path: schemaPath,
      schema: schemaPath && fs.existsSync(schemaPath) ? loadJson(schemaPath) : null,
      examplePath,
      example: fs.existsSync(examplePath) ? loadJson(examplePath) : null,
      invalidPath,
      invalid: fs.existsSync(invalidPath) ? loadJson(invalidPath) : null,
      entry: null,
    };
    return out[id];
  };
  for (const entry of asList(contracts && contracts.entries)) {
    if (!isDict(entry) || typeof entry.id !== "string") continue;
    const schemaPath = typeof entry.schema === "string" ? resolvePath(entry.schema, dddDir, manifest) : path.join(schemaDir, `${entry.id}.schema.json`);
    const rec = add(entry.id, schemaPath);
    rec.entry = entry;
    if (typeof entry.example === "string") {
      rec.examplePath = resolvePath(entry.example, dddDir, manifest);
      rec.example = fs.existsSync(rec.examplePath) ? loadJson(rec.examplePath) : null;
    }
  }
  if (fs.existsSync(schemaDir)) {
    for (const name of fs.readdirSync(schemaDir).sort()) {
      if (!name.endsWith(".schema.json")) continue;
      add(name.slice(0, -".schema.json".length), path.join(schemaDir, name));
    }
  }
  return out;
}

export function buildIndex(steps) {
  const index = new Map();
  const byObject = new Map();
  const register = (id, step, collection, objPath, idKey, object) => {
    const key = `${step}:${collection}:${id}`;
    if (index.has(key)) return index.get(key);
    const entry = { id, key, step, collection, path: objPath, idKey, object, referencedBy: [], also: [] };
    index.set(key, entry);
    for (const alias of [`${step}:${id}`, id]) {
      if (!index.has(alias)) index.set(alias, entry);
      else if (!index.get(alias).also.includes(key) && index.get(alias) !== entry) index.get(alias).also.push(key);
    }
    byObject.set(object, entry);
    return entry;
  };

  for (const step of STEPS) {
    const doc = steps[step];
    if (!isDict(doc)) continue;
    walk(doc, step, (value, p, parent, key) => {
      if (!Array.isArray(parent) || !isDict(value)) return;
      const collection = collectionOf(p);
      if (collection === "decisions.options") return;
      const qualified = `${step}.${collection}`;
      let idKey = null;
      if (isId(value.id)) idKey = "id";
      else if (CONTEXT_KEYED.has(qualified) && isId(value.context)) idKey = "context";
      if (!idKey) return;
      const id = String(value[idKey]);
      register(id, step, collection, p, idKey, value);
      if (collection === "decisions" && idKey === "id") {
        asList(value.options).forEach((opt, i) => {
          if (isDict(opt) && isId(opt.id)) register(`${id}.${opt.id}`, step, "decisions.options", `${p}.options[${i}]`, "id", opt);
        });
      }
    });
  }

  for (const step of STEPS) {
    const doc = steps[step];
    if (!isDict(doc)) continue;
    walk(doc, step, (value, p, parent, key) => {
      if (typeof value !== "string" || !value) return;
      if (isDict(parent)) {
        const own = byObject.get(parent);
        if (own && key === own.idKey) return;
        if (own && own.collection === "decisions.options" && key === "id") return;
      }
      let target = null;
      if (isDict(parent) && key === "chosen") {
        const own = byObject.get(parent);
        if (own && own.collection === "decisions") target = index.get(`${step}:decisions.options:${own.id}.${value}`) || null;
      }
      if (!target) target = resolveId(index, value, step);
      if (target) target.referencedBy.push({ step, path: p });
    });
  }
  return index;
}

export function resolveId(index, value, step) {
  return index.get(`${step}:${value}`) || index.get(value) || null;
}

export function usesOf(index, id) {
  const first = index.get(id);
  if (!first) return [];
  const seen = new Set();
  const out = [];
  for (const e of [first, ...first.also.map((k) => index.get(k)).filter(Boolean)]) {
    for (const r of e.referencedBy) {
      const k = `${r.step} ${r.path}`;
      if (!seen.has(k)) { seen.add(k); out.push(r); }
    }
  }
  return out;
}

const PLAIN_KEY = /^[A-Za-z_$][A-Za-z0-9_$-]*$/;

function segment(key) {
  if (typeof key === "number") return `[${key}]`;
  return PLAIN_KEY.test(key) ? `.${key}` : `[${JSON.stringify(key)}]`;
}

function walk(doc, step, visit) {
  const rec = (value, p) => {
    if (Array.isArray(value)) {
      value.forEach((item, i) => { const q = `${p}[${i}]`; visit(item, q, value, i); rec(item, q); });
    } else if (isDict(value)) {
      for (const k of Object.keys(value)) { const q = p + segment(k); visit(value[k], q, value, k); rec(value[k], q); }
    }
  };
  rec(doc, step);
}

export function parsePath(p) {
  const parts = [];
  let i = 0;
  const readWord = () => { const m = /^[^.[]+/.exec(p.slice(i)); i += m[0].length; return m[0]; };
  parts.push(readWord());
  while (i < p.length) {
    if (p[i] === ".") { i++; parts.push(readWord()); continue; }
    if (p[i] === "[") {
      if (p[i + 1] === '"') {
        const end = findStringEnd(p, i + 1);
        parts.push(JSON.parse(p.slice(i + 1, end + 1)));
        i = end + 2;
      } else {
        const end = p.indexOf("]", i);
        parts.push(parseInt(p.slice(i + 1, end), 10));
        i = end + 1;
      }
      continue;
    }
    throw new Error(`bad path: ${p}`);
  }
  return parts;
}

function findStringEnd(s, start) {
  for (let j = start + 1; j < s.length; j++) {
    if (s[j] === "\\") { j++; continue; }
    if (s[j] === '"') return j;
  }
  throw new Error(`unterminated key in path: ${s}`);
}

export function followPath(steps, p) {
  const [step, ...rest] = parsePath(p);
  let node = steps[step];
  for (const seg of rest) {
    if (node === null || typeof node !== "object") return undefined;
    if (Array.isArray(node) ? typeof seg !== "number" : typeof seg !== "string") return undefined;
    if (!Object.prototype.hasOwnProperty.call(node, seg)) return undefined;
    node = node[seg];
  }
  return node;
}

export function collectionOf(p) {
  return parsePath(p).slice(1).filter((seg) => typeof seg === "string").join(".");
}

function isId(v) {
  return (typeof v === "string" && v.length > 0) || (typeof v === "number" && Number.isFinite(v));
}

function isDict(v) {
  return v !== null && typeof v === "object" && !Array.isArray(v);
}

function asList(v) {
  return Array.isArray(v) ? v : [];
}
