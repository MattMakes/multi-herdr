import assert from "node:assert/strict";
import { test } from "node:test";
import { binWithoutModule, ddd, mealkitCopy, tempRoot, usageText } from "./support.mjs";

test("ddd with no arguments prints the usage on stderr and exits 2", (t) => {
  const run = ddd(tempRoot(t), []);
  assert.deepEqual(run, { code: 2, stdout: "", stderr: usageText() });
});

test("ddd --help prints the usage on stdout and exits 0", (t) => {
  const run = ddd(tempRoot(t), ["--help"]);
  assert.deepEqual(run, { code: 0, stdout: usageText(), stderr: "" });
});

test("ddd -h prints the usage on stdout and exits 0", (t) => {
  const run = ddd(tempRoot(t), ["-h", "init"]);
  assert.deepEqual(run, { code: 0, stdout: usageText(), stderr: "" });
});

test("ddd names the first 2 words of an unknown command and exits 2", (t) => {
  const run = ddd(tempRoot(t), ["frobnicate", "x", "y"]);
  assert.deepEqual(run, { code: 2, stdout: "", stderr: `ddd: unknown command 'frobnicate x'\n\n${usageText()}` });
});

test("ddd rejects an unknown verb of a known step", (t) => {
  const run = ddd(tempRoot(t), ["understand", "bogus"]);
  assert.deepEqual(run, { code: 2, stdout: "", stderr: `ddd: unknown command 'understand bogus'\n\n${usageText()}` });
});

test("ddd rejects the first word of a 2-word command alone", (t) => {
  const run = ddd(tempRoot(t), ["export"]);
  assert.deepEqual(run, { code: 2, stdout: "", stderr: `ddd: unknown command 'export'\n\n${usageText()}` });
});

test("ddd rejects a prefix of a command word", (t) => {
  const run = ddd(tempRoot(t), ["ini", "--project", "x"]);
  assert.deepEqual(run, { code: 2, stdout: "", stderr: `ddd: unknown command 'ini --project'\n\n${usageText()}` });
});

test("ddd reports a command whose module file is missing and exits 2", (t) => {
  const run = ddd(tempRoot(t), ["plan", "x"], binWithoutModule(t, "own/plan.mjs"));
  assert.deepEqual(run, { code: 2, stdout: "", stderr: "ddd: plan is not implemented yet\n" });
});

test("ddd passes the exit code of a dispatched module through", (t) => {
  const dir = mealkitCopy(t);
  const run = ddd(dir, ["decision", "render", dir, "D9"]);
  assert.deepEqual(run, { code: 1, stdout: "", stderr: `ddd decision render: decision D9 not found in ${dir}\n` });
});

test("ddd passes only the arguments after the command words to a module", (t) => {
  const dir = mealkitCopy(t);
  const run = ddd(dir, ["validate", dir, "--json"]);
  assert.equal(run.code, 0, run.stderr);
  assert.equal(JSON.parse(run.stdout).ok, true);
});

test("ddd prints the usage error of a dispatched module with exit 2", (t) => {
  const run = ddd(tempRoot(t), ["validate", "--bogus"]);
  assert.equal(run.code, 2);
  assert.match(run.stderr, /^usage: ddd validate .*\nddd validate: error: unrecognized arguments: --bogus\n$/);
});
