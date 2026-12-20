import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const HERE = path.dirname(fileURLToPath(import.meta.url));
export const SCHEMA_DIR = path.resolve(HERE, "..", "schemas");

export const SCHEMA_KEYWORDS = new Set([
  "$schema", "$id", "$ref", "$defs", "definitions", "$comment", "$anchor",
  "title", "description", "default", "examples", "deprecated", "readOnly", "writeOnly", "format",
  "type", "enum", "const",
  "required", "properties", "patternProperties", "additionalProperties", "propertyNames",
  "dependentRequired", "dependentSchemas", "minProperties", "maxProperties",
  "items", "prefixItems", "contains", "minItems", "maxItems", "uniqueItems", "minContains", "maxContains",
  "minLength", "maxLength", "pattern",
  "minimum", "maximum", "exclusiveMinimum", "exclusiveMaximum", "multipleOf",
  "allOf", "anyOf", "oneOf", "not", "if", "then", "else",
]);
const SUB_ONE = ["additionalProperties", "propertyNames", "contains", "not", "if", "then", "else", "items"];
const SUB_MAP = ["properties", "patternProperties", "$defs", "definitions", "dependentSchemas"];
const SUB_LIST = ["allOf", "anyOf", "oneOf", "prefixItems"];
const CONDITIONAL_KEYWORDS = ["anyOf", "oneOf", "allOf", "not", "if", "const", "dependentRequired", "dependentSchemas"];

const isDict = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
const isInt = (v) => typeof v === "number" && Number.isInteger(v);
const isNum = (v) => typeof v === "number" && Number.isFinite(v);
const has = (o, k) => isDict(o) && Object.prototype.hasOwnProperty.call(o, k);
const get = (o, k) => (has(o, k) ? o[k] : null);

export function pyTypeName(v) {
  if (v === null || v === undefined) return "NoneType";
  if (typeof v === "boolean") return "bool";
  if (typeof v === "number") return Number.isInteger(v) ? "int" : "float";
  if (typeof v === "string") return "str";
  if (Array.isArray(v)) return "list";
  return "dict";
}

export function pyNum(n) {
  if (Number.isInteger(n)) return Math.abs(n) < 1e21 ? String(n) : BigInt(n).toString();
  if (!Number.isFinite(n)) return Number.isNaN(n) ? "nan" : (n < 0 ? "-inf" : "inf");
  let [mant, exp] = n.toExponential().split("e");
  const e = parseInt(exp, 10);
  const neg = mant.startsWith("-");
  if (neg) mant = mant.slice(1);
  const digits = mant.replace(".", "");
  let out;
  if (e >= -4 && e < 16) {
    if (e >= 0) {
      const intPart = digits.slice(0, e + 1).padEnd(e + 1, "0");
      const frac = digits.slice(e + 1);
      out = `${intPart}.${frac || "0"}`;
    } else {
      out = `0.${"0".repeat(-e - 1)}${digits}`;
    }
  } else {
    const m = digits.length > 1 ? `${digits[0]}.${digits.slice(1)}` : digits;
    out = `${m}e${e < 0 ? "-" : "+"}${String(Math.abs(e)).padStart(2, "0")}`;
  }
  return (neg ? "-" : "") + out;
}

export function pyStrRepr(s) {
  const q = s.includes("'") && !s.includes('"') ? '"' : "'";
  let out = q;
  for (const ch of s) {
    const c = ch.codePointAt(0);
    if (ch === "\\") out += "\\\\";
    else if (ch === q) out += `\\${q}`;
    else if (ch === "\n") out += "\\n";
    else if (ch === "\r") out += "\\r";
    else if (ch === "\t") out += "\\t";
    else if (c < 0x20 || c === 0x7f) out += `\\x${c.toString(16).padStart(2, "0")}`;
    else if (c >= 0x80 && c <= 0xa0) out += `\\x${c.toString(16)}`;
    else out += ch;
  }
  return out + q;
}

export function pyRepr(v) {
  if (v === null || v === undefined) return "None";
  if (typeof v === "boolean") return v ? "True" : "False";
  if (typeof v === "number") return pyNum(v);
  if (typeof v === "string") return pyStrRepr(v);
  if (Array.isArray(v)) return `[${v.map(pyRepr).join(", ")}]`;
  return `{${Object.keys(v).map((k) => `${pyStrRepr(k)}: ${pyRepr(v[k])}`).join(", ")}}`;
}

