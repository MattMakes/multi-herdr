#!/usr/bin/env node
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { ExitError, STATUSES, STEPS, initWorkspace, markStep, stamp } from "../lib/manifest.mjs";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const LIB = path.resolve(HERE, "..", "lib");
const OWN = path.resolve(HERE, "..", "own");
const STEP_SCRIPTS = path.resolve(HERE, "..", "steps");

const out = (s) => process.stdout.write(s);
const err = (s) => process.stderr.write(s);

const STEP_VERBS = {
  understand: ["lint"],
  discover: ["lint", "render", "glossary"],
  decompose: ["worksheet", "check"],
  strategize: ["worksheet", "lint", "render"],
  connect: ["inputs", "render"],
  organise: ["brief", "check", "mermaid"],
  define: ["prefill", "render"],
  code: ["prefill", "check"],
  contracts: ["prefill", "check", "render"],
};

const FANOUT_STEPS = ["define", "code", "contracts"];
const FANOUT_VERBS = ["check-context", "merge"];

export const COMMANDS = [
  { words: ["init"], module: null, usage: "[--dir ddd] --project <slug> [--title ...] [--mode interactive|auto] [--depth light|standard|deep] [--deployables-min N] [--deployables-max N] [--teams N] [--notes ...] [--source PATH ...] [--from-understand PATH]", help: "create or update ddd/manifest.json" },
  { words: ["mark"], module: null, usage: "[--dir ddd] <step> <status> [--mode interactive|auto] [--artifacts PATH ...] [--open-questions N] [--note ...]", help: "record a step's status in the manifest (then refresh the review page)" },
  { words: ["stamp"], module: null, usage: "<step.json> [...]", help: "set produced_at on step artifacts" },
  { words: ["validate"], module: path.join(LIB, "validate.mjs"), usage: "[dir] [--step <name>] [--status] [--strict] [--json] [--no-notes]", help: "schemas, cross-step references, staleness" },
  { words: ["review"], module: path.join(LIB, "review.mjs"), usage: "[dir] [-o FILE] [--title ...] [--no-diagrams] [--relayout]", help: "build the self-contained review page" },
  ...Object.entries(STEP_VERBS).flatMap(([step, verbs]) => verbs.map((verb) => ({
    words: [step, verb],
    module: path.join(STEP_SCRIPTS, `ddd-${step}`, `${verb}.mjs`),
    usage: "[dir|file] [flags]",
    help: `ddd-${step} ${verb}`,
  }))),
  { words: ["plan"], module: path.join(OWN, "plan.mjs"), usage: "<dir> [--mode full|next|strategic|from:<step>] [--json]", help: "plan the task queue of a DDD run" },
  { words: ["balance"], module: path.join(OWN, "balance.mjs"), usage: "draft|check|final <dir> [flags]", help: "coupling balance step (draft, check, final)" },
  ...FANOUT_STEPS.flatMap((step) => FANOUT_VERBS.map((verb) => ({
    words: [step, verb],
    module: path.join(OWN, "context_fanout.mjs"),
    passWords: true,
    usage: verb === "check-context" ? "<dir> --context <ctx>" : "<dir>",
    help: `${step} ${verb} (per-context fan-out)`,
  }))),
  { words: ["export", "blueprint"], module: path.join(LIB, "render", "export", "blueprint.mjs"), usage: "<dir> [--deliver]", help: "write blueprint architecture and sequence specs" },
  { words: ["decision", "render"], module: path.join(LIB, "render", "diagrams", "decision.mjs"), usage: "<dir> <Did>", help: "render one decision's option diagrams side by side" },
];

export function usageText() {
  const lines = ["usage: ddd <command> [args]", "", "commands:"];
  const width = Math.max(...COMMANDS.map((c) => c.words.join(" ").length));
  for (const c of COMMANDS) lines.push(`  ${c.words.join(" ").padEnd(width)}  ${c.help}`);
  lines.push("", "run `ddd <command> --help` for the command's flags; `ddd --help` prints this list.");
  return lines.join("\n") + "\n";
}

