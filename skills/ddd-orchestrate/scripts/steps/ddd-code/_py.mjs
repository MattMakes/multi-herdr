import fs from "node:fs";
import { pyRepr, pyStr } from "../../lib/jsonschema.mjs";

export { pyRepr, pyStr };

export function get(o, k, dflt = null) {
  if (o === null || o === undefined || typeof o !== "object" || Array.isArray(o)) return dflt;
  if (!Object.prototype.hasOwnProperty.call(o, k)) return dflt;
  const v = o[k];
  return v === undefined ? dflt : v;
}

export function getList(o, k) {
  const v = get(o, k);
  return Array.isArray(v) ? v : [];
}

export function isDict(v) {
  return v !== null && typeof v === "object" && !Array.isArray(v);
}

export function truthy(v) {
  if (v === null || v === undefined || v === false || v === 0 || v === "") return false;
  if (Array.isArray(v)) return v.length > 0;
  if (typeof v === "object") return Object.keys(v).length > 0;
  return true;
}

// len() on a string counts code points, not UTF-16 units.
export function plen(s) {
  return [...String(s)].length;
}

export function loadJson(file) {
  try {
    return JSON.parse(fs.readFileSync(file, "utf8"));
  } catch {
    return null;
  }
}

export function readText(file) {
  try {
    return fs.readFileSync(file, "utf8");
  } catch {
    return null;
  }
}

// f"{x:.1f}" and friends. toFixed rounds an exact tie away from zero while Python
// rounds it to even (1.25 -> "1.2"), and a brief of exactly 1250 bytes is a real size,
// so ties are detected on the exact decimal expansion and settled by hand.
export function pyFixed(x, digits) {
  if (!Number.isFinite(x)) return pyStr(x);
  const exact = x.toFixed(Math.min(100, digits + 30));
  const dot = exact.indexOf(".");
  const tail = exact.slice(dot + 1 + digits);
  if (/^50*$/.test(tail)) {
    const kept = exact.slice(0, dot + 1 + digits).replace(/\.$/, "");
    const last = parseInt(kept[kept.length - 1], 10);
    if (last % 2 === 0) return kept;
    const sign = kept.startsWith("-") ? -1 : 1;
    const step = Math.pow(10, -digits) * sign;
    return (x + step / 2).toFixed(digits);
  }
  return x.toFixed(digits);
}

export function splitlines(s) {
  const parts = String(s).split(/\r\n|[\n\r\v\f\x1c\x1d\x1e\x85\u2028\u2029]/);
  if (parts.length && parts[parts.length - 1] === "") parts.pop();
  return parts;
}

export function cmpStr(a, b) {
  return a < b ? -1 : a > b ? 1 : 0;
}

export function fill(text, width, subsequentIndent = "") {
  const chunks = String(text).split(/(\s+)/).filter((c) => c !== "").reverse();
  const lines = [];
  while (chunks.length) {
    const cur = [];
    let curLen = 0;
    const indent = lines.length ? subsequentIndent : "";
    const w = width - plen(indent);
    if (chunks[chunks.length - 1].trim() === "" && lines.length) chunks.pop();
    while (chunks.length) {
      const l = plen(chunks[chunks.length - 1]);
      if (curLen + l <= w) {
        cur.push(chunks.pop());
        curLen += l;
      } else break;
    }
    if (chunks.length && plen(chunks[chunks.length - 1]) > w) {
      if (!cur.length) cur.push(chunks.pop());
      curLen = cur.reduce((n, c) => n + plen(c), 0);
    }
    if (cur.length && cur[cur.length - 1].trim() === "") {
      curLen -= plen(cur[cur.length - 1]);
      cur.pop();
    }
    if (cur.length) lines.push(indent + cur.join(""));
  }
  return lines.join("\n");
}

export class ArgError extends Error {}

function fail(message) {
  throw new ArgError(message);
}

function setDefault(res, o) {
  res[o.dest] = o.action === "store_true" ? false : (o.default ?? null);
  return res;
}

function isOpt(onlyPositional, a) {
  return !onlyPositional && a.startsWith("-") && a.length > 1 && !/^-\d/.test(a);
}

function tokenKind(state, a) {
  return !state.onlyPositional && a === "--" ? "separator" : isOpt(state.onlyPositional, a) ? "option" : "positional";
}

