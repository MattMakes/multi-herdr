import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { test } from "node:test";
import { ddd, jsonText, maskedFile, mealkitCopy, readJsonFile, startedAt, tempRoot, writeJsonFile } from "./support.mjs";

const PENDING_STEPS = {
  understand: { status: "pending" },
  discover: { status: "pending" },
  decompose: { status: "pending" },
  strategize: { status: "pending" },
  connect: { status: "pending" },
  organise: { status: "pending" },
  balance: { status: "pending" },
  define: { status: "pending" },
  code: { status: "pending" },
  contracts: { status: "pending" },
};

const NEW_MANIFEST = {
  schema_version: 1,
  project: "shop",
  title: "shop",
  ddd_dir: "ddd",
  created: "<now>",
  updated: "<now>",
  mode: "interactive",
  depth: "standard",
  scale_target: { deployables_min: 1, deployables_max: 3, teams: 1, notes: "" },
  sources: [],
  steps: PENDING_STEPS,
};

function newManifest(fields) {
  return { ...NEW_MANIFEST, ...fields };
}

function initIn(t, args) {
  const root = tempRoot(t);
  const since = startedAt();
  const run = ddd(root, ["init", ...args]);
  return { root, since, run, file: path.join(root, "ddd", "manifest.json") };
}

function understandFile(root, doc) {
  const file = path.join(root, "understand.json");
  writeJsonFile(file, doc);
  return file;
}

test("init creates a manifest with the defaults", (t) => {
  const { since, run, file } = initIn(t, ["--project", "shop"]);
  assert.equal(run.code, 0, run.stderr);
  assert.equal(maskedFile(file, since), jsonText(newManifest({})));
});

test("init prints the created file and the settings", (t) => {
  const { run, file } = initIn(t, ["--project", "shop"]);
  const settings = 'mode=interactive depth=standard scale_target={"deployables_min": 1, "deployables_max": 3, "teams": 1, "notes": ""}';
  assert.deepEqual(run, { code: 0, stdout: `created ${file}\n${settings}\n`, stderr: "" });
});

test("init writes the glossary seed with the title", (t) => {
  const { root } = initIn(t, ["--project", "shop", "--title", "Shop & Co"]);
  const glossary = fs.readFileSync(path.join(root, "ddd", "glossary.md"), "utf8");
  assert.equal(glossary, "# Ubiquitous language: Shop & Co\n\n## Shared\n\n_(seeded by ddd-discover, refined by ddd-define)_\n");
});

test("init writes the ddd dir relative to the working directory", (t) => {
  const { since, file } = initIn(t, ["--dir", "docs/design", "--project", "shop"]);
  const written = path.join(path.dirname(path.dirname(file)), "docs", "design", "manifest.json");
  assert.equal(maskedFile(written, since), jsonText(newManifest({ ddd_dir: "docs/design" })));
});

test("init sets every flag on a new manifest", (t) => {
  const args = ["--project", "shop", "--title", "Shop", "--mode", "auto", "--depth", "deep", "--deployables-min", "2",
    "--deployables-max", "5", "--teams", "3", "--notes", "n", "--source", "a.md", "--source", "b.md", "--source", "a.md"];
  const { since, file } = initIn(t, args);
  const expected = newManifest({ title: "Shop", mode: "auto", depth: "deep", sources: ["a.md", "b.md"],
    scale_target: { deployables_min: 2, deployables_max: 5, teams: 3, notes: "n" } });
  assert.equal(maskedFile(file, since), jsonText(expected));
});

test("init without --project on a new manifest exits 1 and writes no manifest", (t) => {
  const { root, run, file } = initIn(t, []);
  assert.deepEqual(run, { code: 1, stdout: "", stderr: "error: --project is required when creating a new manifest\n" });
  assert.equal(fs.existsSync(file), false);
  assert.deepEqual(fs.readdirSync(path.join(root, "ddd")), []);
});

test("init updates an existing manifest and keeps its other fields", (t) => {
  const dir = mealkitCopy(t);
  const before = readJsonFile(path.join(dir, "manifest.json"));
  const since = startedAt();
  const run = ddd(path.dirname(dir), ["init", "--mode", "interactive", "--teams", "4", "--source", "README.md", "--source", "docs/x.md"]);
  const expected = { ...before, updated: "<now>", mode: "interactive",
    scale_target: { ...before.scale_target, teams: 4 }, sources: ["README.md", "docs/x.md"] };
  assert.equal(run.code, 0, run.stderr);
  assert.equal(maskedFile(path.join(dir, "manifest.json"), since), jsonText(expected));
});

