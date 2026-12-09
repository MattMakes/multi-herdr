import assert from "node:assert/strict";
import { test } from "node:test";
import { ArgError, helpText, parseArgs } from "../../../../../skills/ddd-orchestrate/scripts/steps/ddd-code/_py.mjs";

const SPEC = {
  usage: "x [dir] [--strict] [--format {md,json}] [--out PATH]",
  description: "a test spec  \n",
  options: {
    "--strict": { dest: "strict", action: "store_true", help: "fail on warnings" },
    "--format": { dest: "format", choices: ["md", "json"], default: "md" },
    "--out": { dest: "out" },
    "--outline": { dest: "outline" },
  },
  positional: { dest: "dir", default: "ddd" },
};

const NO_POSITIONAL = { usage: "y", options: { "--flag": { dest: "flag", action: "store_true" } } };

function refuses(argv, message, spec = SPEC) {
  assert.throws(parseArgs.bind(undefined, spec, argv), { constructor: ArgError, message });
}

test("parseArgs gives the defaults for no arguments", () => {
  assert.deepEqual(parseArgs(SPEC, []), { strict: false, format: "md", out: null, outline: null, dir: "ddd" });
});

test("parseArgs reads a positional, a flag and a separate value", () => {
  assert.deepEqual(parseArgs(SPEC, ["w", "--strict", "--format", "json"]), { strict: true, format: "json", out: null, outline: null, dir: "w" });
});

test("parseArgs reads an inline value", () => {
  assert.equal(parseArgs(SPEC, ["--out=a=b"]).out, "a=b");
});

test("parseArgs expands an unambiguous prefix", () => {
  assert.equal(parseArgs(SPEC, ["--st"]).strict, true);
});

test("parseArgs takes an exact name over a longer one", () => {
  assert.deepEqual([parseArgs(SPEC, ["--out", "p"]).out, parseArgs(SPEC, ["--out", "p"]).outline], ["p", null]);
});

test("parseArgs refuses an ambiguous prefix", () => {
  refuses(["--ou", "p"], "ambiguous option: --ou could match --out, --outline");
});

test("parseArgs refuses an unknown option", () => {
  refuses(["--bogus=1"], "unrecognized arguments: --bogus=1");
});

test("parseArgs refuses an inline value on a flag", () => {
  refuses(["--strict=yes"], "argument --strict: ignored explicit argument 'yes'");
});

test("parseArgs refuses a missing value at the end", () => {
  refuses(["--out"], "argument --out: expected one argument");
});

test("parseArgs refuses an option as a value", () => {
  refuses(["--out", "--strict"], "argument --out: expected one argument");
});

test("parseArgs takes -- as a value", () => {
  assert.equal(parseArgs(SPEC, ["--out", "--"]).out, "--");
});

test("parseArgs takes a negative number as a value", () => {
  assert.equal(parseArgs(SPEC, ["--out", "-5"]).out, "-5");
});

test("parseArgs refuses a value outside the choices", () => {
  refuses(["--format", "xml"], "argument --format: invalid choice: 'xml' (choose from 'md', 'json')");
});

test("parseArgs treats every argument after -- as positional", () => {
  assert.equal(parseArgs(SPEC, ["--", "--strict"]).dir, "--strict");
});

test("parseArgs treats a lone dash as positional", () => {
  assert.equal(parseArgs(SPEC, ["-"]).dir, "-");
});

test("parseArgs refuses a 2nd positional", () => {
  refuses(["a", "b", "c"], "unrecognized arguments: b c");
});

test("parseArgs refuses a positional when the spec has none", () => {
  refuses(["a"], "unrecognized arguments: a", NO_POSITIONAL);
});

test("parseArgs returns help for -h", () => {
  assert.deepEqual(parseArgs(SPEC, ["--strict", "-h", "--bogus"]), { help: true });
});

test("parseArgs returns help for --help=x", () => {
  assert.deepEqual(parseArgs(SPEC, ["--help=x"]), { help: true });
});

test("helpText lists the usage, the description and each option", () => {
  assert.equal(helpText(SPEC), "usage: x [dir] [--strict] [--format {md,json}] [--out PATH]\n\na test spec\n\noptions:\n" +
    "  --strict  fail on warnings\n  --format {md,json}\n  --out OUT\n  --outline OUTLINE\n");
});

test("helpText leaves out a missing description", () => {
  assert.equal(helpText(NO_POSITIONAL), "usage: y\n\noptions:\n  --flag\n");
});