function startPositionals(ctx, state) {
  state.onlyPositional = true;
  state.i += 1;
  return state;
}

function addPositional(ctx, state, a) {
  state.positional.push(a);
  state.i += 1;
  return state;
}

function splitInline(a) {
  const eq = a.indexOf("=");
  return eq >= 0 ? [a.slice(0, eq), a.slice(eq + 1)] : [a, undefined];
}

function isHelp(name) {
  return name === "-h" || name === "--help";
}

function markHelp(state) {
  state.help = true;
  return state;
}

function startsWithText(prefix, n) {
  return n.startsWith(prefix);
}

function refuseMatches(name, matches, a) {
  return fail(matches.length > 1 ? `ambiguous option: ${name} could match ${matches.join(", ")}` : `unrecognized arguments: ${a}`);
}

function matchPrefix(names, name, a) {
  const matches = names.filter(startsWithText.bind(undefined, name));
  return matches.length === 1 ? matches[0] : refuseMatches(name, matches, a);
}

function resolveName(ctx, name, a) {
  return ctx.spec.options[name] ? name : matchPrefix(ctx.names, name, a);
}

function flagValue(name, inline) {
  return inline === undefined ? true : fail(`argument ${name}: ignored explicit argument '${inline}'`);
}

function hasValueAt(argv, i) {
  return i < argv.length && !(isOpt(false, argv[i]) && argv[i] !== "--");
}

function takeNext(argv, state) {
  const value = argv[state.i];
  state.i += 1;
  return value;
}

function nextValue(ctx, state, name) {
  return hasValueAt(ctx.argv, state.i) ? takeNext(ctx.argv, state) : fail(`argument ${name}: expected one argument`);
}

function quoted(c) {
  return `'${c}'`;
}

function checkedChoice(o, name, value) {
  return o.choices && !o.choices.includes(value)
    ? fail(`argument ${name}: invalid choice: '${value}' (choose from ${o.choices.map(quoted).join(", ")})`) : value;
}

function optionValue(ctx, state, name, inline) {
  const o = ctx.spec.options[name];
  const value = inline === undefined ? nextValue(ctx, state, name) : inline;
  return checkedChoice(o, name, value);
}

function applyOption(ctx, state, name, inline) {
  const o = ctx.spec.options[name];
  state.i += 1;
  state.res[o.dest] = o.action === "store_true" ? flagValue(name, inline) : optionValue(ctx, state, name, inline);
  return state;
}

function readOption(ctx, state, a) {
  const [raw, inline] = splitInline(a);
  return isHelp(raw) ? markHelp(state) : applyOption(ctx, state, resolveName(ctx, raw, a), inline);
}

const TOKEN_STEPS = { separator: startPositionals, positional: addPositional, option: readOption };

function step(ctx, state) {
  const a = ctx.argv[state.i];
  return TOKEN_STEPS[tokenKind(state, a)](ctx, state, a);
}

function consume(ctx, state) {
  return state.help || state.i >= ctx.argv.length ? state : consume(ctx, step(ctx, state));
}

function fillPositional(positional, state) {
  state.res[positional.dest] = state.positional.length ? state.positional[0] : positional.default;
  return state.positional.slice(1);
}

function finish(spec, state) {
  const rest = spec.positional ? fillPositional(spec.positional, state) : state.positional;
  return rest.length ? fail(`unrecognized arguments: ${rest.join(" ")}`) : state.res;
}

export function parseArgs(spec, argv) {
  const ctx = { spec, argv, names: Object.keys(spec.options) };
  const res = Object.values(spec.options).reduce(setDefault, {});
  const state = consume(ctx, { i: 0, onlyPositional: false, positional: [], res, help: false });
  return state.help ? { help: true } : finish(spec, state);
}

export function helpText(spec) {
  const lines = [`usage: ${spec.usage}`, ""];
  if (spec.description) lines.push(spec.description.trimEnd(), "");
  lines.push("options:");
  for (const [n, o] of Object.entries(spec.options)) {
    const val = o.action === "store_true" ? "" : (o.choices ? ` {${o.choices.join(",")}}` : ` ${o.dest.toUpperCase()}`);
    lines.push(`  ${n}${val}${o.help ? `  ${o.help}` : ""}`);
  }
  return lines.join("\n") + "\n";
}
