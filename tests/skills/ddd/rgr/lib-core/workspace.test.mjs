import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { test } from "node:test";
import { FOLDER, loadWorkspace, pathExists, projectRoot, resolvePath } from "../../../../../skills/ddd-orchestrate/scripts/lib/workspace.mjs";
import { mealkitCopy } from "./support.mjs";

test("loadWorkspace records a step file that is not valid JSON as a problem", (t) => {
  const dir = mealkitCopy(t);
  const file = path.join(dir, FOLDER.connect, "connect.json");
  fs.writeFileSync(file, "{");
  const ws = loadWorkspace(dir);
  assert.equal(Object.hasOwn(ws.steps, "connect"), false);
  assert.deepEqual(ws.problems.map((p) => [p.step, p.path]), [["connect", file]]);
});

test("loadWorkspace loads each step file that exists", (t) => {
  const ws = loadWorkspace(mealkitCopy(t));
  assert.deepEqual(Object.keys(ws.files), ["understand", "discover", "decompose", "strategize", "connect", "organise", "define", "code", "contracts"]);
});

test("loadWorkspace has no glossary when the file is missing", (t) => {
  const dir = mealkitCopy(t);
  fs.rmSync(path.join(dir, "glossary.md"));
  assert.equal(loadWorkspace(dir).glossary, null);
});

test("projectRoot strips the manifest ddd_dir from the ddd dir", () => {
  assert.deepEqual([projectRoot("/p/docs/ddd/", { ddd_dir: "/docs/ddd/" }), projectRoot("/p/ddd", null), projectRoot("/p/x/other", { ddd_dir: "ddd" })], ["/p", "/p", "/p/x"]);
});

test("resolvePath joins a relative path to the project root and keeps an absolute one", () => {
  assert.deepEqual([resolvePath("a.md", "/p/ddd", null), resolvePath("/abs.md", "/p/ddd", null), resolvePath("", "/p/ddd", null)], ["/p/a.md", "/abs.md", null]);
});

test("pathExists is true for an empty path and checks the resolved file", (t) => {
  const dir = mealkitCopy(t);
  assert.deepEqual([pathExists("", dir, null), pathExists("ddd/manifest.json", dir, null), pathExists("ddd/none", dir, null)], [true, true, false]);
});
