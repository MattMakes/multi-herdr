import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { test } from "node:test";
import {
  manifestTitle, parseArgs, readJson, runCommand, UsageError,
} from "../../../../../skills/ddd-orchestrate/scripts/steps/ddd-discover/_args.mjs";
import { capture, workspace } from "./fixture.mjs";

const SPEC = {
  options: {
    "--output": { dest: "output", aliases: ["-o"] },
    "--split": { dest: "split", choices: ["auto", "always", "never"], default: "auto" },
    "--title": { dest: "title" },
    "--stdout": { dest: "stdout", action: "store_true" },
  },
  positionals: [{ dest: "discover_json" }],
};
const DEFAULTS = { output: null, split: "auto", title: null, stdout: false, discover_json: "d.json" };
const COMMAND = { prog: "ddd x", usage: "<file>", doc: "the doc", spec: SPEC };

const parse = (...argv) => parseArgs(SPEC, argv);
const parsing = (...argv) => parseArgs.bind(null, SPEC, argv);
const parsed = (values) => ({ ...DEFAULTS, ...values });
const usageError = (message) => (e) => e instanceof UsageError && e.message === message;
const running = (...argv) => runCommand.bind(null, COMMAND, argv, echo);

function writeManifest(doc) {
  const dir = path.dirname(workspace());
  fs.writeFileSync(path.join(dir, "manifest.json"), typeof doc === "string" ? doc : JSON.stringify(doc));
  return dir;
}

const echo = (a) => a;

test("parseArgs fills the defaults and the positional", () => {
  assert.deepEqual(parse("d.json"), DEFAULTS);
});

test("parseArgs reads an alias, an inline value and a flag", () => {
  assert.deepEqual(parse("-o", "out.md", "--split=always", "d.json", "--stdout"), parsed({ output: "out.md", split: "always", stdout: true }));
});

test("parseArgs expands a unique prefix of a long option", () => {
  assert.deepEqual(parse("--sp", "never", "d.json"), parsed({ split: "never" }));
});

test("parseArgs rejects an ambiguous prefix", () => {
  assert.throws(parsing("--s", "x"), usageError("ambiguous option: --s could match --split, --stdout"));
});

test("parseArgs throws a UsageError for an unknown option", () => {
  assert.throws(parsing("--zzz=1"), usageError("unrecognized arguments: --zzz=1"));
});

test("parseArgs rejects a value for a flag", () => {
  assert.throws(parsing("--stdout=yes"), usageError("argument --stdout: ignored explicit argument 'yes'"));
});

test("parseArgs rejects an option without its value at the end", () => {
  assert.throws(parsing("d.json", "--title"), usageError("argument --title: expected one argument"));
});

test("parseArgs rejects an option followed by another option", () => {
  assert.throws(parsing("--title", "--stdout", "d.json"), usageError("argument --title: expected one argument"));
});

test("parseArgs takes -- as the value of an option", () => {
  assert.deepEqual(parse("--title", "--", "d.json"), parsed({ title: "--" }));
});

test("parseArgs takes a negative number as a value", () => {
  assert.deepEqual(parse("--title", "-5", "d.json"), parsed({ title: "-5" }));
});

test("parseArgs takes a negative number as a positional", () => {
  assert.deepEqual(parse("-5"), parsed({ discover_json: "-5" }));
});

test("parseArgs takes a lone dash as a positional", () => {
  assert.deepEqual(parse("-"), parsed({ discover_json: "-" }));
});

test("parseArgs rejects a value outside the choices", () => {
  assert.throws(parsing("--split", "x", "d.json"), usageError("argument --split: invalid choice: 'x' (choose from 'auto', 'always', 'never')"));
});

test("parseArgs requires the positional", () => {
  assert.throws(parsing("--stdout"), usageError("the following arguments are required: discover_json"));
});

test("parseArgs rejects 1 extra positional", () => {
  assert.throws(parsing("d.json", "b"), usageError("unrecognized arguments: b"));
});

test("parseArgs rejects extra positionals", () => {
  assert.throws(parsing("d.json", "b", "c"), usageError("unrecognized arguments: b c"));
});

test("parseArgs reads every argument after -- as a positional", () => {
  assert.deepEqual(parse("--", "--stdout"), parsed({ discover_json: "--stdout" }));
});

test("parseArgs returns help for -h after other arguments", () => {
  assert.deepEqual(parse("d.json", "--stdout", "-h"), { help: true });
});

test("parseArgs rejects an unknown option that comes before -h", () => {
  assert.throws(parsing("--zzz", "-h"), usageError("unrecognized arguments: --zzz"));
});

test("parseArgs returns help before it checks an earlier option", () => {
  assert.deepEqual(parse("--help=x"), { help: true });
});

test("parseArgs keeps the last value of a repeated option", () => {
  assert.deepEqual(parse("--title", "a", "--title", "b", "d.json"), parsed({ title: "b" }));
});

test("parseArgs accepts a spec without positionals", () => {
  assert.deepEqual(parseArgs({ options: {} }, []), {});
});

test("runCommand prints the usage and exits 2 on a usage error", async () => {
  const err = "usage: ddd x <file>\nddd x: error: unrecognized arguments: --zzz\n";
  assert.deepEqual(await capture(running("--zzz")), { code: 2, out: "", err });
});

test("runCommand prints the help and exits 0", async () => {
  assert.deepEqual(await capture(running("-h")), { code: 0, out: "usage: ddd x <file>\n\nthe doc\n", err: "" });
});

test("runCommand returns what the body returns for the parsed arguments", async () => {
  assert.deepEqual(await runCommand(COMMAND, ["d.json"], echo), DEFAULTS);
});

test("runCommand rethrows an error that is not a usage error", async () => {
  await assert.rejects(runCommand({ ...COMMAND, spec: { options: null } }, [], echo), TypeError);
});

test("readJson returns the parsed document", () => {
  const file = path.join(workspace(), "manifest.json");
  assert.equal(readJson(file).doc.project, "mealkit");
});

test("readJson reports a missing file in the Python errno form", () => {
  assert.deepEqual(readJson("/no/such.json"), { error: "[Errno 2] No such file or directory: '/no/such.json'" });
});

test("readJson reports a folder in the Python errno form", () => {
  const dir = workspace();
  assert.deepEqual(readJson(dir), { error: `[Errno 21] Is a directory: '${dir}'` });
});

test("readJson reports invalid JSON with the parser message", () => {
  const file = path.join(workspace(), "glossary.md");
  assert.deepEqual(Object.keys(readJson(file)), ["error"]);
});

test("manifestTitle returns the override", () => {
  assert.equal(manifestTitle("/no/such", "Mine"), "Mine");
});

test("manifestTitle reads the manifest title", () => {
  assert.equal(manifestTitle(workspace(), null), "Meal-kit subscription");
});

test("manifestTitle falls back to the manifest project", () => {
  assert.equal(manifestTitle(writeManifest({ title: "", project: "p" }), ""), "p");
});

test("manifestTitle falls back to project for a manifest without names", () => {
  assert.equal(manifestTitle(writeManifest({ title: "" }), null), "project");
});

test("manifestTitle falls back to project for invalid JSON", () => {
  assert.equal(manifestTitle(writeManifest("{"), null), "project");
});

test("manifestTitle falls back to project without a manifest", () => {
  assert.equal(manifestTitle("/no/such", null), "project");
});