export function pyStr(v) {
  return typeof v === "string" ? v : pyRepr(v);
}

export function pyDumps(v, { indent = null, sortKeys = false, ensureAscii = true } = {}) {
  const str = (s) => {
    let out = '"';
    for (let i = 0; i < s.length; i++) {
      const ch = s[i];
      const c = s.charCodeAt(i);
      if (ch === '"') out += '\\"';
      else if (ch === "\\") out += "\\\\";
      else if (ch === "\n") out += "\\n";
      else if (ch === "\r") out += "\\r";
      else if (ch === "\t") out += "\\t";
      else if (ch === "\b") out += "\\b";
      else if (ch === "\f") out += "\\f";
      else if (c < 0x20 || (ensureAscii && c > 0x7e)) out += `\\u${c.toString(16).padStart(4, "0")}`;
      else out += ch;
    }
    return out + '"';
  };
  const walk = (x, level) => {
    if (x === null || x === undefined) return "null";
    if (typeof x === "boolean") return x ? "true" : "false";
    if (typeof x === "number") return Number.isFinite(x) ? pyNum(x) : (Number.isNaN(x) ? "NaN" : (x < 0 ? "-Infinity" : "Infinity"));
    if (typeof x === "string") return str(x);
    const isArr = Array.isArray(x);
    const keys = isArr ? null : (sortKeys ? Object.keys(x).sort(cmpStr) : Object.keys(x));
    const n = isArr ? x.length : keys.length;
    if (n === 0) return isArr ? "[]" : "{}";
    const items = isArr ? x.map((it) => walk(it, level + 1)) : keys.map((k) => `${str(k)}: ${walk(x[k], level + 1)}`);
    if (indent === null) return isArr ? `[${items.join(", ")}]` : `{${items.join(", ")}}`;
    const pad = " ".repeat(indent * (level + 1));
    const end = " ".repeat(indent * level);
    return `${isArr ? "[" : "{"}\n${items.map((it) => pad + it).join(",\n")}\n${end}${isArr ? "]" : "}"}`;
  };
  return walk(v, 0);
}

function cmpStr(a, b) {
  return a < b ? -1 : a > b ? 1 : 0;
}

export function pyEq(a, b) {
  const numLike = (v) => typeof v === "number" || typeof v === "boolean";
  if (numLike(a) && numLike(b)) return Number(a) === Number(b);
  if (a === null || b === null || a === undefined || b === undefined) return (a ?? null) === (b ?? null);
  if (typeof a !== typeof b) return false;
  if (typeof a !== "object") return a === b;
  if (Array.isArray(a) !== Array.isArray(b)) return false;
  if (Array.isArray(a)) return a.length === b.length && a.every((x, i) => pyEq(x, b[i]));
  const ka = Object.keys(a);
  const kb = Object.keys(b);
  return ka.length === kb.length && ka.every((k) => has(b, k) && pyEq(a[k], b[k]));
}

function pyLen(v) {
  if (typeof v === "string") return [...v].length;
  if (Array.isArray(v)) return v.length;
  return Object.keys(v).length;
}

function compileRe(pat) {
  try { return new RegExp(pat); } catch { return null; }
}

export function typeOk(value, t) {
  if (Array.isArray(t)) return t.some((x) => typeOk(value, x));
  switch (t) {
    case "string": return typeof value === "string";
    case "integer": return isInt(value);
    case "number": return isNum(value);
    case "boolean": return typeof value === "boolean";
    case "array": return Array.isArray(value);
    case "object": return isDict(value);
    case "null": return value === null || value === undefined;
    default: return true;
  }
}

