import fs from "node:fs";
import path from "node:path";
import { pyRepr, pyStr } from "../../lib/jsonschema.mjs";

export class UsageError extends Error {}

const HELP_NAMES = new Set(["-h", "--help"]);

function raise(message) {
  throw new UsageError(message);
}

const expect = (ok, message) => ok || raise(message);
const looksLikeOption = (a) => a.startsWith("-") && a.length > 1 && !/^-\d/.test(a);
const quoted = (choice) => `'${choice}'`;
const startsWith = (prefix) => (name) => name.startsWith(prefix);
const defaultOf = (o) => (o.action === "store_true" ? false : (o.default ?? null));
const destDefault = (o) => [o.dest, defaultOf(o)];
const aliasOf = (o) => (alias) => [alias, o];
const optionNames = ([name, o]) => [[name, o], ...(o.aliases ?? []).map(aliasOf(o))];
const assignTo = (res, values) => (ps, i) => { res[ps.dest] = values[i]; };

function argKind(arg, onlyPositional) {
  return onlyPositional ? "onPositional"
    : arg === "--" ? "onSeparator"
      : looksLikeOption(arg) ? "onOption" : "onPositional";
}

function splitInline(arg) {
  const at = arg.indexOf("=");
  return at === -1 ? [arg, undefined] : [arg.slice(0, at), arg.slice(at + 1)];
}

function resolveName(byName, longNames, given, arg) {
  const matches = byName.has(given) ? [given] : longNames.filter(startsWith(given));
  expect(matches.length < 2, `ambiguous option: ${given} could match ${matches.join(", ")}`);
  expect(matches.length > 0, `unrecognized arguments: ${arg}`);
  return matches[0];
}

function checkChoice(name, choices, value) {
  const allowed = choices ?? [value];
  expect(allowed.includes(value), `argument ${name}: invalid choice: '${value}' (choose from ${allowed.map(quoted).join(", ")})`);
}

function assignPositionals(spec, values, res) {
  const specs = spec.positionals ?? [];
  expect(values.length >= specs.length, `the following arguments are required: ${specs[values.length]?.dest}`);
  expect(values.length <= specs.length, `unrecognized arguments: ${values.slice(specs.length).join(" ")}`);
  specs.forEach(assignTo(res, values));
  return res;
}

class ArgvParser {
  constructor(spec, argv) {
    this.spec = spec;
    this.argv = argv;
    this.res = Object.fromEntries(Object.values(spec.options).map(destDefault));
    this.byName = new Map(Object.entries(spec.options).flatMap(optionNames));
    this.longNames = Object.keys(spec.options);
    this.values = [];
    this.onlyPositional = false;
    this.i = 0;
  }

  parse() {
    const argv = this.argv;
    let help = false;
    while (!help && this.i < argv.length) help = this.step(argv[this.i++]);
    return help ? { help: true } : assignPositionals(this.spec, this.values, this.res);
  }

  step(arg) {
    return this[argKind(arg, this.onlyPositional)](arg);
  }

  onSeparator() {
    this.onlyPositional = true;
    return false;
  }

  onPositional(arg) {
    this.values.push(arg);
    return false;
  }

  onOption(arg) {
    const [given, inline] = splitInline(arg);
    if (HELP_NAMES.has(given)) return true;
    const name = resolveName(this.byName, this.longNames, given, arg);
    const o = this.byName.get(name);
    this[o.action === "store_true" ? "flag" : "value"](name, o, inline);
    return false;
  }

  flag(name, o, inline) {
    expect(inline === undefined, `argument ${name}: ignored explicit argument '${inline}'`);
    this.res[o.dest] = true;
  }

  value(name, o, inline) {
    const value = inline ?? this.nextValue(name);
    checkChoice(name, o.choices, value);
    this.res[o.dest] = value;
  }

  nextValue(name) {
    const next = this.argv[this.i];
    expect(this.i < this.argv.length && !(looksLikeOption(next) && next !== "--"), `argument ${name}: expected one argument`);
    this.i++;
    return next;
  }
}

export function parseArgs(spec, argv) {
  return new ArgvParser(spec, argv).parse();
}

export async function runCommand({ prog, usage, doc, spec }, argv, body) {
  const err = (s) => process.stderr.write(s);
  let a;
  try {
    a = parseArgs(spec, argv);
  } catch (e) {
    if (e instanceof UsageError) {
      err(`usage: ${prog} ${usage}\n${prog}: error: ${e.message}\n`);
      return 2;
    }
    throw e;
  }
  if (a.help) {
    process.stdout.write(`usage: ${prog} ${usage}\n\n${doc}\n`);
    return 0;
  }
  return body(a);
}

export function readJson(file) {
  let text;
  try {
    text = fs.readFileSync(file, "utf8");
  } catch (e) {
    if (e.code === "ENOENT") return { error: `[Errno 2] No such file or directory: ${pyRepr(file)}` };
    if (e.code === "EISDIR") return { error: `[Errno 21] Is a directory: ${pyRepr(file)}` };
    if (e.code === "EACCES") return { error: `[Errno 13] Permission denied: ${pyRepr(file)}` };
    return { error: e.message };
  }
  try {
    return { doc: JSON.parse(text) };
  } catch (e) {
    return { error: e.message };
  }
}

export function manifestTitle(dir, override) {
  if (truthy(override)) return override;
  const mpath = path.join(dir, "manifest.json");
  if (fs.existsSync(mpath)) {
    try {
      const m = JSON.parse(fs.readFileSync(mpath, "utf8"));
      if (truthy(get(m, "title"))) return get(m, "title");
      if (truthy(get(m, "project"))) return get(m, "project");
      return "project";
    } catch {
    }
  }
  return "project";
}

export const isDict = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
export const has = (o, k) => isDict(o) && Object.prototype.hasOwnProperty.call(o, k);
export const get = (o, k, dflt = null) => (has(o, k) ? o[k] : dflt);
export const truthy = (v) => !(v === null || v === undefined || v === false || v === 0 || v === "" ||
  (Array.isArray(v) && v.length === 0) || (isDict(v) && Object.keys(v).length === 0));
export function listOr(v) {
  if (!truthy(v)) return [];
  return Array.isArray(v) ? v : (isDict(v) ? Object.keys(v) : Array.from(String(v)));
}
export const dicts = (v) => listOr(v).filter(isDict);
export { pyStr, pyRepr };
export const strOrEmpty = (v) => (v === null || v === undefined ? "" : pyStr(v));
export function cmp(a, b) {
  const na = typeof a === "number" || typeof a === "boolean";
  const nb = typeof b === "number" || typeof b === "boolean";
  if (na && nb) return Number(a) - Number(b);
  if (na !== nb) return na ? -1 : 1;
  const sa = String(a);
  const sb = String(b);
  return sa < sb ? -1 : sa > sb ? 1 : 0;
}
export function cmpTuple(a, b) {
  for (let i = 0; i < Math.min(a.length, b.length); i++) {
    const c = cmp(a[i], b[i]);
    if (c) return c;
  }
  return a.length - b.length;
}
export function sortedBy(items, key) {
  return items.map((x, i) => [key(x), i, x]).sort((p, q) => cmpTuple(p[0], q[0]) || p[1] - q[1]).map((t) => t[2]);
}
export function byId(items) {
  const m = new Map();
  for (const x of dicts(items)) {
    const id = get(x, "id");
    if (id !== null) m.set(id, x);
  }
  return m;
}