function findCommand(argv) {
  for (const c of COMMANDS) {
    if (c.words.every((w, i) => argv[i] === w)) return c;
  }
  return null;
}

class UsageError extends Error {}

function usageFailure(message) {
  throw new UsageError(message);
}

function requireUsage(ok, message) {
  return ok || usageFailure(message);
}

class ArgCursor {
  constructor(argv) {
    this.argv = argv;
    this.i = 0;
    this.onlyPositional = false;
  }

  done() {
    return this.i >= this.argv.length;
  }

  peek() {
    return this.argv[this.i];
  }

  take() {
    return this.argv[this.i++];
  }

  isOption(a) {
    return !this.onlyPositional && a.startsWith("-") && a.length > 1 && !/^-\d/.test(a);
  }

  classify(a) {
    return !this.onlyPositional && a === "--" ? "separator" : (this.isOption(a) ? "option" : "positional");
  }

  endsValues(a) {
    return this.isOption(a) || a === "--";
  }

  takeValues() {
    const rest = this.argv.slice(this.i);
    const end = rest.findIndex(this.endsValues, this);
    const count = end === -1 ? rest.length : end;
    this.i += count;
    return rest.slice(0, count);
  }

  takeValue(name) {
    const next = this.peek();
    requireUsage(!this.done() && !(this.isOption(next) && next !== "--"), `argument ${name}: expected one argument`);
    return this.take();
  }
}

function initialValue(o) {
  return o.action === "append" ? [...(o.default ?? [])] : (o.action === "store_true" ? false : (o.default ?? undefined));
}

function initialEntry(o) {
  return [o.dest, initialValue(o)];
}

function splitInline(a) {
  const eq = a.indexOf("=");
  return eq === -1 ? [a, undefined] : [a.slice(0, eq), a.slice(eq + 1)];
}

function startsWithText(prefix, name) {
  return name.startsWith(prefix);
}

function prefixMatch(matches, given, raw) {
  requireUsage(matches.length < 2, `ambiguous option: ${given} could match ${matches.join(", ")}`);
  requireUsage(matches.length === 1, `unrecognized arguments: ${raw}`);
  return matches[0];
}

function optionName(options, given, raw) {
  return options[given] ? given : prefixMatch(Object.keys(options).filter(startsWithText.bind(undefined, given)), given, raw);
}

function storeFlag(o, name, inline, cursor, res) {
  requireUsage(inline === undefined, `argument ${name}: ignored explicit argument '${inline}'`);
  res[o.dest] = true;
}

function storeMany(o, name, inline, cursor, res) {
  res[o.dest] = (inline === undefined ? cursor.takeValues() : [inline]).map(convert.bind(undefined, o, name));
}

function storeOne(o, name, inline, cursor, res) {
  const value = convert(o, name, inline === undefined ? cursor.takeValue(name) : inline);
  res[o.dest] = o.action === "append" ? [...res[o.dest], value] : value;
}

function optionKind(o) {
  return o.action === "store_true" ? "flag" : (o.nargs === "*" ? "many" : "one");
}

const OPTION_STORES = { flag: storeFlag, many: storeMany, one: storeOne };

function storeOption(options, name, inline, cursor, res) {
  OPTION_STORES[optionKind(options[name])](options[name], name, inline, cursor, res);
  return false;
}

function isHelpFlag(word) {
  return word === "-h" || word === "--help";
}

function readOption(spec, cursor, a, positional, res) {
  const [given, inline] = splitInline(a);
  return isHelpFlag(given) || storeOption(spec.options, optionName(spec.options, given, a), inline, cursor, res);
}

function startPositionals(spec, cursor) {
  cursor.onlyPositional = true;
  return false;
}

function addPositional(spec, cursor, a, positional) {
  positional.push(a);
  return false;
}

const ARG_READERS = { separator: startPositionals, positional: addPositional, option: readOption };

function readArg(spec, cursor, positional, res) {
  const a = cursor.take();
  return ARG_READERS[cursor.classify(a)](spec, cursor, a, positional, res);
}

function quoted(text) {
  return `'${text}'`;
}