test("init prints updated for an existing manifest", (t) => {
  const dir = mealkitCopy(t);
  const run = ddd(path.dirname(dir), ["init"]);
  const settings = 'mode=auto depth=light scale_target={"deployables_min": 1, "deployables_max": 3, "teams": 1, "notes": "solo dev"}';
  assert.deepEqual(run, { code: 0, stdout: `updated ${path.join(dir, "manifest.json")}\n${settings}\n`, stderr: "" });
});

test("init --title replaces the title of an existing manifest", (t) => {
  const dir = mealkitCopy(t);
  ddd(path.dirname(dir), ["init", "--title", "Other"]);
  assert.equal(readJsonFile(path.join(dir, "manifest.json")).title, "Other");
});

test("init keeps an existing glossary", (t) => {
  const dir = mealkitCopy(t);
  const before = fs.readFileSync(path.join(dir, "glossary.md"), "utf8");
  ddd(path.dirname(dir), ["init", "--title", "Other"]);
  assert.equal(fs.readFileSync(path.join(dir, "glossary.md"), "utf8"), before);
});

test("init fills the missing keys of a sparse manifest", (t) => {
  const root = tempRoot(t);
  writeJsonFile(path.join(root, "ddd", "manifest.json"), { project: "p", steps: { code: { status: "done" } } });
  const since = startedAt();
  const run = ddd(root, ["init"]);
  const steps = { code: { status: "done" }, ...PENDING_STEPS, code: { status: "done" } };
  const expected = { project: "p", steps, scale_target: {}, updated: "<now>" };
  assert.deepEqual(run.stdout.split("\n").slice(1), ["mode=undefined depth=undefined scale_target={}", ""]);
  assert.equal(maskedFile(path.join(root, "ddd", "manifest.json"), since), jsonText(expected));
});

test("init takes the scale target and the title from an understand file", (t) => {
  const root = tempRoot(t);
  const from = understandFile(root, { scale_target: { teams: 5, notes: "u", extra: 9 }, system: { name: "Shop System" } });
  const since = startedAt();
  ddd(root, ["init", "--project", "shop", "--from-understand", from]);
  const expected = newManifest({ title: "Shop System", scale_target: { deployables_min: 1, deployables_max: 3, teams: 5, notes: "u" } });
  assert.equal(maskedFile(path.join(root, "ddd", "manifest.json"), since), jsonText(expected));
});

test("init keeps an explicit title over the understand system name", (t) => {
  const root = tempRoot(t);
  const from = understandFile(root, { system: { name: "Shop System" } });
  ddd(root, ["init", "--project", "shop", "--title", "Given", "--from-understand", from]);
  assert.equal(readJsonFile(path.join(root, "ddd", "manifest.json")).title, "Given");
});

test("init keeps a custom title over the understand system name", (t) => {
  const dir = mealkitCopy(t);
  const from = understandFile(path.dirname(dir), { system: { name: "Shop System" } });
  ddd(path.dirname(dir), ["init", "--from-understand", from]);
  assert.equal(readJsonFile(path.join(dir, "manifest.json")).title, "Meal-kit subscription");
});

test("init ignores an understand scale target that is not an object", (t) => {
  const root = tempRoot(t);
  const from = understandFile(root, { scale_target: [1, 2], system: "flat" });
  const since = startedAt();
  ddd(root, ["init", "--project", "shop", "--from-understand", from]);
  assert.equal(maskedFile(path.join(root, "ddd", "manifest.json"), since), jsonText(newManifest({})));
});

test("init lets flags override the understand scale target", (t) => {
  const root = tempRoot(t);
  const from = understandFile(root, { scale_target: { teams: 5, deployables_max: 9 } });
  ddd(root, ["init", "--project", "shop", "--teams", "2", "--from-understand", from]);
  const st = readJsonFile(path.join(root, "ddd", "manifest.json")).scale_target;
  assert.deepEqual(st, { deployables_min: 1, deployables_max: 9, teams: 2, notes: "" });
});

test("init with an unreadable understand file exits 1", (t) => {
  const root = tempRoot(t);
  const from = path.join(root, "missing.json");
  const run = ddd(root, ["init", "--project", "shop", "--from-understand", from]);
  const message = `error: cannot read ${from}: ENOENT: no such file or directory, open '${from}'\n`;
  assert.deepEqual(run, { code: 1, stdout: "", stderr: message });
  assert.equal(fs.existsSync(path.join(root, "ddd", "manifest.json")), false);
});