export function vocabProblems(schema, p, out) {
  if (!isDict(schema)) return;
  for (const k of Object.keys(schema)) {
    if (!SCHEMA_KEYWORDS.has(k)) {
      out.push(`${p}: '${k}' is not a JSON Schema keyword, so no validator reads it and ` +
        "whatever it says is unenforced (use a keyword, or move it into `description`)");
    }
  }
  const ref = get(schema, "$ref");
  if (typeof ref === "string" && !ref.startsWith("#")) {
    out.push(`${p}.$ref: '${ref}' is not a local reference (#/...) — this checker cannot ` +
      "follow it, so that subschema is never applied");
  }
  for (const k of SUB_ONE) if (isDict(get(schema, k))) vocabProblems(schema[k], `${p}.${k}`, out);
  for (const k of SUB_MAP) {
    if (isDict(get(schema, k))) for (const [name, sub] of Object.entries(schema[k])) vocabProblems(sub, `${p}.${k}.${name}`, out);
  }
  for (const k of SUB_LIST) {
    if (Array.isArray(get(schema, k))) schema[k].forEach((sub, i) => vocabProblems(sub, `${p}.${k}[${i}]`, out));
  }
}

export function hasConditional(schema) {
  if (!isDict(schema)) return false;
  if (CONDITIONAL_KEYWORDS.some((k) => has(schema, k))) return true;
  for (const k of SUB_ONE) if (hasConditional(get(schema, k))) return true;
  for (const k of SUB_MAP) {
    if (isDict(get(schema, k)) && Object.values(schema[k]).some(hasConditional)) return true;
  }
  for (const k of SUB_LIST) {
    if (Array.isArray(get(schema, k)) && schema[k].some(hasConditional)) return true;
  }
  return false;
}