function checkedChoice(choices, label, v) {
  requireUsage(!choices || choices.includes(v), `${label}: invalid choice: '${v}' (choose from ${(choices ?? []).map(quoted).join(", ")})`);
  return v;
}

function assignRest(positional, res, p, spec) {
  res[spec.dest] = positional.slice(p);
  return positional.length;
}

function assignMissing(positional, res, p, spec) {
  requireUsage(spec.nargs === "?", `the following arguments are required: ${spec.dest}`);
  res[spec.dest] = spec.default;
  return p;
}

function assignOne(positional, res, p, spec) {
  res[spec.dest] = checkedChoice(spec.choices, `argument ${spec.dest}`, positional[p]);
  return p + 1;
}

const POSITIONAL_ASSIGNERS = { rest: assignRest, missing: assignMissing, one: assignOne };

function assignPositional(positional, res, p, spec) {
  const kind = spec.nargs === "*" ? "rest" : (p < positional.length ? "one" : "missing");
  return POSITIONAL_ASSIGNERS[kind](positional, res, p, spec);
}

function withPositionals(specs, positional, res) {
  const used = specs.reduce(assignPositional.bind(undefined, positional, res), 0);
  requireUsage(used >= positional.length, `unrecognized arguments: ${positional.slice(used).join(" ")}`);
  return res;
}

function parseArgs(spec, argv) {
  const res = Object.fromEntries(Object.values(spec.options).map(initialEntry));
  const positional = [];
  const cursor = new ArgCursor(argv);
  let help = false;
  while (!help && !cursor.done()) help = readArg(spec, cursor, positional, res);
  return help ? { help: true } : withPositionals(spec.positionals ?? [], positional, res);
}

function toInt(name, v) {
  requireUsage(/^\s*[+-]?\d+\s*$/.test(v), `argument ${name}: invalid int value: '${v}'`);
  return parseInt(v, 10);
}

function convert(o, name, v) {
  return o.type === "int" ? toInt(name, v) : checkedChoice(o.choices, `argument ${name}`, v);
}

const INIT_SPEC = {
  options: {
    "--dir": { dest: "dir", default: "ddd" },
    "--project": { dest: "project" },
    "--title": { dest: "title" },
    "--mode": { dest: "mode", choices: ["interactive", "auto"] },
    "--depth": { dest: "depth", choices: ["light", "standard", "deep"] },
    "--deployables-min": { dest: "deployablesMin", type: "int" },
    "--deployables-max": { dest: "deployablesMax", type: "int" },
    "--teams": { dest: "teams", type: "int" },
    "--notes": { dest: "notes" },
    "--source": { dest: "source", action: "append", default: [] },
    "--from-understand": { dest: "fromUnderstand" },
  },
  positionals: [],
};

const MARK_SPEC = {
  options: {
    "--dir": { dest: "dir", default: "ddd" },
    "--mode": { dest: "mode", choices: ["interactive", "auto"] },
    "--artifacts": { dest: "artifacts", nargs: "*" },
    "--open-questions": { dest: "openQuestions", type: "int" },
    "--note": { dest: "note" },
  },
  positionals: [
    { dest: "step", choices: STEPS },
    { dest: "status", choices: STATUSES },
  ],
};

function runInit(argv) {
  const a = parseArgs(INIT_SPEC, argv);
  if (a.help) { out(`usage: ddd init ${findCommand(["init"]).usage}\n`); return 0; }
  const r = initWorkspace(a);
  out(r.stdout.join("\n") + "\n");
  return 0;
}

async function runMark(argv) {
  const a = parseArgs(MARK_SPEC, argv);
  if (a.help) { out(`usage: ddd mark ${findCommand(["mark"]).usage}\n`); return 0; }
  const r = markStep(a.dir, a.step, a.status, a);
  out(r.stdout.join("\n") + "\n");
  await reviewHook(a.dir);
  return 0;
}

