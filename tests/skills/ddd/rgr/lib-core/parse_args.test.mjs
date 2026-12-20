import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { test } from "node:test";
import { ddd, helpLine, mealkitCopy, readJsonFile, tempRoot, usageError } from "./support.mjs";

const REJECTED = [
  ["init", ["--project", "shop", "--bogus"], "unrecognized arguments: --bogus"],
  ["init", ["--deployables", "2"], "ambiguous option: --deployables could match --deployables-min, --deployables-max"],
  ["init", ["--project"], "argument --project: expected one argument"],
  ["init", ["--project", "--title", "x"], "argument --project: expected one argument"],
  ["init", ["--project", "shop", "--teams", "x"], "argument --teams: invalid int value: 'x'"],
  ["init", ["--project", "shop", "--teams", "1.5"], "argument --teams: invalid int value: '1.5'"],
  ["init", ["--project", "shop", "--mode", "fast"], "argument --mode: invalid choice: 'fast' (choose from 'interactive', 'auto')"],
  ["init", ["--project", "shop", "extra"], "unrecognized arguments: extra"],
  ["init", ["--project", "shop", "--", "--title"], "unrecognized arguments: --title"],
  ["init", ["--bogus", "--help"], "unrecognized arguments: --bogus"],
  ["mark", ["understand"], "the following arguments are required: status"],
  ["mark", [], "the following arguments are required: step"],
  ["mark", ["understand", "finished"], "argument status: invalid choice: 'finished' (choose from 'pending', 'draft', 'done', 'skipped', 'stale')"],
  ["mark", ["finish", "done"], "argument step: invalid choice: 'finish' (choose from 'understand', 'discover', 'decompose', 'strategize', 'connect', 'organise', 'balance', 'define', 'code', 'contracts')"],
  ["mark", ["understand", "done", "more", "words"], "unrecognized arguments: more words"],
  ["mark", ["understand", "done", "--artifacts=a", "b"], "unrecognized arguments: b"],
  ["mark", ["understand", "done", "--note", "-x"], "argument --note: expected one argument"],
];

for (const [command, args, message] of REJECTED) {
  test(`${command} ${args.join(" ")} is a usage error: ${message}`, (t) => {
    const run = ddd(tempRoot(t), [command, ...args]);
    assert.deepEqual(run, { code: 2, stdout: "", stderr: usageError(command, message) });
  });
}

function initManifest(t, args) {
  const root = tempRoot(t);
  const run = ddd(root, ["init", ...args]);
  assert.equal(run.code, 0, run.stderr);
  return readJsonFile(path.join(root, "ddd", "manifest.json"));
}

function markedEntry(t, step, args) {
  const dir = mealkitCopy(t);
  const run = ddd(path.dirname(dir), ["mark", ...args]);
  assert.equal(run.code, 0, run.stderr);
  return readJsonFile(path.join(dir, "manifest.json")).steps[step];
}

test("init accepts a unique prefix of an option", (t) => {
  assert.equal(initManifest(t, ["--proj", "shop"]).project, "shop");
});

test("init accepts an inline value with a sign and spaces", (t) => {
  assert.equal(initManifest(t, ["--project", "shop", "--teams= +3 "]).scale_target.teams, 3);
});

test("init takes a negative number as an option value", (t) => {
  assert.equal(initManifest(t, ["--project", "shop", "--deployables-min", "-2"]).scale_target.deployables_min, -2);
});

test("init keeps the last value of a repeated option", (t) => {
  assert.equal(initManifest(t, ["--project=first", "--project", "last"]).project, "last");
});

test("init keeps an inline value that holds an equals sign", (t) => {
  assert.equal(initManifest(t, ["--project", "shop", "--notes=a=b"]).scale_target.notes, "a=b");
});

test("init accepts an inline choice", (t) => {
  assert.equal(initManifest(t, ["--project", "shop", "--depth=light"]).depth, "light");
});

test("init -h prints the init usage and writes nothing", (t) => {
  const root = tempRoot(t);
  const run = ddd(root, ["init", "--project", "shop", "-h"]);
  assert.deepEqual(run, { code: 0, stdout: helpLine("init"), stderr: "" });
  assert.equal(fs.existsSync(path.join(root, "ddd")), false);
});

test("mark --help prints the mark usage", (t) => {
  const run = ddd(tempRoot(t), ["mark", "--help"]);
  assert.deepEqual(run, { code: 0, stdout: helpLine("mark"), stderr: "" });
});

test("mark --artifacts takes values up to the next option", (t) => {
  const entry = markedEntry(t, "understand", ["understand", "done", "--artifacts", "a", "b", "--note", "n"]);
  assert.deepEqual([entry.artifacts, entry.note], [["a", "b"], "n"]);
});

test("mark --artifacts with no value records an empty list", (t) => {
  assert.deepEqual(markedEntry(t, "understand", ["understand", "done", "--artifacts"]).artifacts, []);
});

test("mark --artifacts takes 1 inline value", (t) => {
  assert.deepEqual(markedEntry(t, "understand", ["understand", "done", "--artifacts=x.md"]).artifacts, ["x.md"]);
});

test("mark --artifacts stops at a double dash", (t) => {
  assert.deepEqual(markedEntry(t, "understand", ["--artifacts", "a", "--", "understand", "done"]).artifacts, ["a"]);
});

test("mark takes positionals after a double dash", (t) => {
  assert.equal(markedEntry(t, "code", ["--mode", "interactive", "--", "code", "draft"]).status, "draft");
});

test("mark takes a negative open question count", (t) => {
  assert.equal(markedEntry(t, "understand", ["understand", "done", "--open-questions", "-1"]).open_questions, -1);
});
