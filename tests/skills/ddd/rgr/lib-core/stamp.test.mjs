import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { test } from "node:test";
import { ddd, helpLine, jsonText, masked, maskedFile, startedAt, tempRoot, writeJsonFile } from "./support.mjs";

function stepFile(root, name) {
  const file = path.join(root, name);
  writeJsonFile(file, { id: name, produced_at: "2020-01-01T00:00:00Z" });
  return file;
}

function stepFiles(root, names) {
  return names.map(stepFile.bind(undefined, root));
}

test("stamp sets produced_at on each file and prints 1 line per file", (t) => {
  const root = tempRoot(t);
  const files = stepFiles(root, ["a.json", "b.json"]);
  const since = startedAt();
  const run = ddd(root, ["stamp", ...files]);
  assert.equal(run.code, 0, run.stderr);
  assert.equal(masked(run.stdout, since), files.map((f) => `${f}: produced_at=<now>`).join("\n") + "\n");
});

test("stamp rewrites the file as 2-space JSON with the new time", (t) => {
  const root = tempRoot(t);
  const [file] = stepFiles(root, ["a.json"]);
  const since = startedAt();
  ddd(root, ["stamp", file]);
  assert.equal(maskedFile(file, since), jsonText({ id: "a.json", produced_at: "<now>" }));
});

test("stamp stops at the first unreadable file and exits 1", (t) => {
  const root = tempRoot(t);
  const [good] = stepFiles(root, ["a.json"]);
  const bad = path.join(root, "bad.json");
  fs.writeFileSync(bad, "{");
  const run = ddd(root, ["stamp", good, bad, good]);
  assert.equal(run.code, 1);
  assert.equal(run.stdout.split("\n").length, 2);
  assert.match(run.stderr, new RegExp(`^error: cannot stamp ${bad}: .*JSON.*\\n$`));
});

test("stamp keeps the files it stamped before a failure", (t) => {
  const root = tempRoot(t);
  const [good] = stepFiles(root, ["a.json"]);
  const since = startedAt();
  ddd(root, ["stamp", good, path.join(root, "missing.json")]);
  assert.equal(maskedFile(good, since), jsonText({ id: "a.json", produced_at: "<now>" }));
});

test("stamp with no files prints nothing and exits 0", (t) => {
  assert.deepEqual(ddd(tempRoot(t), ["stamp"]), { code: 0, stdout: "", stderr: "" });
});

test("stamp --help prints the stamp usage", (t) => {
  assert.deepEqual(ddd(tempRoot(t), ["stamp", "--help"]), { code: 0, stdout: helpLine("stamp"), stderr: "" });
});