async function reviewHook(dir) {
  if (process.env.DDD_NO_RENDER === "1") return;
  const file = path.join(LIB, "review.mjs");
  if (!fs.existsSync(file)) return;
  try {
    const mod = await import(pathToFileURL(file).href);
    if (typeof mod.buildPage === "function") {
      const page = await mod.buildPage(dir, {});
      if (page && page.path) err(`review: wrote ${page.path}${page.bytes ? ` (${page.bytes} bytes)` : ""}\n`);
      for (const w of page?.warnings ?? []) err(`review: warning: ${w}\n`);
    }
    if (typeof mod.renderDiagrams === "function") {
      const d = await mod.renderDiagrams(dir);
      if (d) err(`review: ${(d.svg ?? []).length} svg, ${(d.png ?? []).length} png${d.note ? ` (${d.note})` : ""}\n`);
    }
  } catch (e) {
    err(`review: ${e && e.message ? e.message : String(e)}\n`);
  }
}

function runStamp(argv) {
  if (argv[0] === "-h" || argv[0] === "--help") { out(`usage: ddd stamp ${findCommand(["stamp"]).usage}\n`); return 0; }
  for (const file of argv) {
    let line;
    try {
      line = stamp(file);
    } catch (e) {
      err(`error: cannot stamp ${file}: ${e.message}\n`);
      return 1;
    }
    out(line + "\n");
  }
  return 0;
}

function printed(write, text, code) {
  write(text);
  return code;
}

function earlyExit(argv) {
  const unknown = `ddd: unknown command '${argv.slice(0, 2).join(" ")}'\n\n${usageText()}`;
  return argv.length === 0 ? printed(err, usageText(), 2) : (isHelpFlag(argv[0]) ? printed(out, usageText(), 0) : printed(err, unknown, 2));
}

function moduleMain(mod) {
  return typeof mod.main === "function" ? mod.main : mod.default;
}

function exitCodeOf(code) {
  return typeof code === "number" ? code : (process.exitCode ?? 0);
}

async function callModule(cmd, fn, rest) {
  const args = cmd.passWords ? [...cmd.words, ...rest] : rest;
  return exitCodeOf(await fn(args, { words: cmd.words, bin: fileURLToPath(import.meta.url) }));
}

async function runModule(cmd, rest) {
  const name = cmd.words.join(" ");
  if (!fs.existsSync(cmd.module)) return printed(err, `ddd: ${name} is not implemented yet\n`, 2);
  const fn = moduleMain(await import(pathToFileURL(cmd.module).href));
  return typeof fn === "function" ? callModule(cmd, fn, rest) : printed(err, `ddd: ${name}: ${cmd.module} exports no main()\n`, 2);
}

const BUILTINS = new Map([["init", runInit], ["mark", runMark], ["stamp", runStamp]]);

function runCommand(cmd, rest) {
  const builtin = BUILTINS.get(cmd.words.join(" "));
  return builtin ? builtin(rest) : runModule(cmd, rest);
}

function rethrow(e) {
  throw e;
}

function usageReport(cmd, e) {
  const name = cmd.words.join(" ");
  return printed(err, `usage: ddd ${name} ${cmd.usage}\nddd ${name}: error: ${e.message}\n`, 2);
}

function errorReport(cmd, e) {
  return e instanceof UsageError ? usageReport(cmd, e) : (e instanceof ExitError ? printed(err, e.message + "\n", e.exitCode) : rethrow(e));
}

async function runReported(cmd, argv) {
  const rest = argv.slice(cmd.words.length);
  let code;
  try {
    code = await runCommand(cmd, rest);
  } catch (e) {
    code = errorReport(cmd, e);
  }
  return code;
}

export async function main(argv) {
  const cmd = findCommand(argv);
  const early = argv.length === 0 || isHelpFlag(argv[0]) || !cmd;
  return early ? earlyExit(argv) : runReported(cmd, argv);
}

const invokedDirectly = process.argv[1] && realpath(process.argv[1]) === fileURLToPath(import.meta.url);

function realpath(p) {
  try { return fs.realpathSync(p); } catch { return path.resolve(p); }
}
if (invokedDirectly) {
  main(process.argv.slice(2)).then((code) => { process.exitCode = code; }, (e) => {
    err(`ddd: ${e && e.stack ? e.stack : e}\n`);
    process.exitCode = 2;
  });
}