export function resolveRef(schema, root, depth = 0) {
  while (isDict(schema) && typeof get(schema, "$ref") === "string" && depth < 20) {
    const ref = schema.$ref;
    if (!ref.startsWith("#")) return schema;
    let node = root;
    for (let part of ref.replace(/^#+/, "").split("/").filter(Boolean)) {
      part = part.replace(/~1/g, "/").replace(/~0/g, "~");
      if (Array.isArray(node)) {
        if (!/^\s*[+-]?\d+\s*$/.test(part)) return schema;
        const i = parseInt(part, 10);
        const idx = i < 0 ? node.length + i : i;
        if (idx < 0 || idx >= node.length) return schema;
        node = node[idx];
      } else if (isDict(node) && has(node, part)) {
        node = node[part];
      } else {
        return schema;
      }
    }
    schema = node;
    depth += 1;
  }
  return schema;
}

function valid(value, schema, root) {
  const probs = [];
  checkSchema(value, schema, "", probs, root);
  return probs.length === 0;
}

export function checkSchema(value, schema, p, out, root = null) {
  const top = root === null || root === undefined ? schema : root;
  out.push(...schemaProblems(value === undefined ? null : value, resolveRef(schema, top), p, top));
}

function checked(value, schema, p, root) {
  const out = [];
  checkSchema(value, schema, p, out, root);
  return out;
}

function lineIf(failed, line) {
  return failed ? [line] : [];
}

function runCheck(value, schema, p, root, check) {
  return check(value, schema, p, root);
}

function schemaProblems(value, schema, p, root) {
  return schema === false ? [`${p}: schema is \`false\` — nothing is allowed here`] : dictSchemaProblems(value, schema, p, root);
}

function dictSchemaProblems(value, schema, p, root) {
  return isDict(schema) ? typedProblems(value, schema, p, root) : [];
}

function typedProblems(value, schema, p, root) {
  const t = get(schema, "type");
  const mismatch = truthy(t) && !typeOk(value, t);
  return mismatch ? [`${p}: expected ${pyStr(t)}, got ${pyTypeName(value)}`] : KEYWORD_CHECKS.flatMap(runCheck.bind(undefined, value, schema, p, root));
}

function enumProblems(value, schema, p) {
  return lineIf(has(schema, "enum") && !pyIn(value, schema.enum), `${p}: ${pyRepr(value)} not in ${pyRepr(schema.enum)}`);
}

function constProblems(value, schema, p) {
  return lineIf(has(schema, "const") && !pyEq(value, schema.const), `${p}: ${pyRepr(value)} is not the required const ${pyRepr(schema.const)}`);
}

function allOfProblems(value, schema, p, root) {
  return asList(get(schema, "allOf")).flatMap(subschemaProblems.bind(undefined, value, p, root));
}

function subschemaProblems(value, p, root, sub) {
  return checked(value, sub, p, root);
}

function isValidAgainst(value, root, sub) {
  return valid(value, sub, root);
}

function anyOfProblems(value, schema, p, root) {
  const anyOf = get(schema, "anyOf");
  const none = Array.isArray(anyOf) && !anyOf.some(isValidAgainst.bind(undefined, value, root));
  return lineIf(none, `${p}: matches none of the ${asList(anyOf).length} anyOf alternatives`);
}

function oneOfProblems(value, schema, p, root) {
  const oneOf = get(schema, "oneOf");
  return Array.isArray(oneOf) ? oneOfCountProblems(value, oneOf, p, root) : [];
}

function oneOfCountProblems(value, oneOf, p, root) {
  const n = oneOf.filter(isValidAgainst.bind(undefined, value, root)).length;
  return lineIf(n !== 1, `${p}: matches ${n} of the ${oneOf.length} oneOf alternatives (exactly one must match)`);
}

function notProblems(value, schema, p, root) {
  return lineIf(has(schema, "not") && valid(value, schema.not, root), `${p}: matches the \`not\` subschema, which forbids it`);
}

function conditionalProblems(value, schema, p, root) {
  return has(schema, "if") ? branchProblems(value, schema, p, root) : [];
}

function branchProblems(value, schema, p, root) {
  const branch = valid(value, schema.if, root) ? "then" : "else";
  return has(schema, branch) ? checked(value, schema[branch], p, root) : [];
}

function isKindOf(value, kind) {
  return kind.is(value);
}

function kindProblems(value, schema, p, root) {
  const kind = VALUE_KINDS.find(isKindOf.bind(undefined, value));
  return kind ? kind.checks.flatMap(runCheck.bind(undefined, value, schema, p, root)) : [];
}

function minCountLine(n, amount, p, key, limit) {
  return lineIf(isInt(limit) && n < limit, `${p}: ${amount}, ${key} is ${limit}`);
}

function maxCountLine(n, amount, p, key, limit) {
  return lineIf(isInt(limit) && n > limit, `${p}: ${amount}, ${key} is ${limit}`);
}

function countProblems(n, amount, schema, p, [minKey, maxKey]) {
  return [...minCountLine(n, amount, p, minKey, get(schema, minKey)), ...maxCountLine(n, amount, p, maxKey, get(schema, maxKey))];
}

function isMissingFrom(value, key) {
  return !has(value, key);
}

function missingKeyLine(p, key) {
  return `${p}: missing required key '${key}'`;
}

function requiredProblems(value, schema, p) {
  return asList(get(schema, "required")).filter(isMissingFrom.bind(undefined, value)).map(missingKeyLine.bind(undefined, p));
}

function partnerLine(p, key, partner) {
  return `${p}: '${key}' is present, so '${partner}' is required too`;
}

function dependentRequiredLines(value, p, [key, needed]) {
  return has(value, key) ? asList(needed).filter(isMissingFrom.bind(undefined, value)).map(partnerLine.bind(undefined, p, key)) : [];
}

function dependentRequiredProblems(value, schema, p) {
  return Object.entries(orDict(get(schema, "dependentRequired"))).flatMap(dependentRequiredLines.bind(undefined, value, p));
}

function dependentSchemaLines(value, p, root, [key, sub]) {
  return has(value, key) ? checked(value, sub, p, root) : [];
}

function dependentSchemaProblems(value, schema, p, root) {
  return Object.entries(orDict(get(schema, "dependentSchemas"))).flatMap(dependentSchemaLines.bind(undefined, value, p, root));
}

function propertyCountProblems(value, schema, p) {
  const n = pyLen(value);
  return countProblems(n, `has ${n} propertie(s)`, schema, p, ["minProperties", "maxProperties"]);
}

function propertyLines(value, p, root, [key, sub]) {
  return has(value, key) ? checked(value[key], sub, `${p}.${key}`, root) : [];
}

function propertiesProblems(value, schema, p, root) {
  return Object.entries(orDict(get(schema, "properties"))).flatMap(propertyLines.bind(undefined, value, p, root));
}

function matchesRe(rx, key) {
  return rx.test(key);
}

function keyedProblems(value, sub, p, root, key) {
  return checked(value[key], sub, `${p}.${key}`, root);
}

function patternLines(value, p, root, [pat, sub]) {
  const rx = compileRe(pat);
  return rx ? Object.keys(value).filter(matchesRe.bind(undefined, rx)).flatMap(keyedProblems.bind(undefined, value, sub, p, root)) : [`${p}: patternProperties key '${pat}' is not a valid regex`];
}

function patternPropertiesProblems(value, schema, p, root) {
  return Object.entries(orDict(get(schema, "patternProperties"))).flatMap(patternLines.bind(undefined, value, p, root));
}

function keyNameProblems(sub, p, root, key) {
  return checked(key, sub, `${p}.<key ${key}>`, root);
}

function propertyNamesProblems(value, schema, p, root) {
  return has(schema, "propertyNames") ? Object.keys(value).flatMap(keyNameProblems.bind(undefined, schema.propertyNames, p, root)) : [];
}

function patternMatches(key, pat) {
  const rx = compileRe(pat);
  return rx ? rx.test(key) : false;
}

function isUncovered(schema, key) {
  return !has(orDict(get(schema, "properties")), key) && !Object.keys(orDict(get(schema, "patternProperties"))).some(patternMatches.bind(undefined, key));
}

function additionalLines(value, ap, p, root, key) {
  return ap === false ? [`${p}.${key}: additional property not allowed`] : (isDict(ap) ? checked(value[key], ap, `${p}.${key}`, root) : []);
}

function additionalPropertiesProblems(value, schema, p, root) {
  const ap = get(schema, "additionalProperties");
  const checksKeys = ap !== null && ap !== true;
  return checksKeys ? Object.keys(value).filter(isUncovered.bind(undefined, schema)).flatMap(additionalLines.bind(undefined, value, ap, p, root)) : [];
}

function indexedProblems(value, p, root, sub, i) {
  return checked(value[i], sub, `${p}[${i}]`, root);
}

function prefixItemsProblems(value, schema, p, root) {
  return asList(get(schema, "prefixItems")).slice(0, value.length).flatMap(indexedProblems.bind(undefined, value, p, root));
}

function restItemProblems(items, rest, p, root, item, j) {
  return checked(item, items, `${p}[${rest + j}]`, root);
}

function restProblems(value, items, rest, p, root) {
  const extra = value.length - rest;
  return items === false ? lineIf(extra > 0, `${p}: ${extra} extra item(s) but items is \`false\``) : value.slice(rest).flatMap(restItemProblems.bind(undefined, items, rest, p, root));
}

function itemsProblems(value, schema, p, root) {
  const rest = asList(get(schema, "prefixItems")).length;
  return has(schema, "items") && schema.items !== true ? restProblems(value, schema.items, rest, p, root) : [];
}

function itemCountProblems(value, schema, p) {
  return countProblems(value.length, `has ${value.length} item(s)`, schema, p, ["minItems", "maxItems"]);
}

function sortedDump(item) {
  return pyDumps(item, { sortKeys: true, ensureAscii: false });
}

function isLaterCopy(key, i, keys) {
  return keys.indexOf(key) < i;
}

function uniqueItemsProblems(value, schema, p) {
  const repeat = get(schema, "uniqueItems") === true ? value.map(sortedDump).find(isLaterCopy) : undefined;
  return lineIf(repeat !== undefined, `${p}: uniqueItems, but ${repeat} appears more than once`);
}

function isItemValid(sub, root, item) {
  return valid(item, sub, root);
}

function containsCountProblems(hits, schema, p) {
  const lo = has(schema, "minContains") ? schema.minContains : 1;
  const hi = get(schema, "maxContains");
  return [...lineIf(isInt(lo) && hits < lo, `${p}: ${hits} item(s) match \`contains\`, minContains is ${lo}`), ...lineIf(isInt(hi) && hits > hi, `${p}: ${hits} item(s) match \`contains\`, maxContains is ${hi}`)];
}

function containsProblems(value, schema, p, root) {
  return has(schema, "contains") ? containsCountProblems(value.filter(isItemValid.bind(undefined, schema.contains, root)).length, schema, p) : [];
}

function lengthProblems(value, schema, p) {
  const n = pyLen(value);
  return countProblems(n, `${n} character(s)`, schema, p, ["minLength", "maxLength"]);
}

function patternLine(value, pat, p) {
  const rx = compileRe(pat);
  return rx ? lineIf(!rx.test(value), `${p}: ${pyRepr(value)} does not match pattern ${pyRepr(pat)}`) : [`${p}: pattern ${pyRepr(pat)} is not a valid regex`];
}

function patternProblems(value, schema, p) {
  const pat = get(schema, "pattern");
  return typeof pat === "string" ? patternLine(value, pat, p) : [];
}

function boundLine(value, schema, p, bound) {
  const b = get(schema, bound.key);
  return lineIf(isNum(b) && !bound.ok(value, b), `${p}: ${pyNum(value)} is ${bound.word} ${pyNum(b)}`);
}

function boundProblems(value, schema, p) {
  return NUMBER_BOUNDS.flatMap(boundLine.bind(undefined, value, schema, p));
}

function multipleOfProblems(value, schema, p) {
  const mo = get(schema, "multipleOf");
  return lineIf(isNum(mo) && mo > 0 && value % mo !== 0, `${p}: ${pyNum(value)} is not a multiple of ${pyNum(mo)}`);
}

const isString = (v) => typeof v === "string";
const NUMBER_BOUNDS = [
  { key: "minimum", ok: (v, b) => v >= b, word: "below minimum" },
  { key: "maximum", ok: (v, b) => v <= b, word: "above maximum" },
  { key: "exclusiveMinimum", ok: (v, b) => v > b, word: "not above exclusiveMinimum" },
  { key: "exclusiveMaximum", ok: (v, b) => v < b, word: "not below exclusiveMaximum" },
];
const KEYWORD_CHECKS = [enumProblems, constProblems, allOfProblems, anyOfProblems, oneOfProblems, notProblems, conditionalProblems, kindProblems];
const VALUE_KINDS = [
  { is: isDict, checks: [requiredProblems, dependentRequiredProblems, dependentSchemaProblems, propertyCountProblems, propertiesProblems, patternPropertiesProblems, propertyNamesProblems, additionalPropertiesProblems] },
  { is: Array.isArray, checks: [prefixItemsProblems, itemsProblems, itemCountProblems, uniqueItemsProblems, containsProblems] },
  { is: isString, checks: [lengthProblems, patternProblems] },
  { is: isNum, checks: [boundProblems, multipleOfProblems] },
];

export function checkSchemaCore(value, schema, p, out) {
  if (!isDict(schema)) return;
  if (value === undefined) value = null;
  const t = get(schema, "type");
  if (truthy(t) && !typeOk(value, t)) {
    out.push(`${p}: expected ${pyStr(t)}, got ${pyTypeName(value)}`);
    return;
  }
  if (has(schema, "enum") && !pyIn(value, schema.enum)) {
    out.push(`${p}: ${pyRepr(value)} not in ${pyRepr(schema.enum)}`);
  }
  if (isDict(value)) {
    for (const r of asList(get(schema, "required"))) {
      if (!has(value, r)) out.push(`${p}: missing required key '${r}'`);
    }
    for (const [k, sub] of Object.entries(orDict(get(schema, "properties")))) {
      if (has(value, k)) checkSchemaCore(value[k], sub, `${p}.${k}`, out);
    }
  }
  if (Array.isArray(value) && has(schema, "items")) {
    value.forEach((item, i) => checkSchemaCore(item, schema.items, `${p}[${i}]`, out));
  }
}

function truthy(t) {
  if (t === null || t === undefined || t === false) return false;
  if (typeof t === "string" || Array.isArray(t)) return t.length > 0;
  return true;
}

function pyIn(value, coll) {
  if (Array.isArray(coll)) return coll.some((x) => pyEq(value, x));
  if (isDict(coll)) return typeof value === "string" && has(coll, value);
  if (typeof coll === "string") return typeof value === "string" && coll.includes(value);
  return false;
}

const asList = (v) => (Array.isArray(v) ? v : []);
const orDict = (v) => (isDict(v) ? v : {});

export function loadSchema(name) {
  try {
    return JSON.parse(fs.readFileSync(path.join(SCHEMA_DIR, `${name}.schema.json`), "utf8"));
  } catch {
    return null;
  }
}
