import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { test } from "node:test";
import { MEALKIT_DDD } from "../../paths.mjs";
import { ddd, jsonText, maskedFile, mealkitCopy, readJsonFile, startedAt, tempRoot, writeJsonFile } from "./support.mjs";

function markIn(t, args) {
  const dir = mealkitCopy(t);
  const since = startedAt();
  const run = ddd(path.dirname(dir), ["mark", ...args]);
  return { dir, since, run, file: path.join(dir, "manifest.json") };
}

function entryOf(file, step) {
  return readJsonFile(file).steps[step];
}

function withStepDoc(t, folder, step, doc) {
  const dir = mealkitCopy(t);
  fs.writeFileSync(path.join(dir, folder, `${step}.json`), doc);
  return dir;
}

test("mark done records the status, open questions and artifacts", (t) => {
  const before = readJsonFile(path.join(MEALKIT_DDD, "manifest.json"));
  const { since, run, file } = markIn(t, ["discover", "done"]);
  const discover = { status: "done", updated: "<now>", mode: "auto", open_questions: 1,
    artifacts: ["ddd/02-discover/discover.json", "ddd/02-discover/event-storm.md"] };
  const expected = { ...before, updated: "<now>", steps: { ...before.steps, discover } };
  assert.equal(run.code, 0, run.stderr);
  assert.equal(maskedFile(file, since), jsonText(expected));
});

test("mark prints the status, open questions and artifact count", (t) => {
  const { run } = markIn(t, ["discover", "done"]);
  assert.deepEqual(run, { code: 0, stdout: "discover: done (1 open questions), 2 artifacts\n", stderr: "" });
});

test("mark draft walks nested folders in sorted order", (t) => {
  const { file } = markIn(t, ["define", "draft"]);
  assert.deepEqual(entryOf(file, "define").artifacts, [
    "ddd/08-define/billing/bounded-context-canvas.md",
    "ddd/08-define/define.json",
    "ddd/08-define/fulfilment/bounded-context-canvas.md",
    "ddd/08-define/subscriptions/bounded-context-canvas.md",
    "ddd/08-define/system-context.md",
  ]);
});

test("mark with a trailing slash on --dir makes artifact paths relative to the ddd dir", (t) => {
  const { file } = markIn(t, ["--dir", "ddd/", "discover", "done"]);
  assert.deepEqual(entryOf(file, "discover").artifacts, ["02-discover/discover.json", "02-discover/event-storm.md"]);
});

test("mark skips hidden files in the step folder", (t) => {
  const dir = mealkitCopy(t);
  fs.writeFileSync(path.join(dir, "02-discover", ".draft.md"), "x");
  ddd(path.dirname(dir), ["mark", "discover", "draft"]);
  assert.deepEqual(entryOf(path.join(dir, "manifest.json"), "discover").artifacts, ["ddd/02-discover/discover.json", "ddd/02-discover/event-storm.md"]);
});

test("mark pending keeps the old artifact list", (t) => {
  const dir = mealkitCopy(t);
  ddd(path.dirname(dir), ["mark", "discover", "done"]);
  fs.writeFileSync(path.join(dir, "02-discover", "new.md"), "x");
  const run = ddd(path.dirname(dir), ["mark", "discover", "pending"]);
  assert.equal(run.stdout, "discover: pending (1 open questions), 2 artifacts\n");
  assert.equal(entryOf(path.join(dir, "manifest.json"), "discover").artifacts.length, 2);
});

test("mark skipped does not walk the step folder", (t) => {
  const { run, file } = markIn(t, ["discover", "skipped"]);
  assert.equal(run.stdout, "discover: skipped (1 open questions)\n");
  assert.equal(Object.hasOwn(entryOf(file, "discover"), "artifacts"), false);
});

test("mark --open-questions overrides the count in the step file", (t) => {
  const { run } = markIn(t, ["discover", "skipped", "--open-questions", "7"]);
  assert.equal(run.stdout, "discover: skipped (7 open questions)\n");
});

test("mark counts the keys of an open questions object", (t) => {
  const dir = withStepDoc(t, "01-understand", "understand", JSON.stringify({ open_questions: { a: 1, b: 2 } }));
  const run = ddd(path.dirname(dir), ["mark", "understand", "pending"]);
  assert.equal(run.stdout, "understand: pending (2 open questions)\n");
});

test("mark counts 0 open questions for any other value", (t) => {
  const dir = withStepDoc(t, "01-understand", "understand", JSON.stringify({ open_questions: "many" }));
  const run = ddd(path.dirname(dir), ["mark", "understand", "pending"]);
  assert.equal(run.stdout, "understand: pending (0 open questions)\n");
});

test("mark counts 0 open questions for a step file that is not an object", (t) => {
  const dir = withStepDoc(t, "01-understand", "understand", "[1, 2]");
  const run = ddd(path.dirname(dir), ["mark", "understand", "pending"]);
  assert.equal(run.stdout, "understand: pending (0 open questions)\n");
});

test("mark ignores a step file that is not valid JSON", (t) => {
  const dir = withStepDoc(t, "01-understand", "understand", "{");
  const run = ddd(path.dirname(dir), ["mark", "understand", "done"]);
  assert.deepEqual(run, { code: 0, stdout: "understand: done, 2 artifacts\n", stderr: "" });
});

test("mark of a step with no folder records no open questions or artifacts", (t) => {
  const { run, since, file } = markIn(t, ["balance", "done"]);
  assert.equal(run.stdout, "balance: done\n");
  assert.equal(maskedFile(file, since).includes('"balance": {\n      "status": "done",\n      "updated": "<now>"\n    }'), true);
});

test("mark records the mode, note and explicit artifacts", (t) => {
  const { run, file } = markIn(t, ["code", "done", "--mode", "interactive", "--note", "why", "--artifacts", "x.md"]);
  const entry = entryOf(file, "code");
  assert.equal(run.stdout, "code: done (1 open questions), 1 artifacts\n");
  assert.deepEqual([entry.mode, entry.note, entry.artifacts], ["interactive", "why", ["x.md"]]);
});

test("mark creates a missing step entry", (t) => {
  const root = tempRoot(t);
  writeJsonFile(path.join(root, "ddd", "manifest.json"), { project: "p" });
  const since = startedAt();
  ddd(root, ["mark", "code", "draft"]);
  const expected = { project: "p", steps: { code: { status: "draft", updated: "<now>" } }, updated: "<now>" };
  assert.equal(maskedFile(path.join(root, "ddd", "manifest.json"), since), jsonText(expected));
});

test("mark without a manifest exits 1", (t) => {
  const root = tempRoot(t);
  const run = ddd(root, ["mark", "--dir", "nowhere", "code", "done"]);
  assert.deepEqual(run, { code: 1, stdout: "", stderr: "error: nowhere/manifest.json not found — run ddd init first\n" });
});
