import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { test } from "node:test";
import { main } from "../../../../../skills/ddd-orchestrate/scripts/steps/ddd-discover/glossary.mjs";
import { capture, editJson, setField, workspace } from "./fixture.mjs";

const SUBSCRIPTION = "**Subscription** - A customer's standing weekly order. _Avoid_: plan, membership";
const BOX = "**Box** - One week's delivery for one subscription. _Avoid_: order, shipment";
const FRESH = `# Ubiquitous language: Meal-kit subscription\n\n## Shared\n${SUBSCRIPTION}\n${BOX}\n`;
const CONTEXT_BOX = "**Box** — …. _(differs from the shared meaning — a boundary)_";
const FIXTURE_AFTER = [
  "# Ubiquitous language — Meal-kit subscription", "", "## Shared", SUBSCRIPTION, BOX, "",
  "## Subscriptions context", CONTEXT_BOX, "", "## Billing context", CONTEXT_BOX, "",
  "## Fulfilment context", CONTEXT_BOX, "",
].join("\n");
const EMPTY_NOTE = "note: discover.json has no glossary entries - the Shared section is empty\n";

const discoverJson = (ddd) => path.join(ddd, "02-discover", "discover.json");
const glossaryMd = (ddd) => path.join(ddd, "glossary.md");
const readGlossary = (ddd) => fs.readFileSync(glossaryMd(ddd), "utf8");
const runArgs = (...argv) => capture(main.bind(null, argv));
const run = (ddd, ...args) => runArgs(discoverJson(ddd), ...args);
const wrote = (file, n) => `wrote ${file}: ${n} shared terms\n`;

function withGlossary(text) {
  const ddd = workspace();
  fs.writeFileSync(glossaryMd(ddd), text);
  return ddd;
}

function withoutGlossary() {
  const ddd = workspace();
  fs.rmSync(glossaryMd(ddd));
  return ddd;
}

function withTerms(ddd, glossary) {
  editJson(discoverJson(ddd), setField("glossary", glossary));
  return ddd;
}

async function rewrite(text) {
  const ddd = withGlossary(text);
  const result = await run(ddd);
  return { ...result, text: readGlossary(ddd) };
}

test("glossary creates glossary.md with the manifest title", async () => {
  const ddd = withoutGlossary();
  const result = await run(ddd);
  assert.deepEqual([result, readGlossary(ddd)], [{ code: 0, out: wrote(glossaryMd(ddd), 2), err: "" }, FRESH]);
});

test("glossary keeps the other sections and drops the comment after the shared terms", async () => {
  const ddd = workspace();
  await run(ddd);
  assert.equal(readGlossary(ddd), FIXTURE_AFTER);
});

test("glossary drops prose after the first shared term without a note", async () => {
  const result = await rewrite("# G\n\n## Shared\n**Box** - old\nHand prose.\n");
  assert.deepEqual([result.text, result.err], [`# G\n\n## Shared\n${SUBSCRIPTION}\n${BOX}\n`, ""]);
});

test("glossary keeps prose before the first shared term", async () => {
  const result = await rewrite("# G\n\n## Shared\n\nIntro.  \n\n**Box** - old\n");
  assert.equal(result.text, `# G\n\n## Shared\nIntro.\n\n${SUBSCRIPTION}\n${BOX}\n`);
});

test("glossary keeps a hand term at the end and reports it", async () => {
  const result = await rewrite("# G\n\n## Shared\n**Zebra** – striped  \n");
  const expected = [`# G\n\n## Shared\n${SUBSCRIPTION}\n${BOX}\n\n**Zebra** – striped\n`, "note: kept from previous glossary (not in discover.json): **Zebra** – striped\n"];
  assert.deepEqual([result.text, result.err], expected);
});

test("glossary replaces a hand term that discover.json defines in any case", async () => {
  const result = await rewrite("# G\n\n## Shared\n**SUBSCRIPTION** - old\n");
  assert.deepEqual([result.text, result.err], [`# G\n\n## Shared\n${SUBSCRIPTION}\n${BOX}\n`, ""]);
});

test("glossary drops the seeding placeholder line", async () => {
  const result = await rewrite("# G\n\n## Shared\n  _(seeded by ddd-discover, refined by ddd-define)_\n");
  assert.equal(result.text, `# G\n\n## Shared\n${SUBSCRIPTION}\n${BOX}\n`);
});

test("glossary finds the Shared heading in any case", async () => {
  const result = await rewrite("# G\n\n## Orders\nkeep\n\n##   SHARED  \nold prose\n");
  assert.equal(result.text, `# G\n\n## Orders\nkeep\n\n##   SHARED  \nold prose\n\n${SUBSCRIPTION}\n${BOX}\n`);
});

test("glossary puts a new Shared section first", async () => {
  const result = await rewrite("# G\n\n\n## Orders\n\n\nkeep\n\n\n");
  assert.equal(result.text, `# G\n\n## Shared\n${SUBSCRIPTION}\n${BOX}\n\n## Orders\nkeep\n`);
});

test("glossary adds a title when the file has no H1", async () => {
  const result = await rewrite("Preface\n");
  assert.equal(result.text, `# Ubiquitous language: Meal-kit subscription\n\nPreface\n\n## Shared\n${SUBSCRIPTION}\n${BOX}\n`);
});

test("glossary skips an entry with a context and reports it", async () => {
  const ddd = withTerms(withoutGlossary(), [{ term: "Box", definition: "d", context: "billing" }]);
  const result = await run(ddd);
  const err = `note: skipped 'Box' (context='billing'; discover seeds only context null)\n${EMPTY_NOTE}`;
  assert.deepEqual([result.err, readGlossary(ddd)], [err, "# Ubiquitous language: Meal-kit subscription\n\n## Shared\n"]);
});

test("glossary seeds an entry with an empty context", async () => {
  const ddd = withTerms(withoutGlossary(), [{ term: "Box", definition: "d", context: "" }]);
  await run(ddd);
  assert.equal(readGlossary(ddd), "# Ubiquitous language: Meal-kit subscription\n\n## Shared\n**Box** - d\n");
});

test("glossary ignores an entry without a term", async () => {
  const ddd = withTerms(withoutGlossary(), [{ term: "", definition: "d" }, "x"]);
  const result = await run(ddd);
  assert.deepEqual([result.out, result.err], [wrote(glossaryMd(ddd), 0), EMPTY_NOTE]);
});

test("glossary adds a full stop before the avoid list only when needed", async () => {
  const ddd = withTerms(withoutGlossary(), [{ term: " A ", definition: " Done! ", avoid: [" b ", ""] }, { term: "C", definition: "", avoid: ["d"] }]);
  await run(ddd);
  assert.equal(readGlossary(ddd), "# Ubiquitous language: Meal-kit subscription\n\n## Shared\n**A** - Done! _Avoid_: b\n**C** -  _Avoid_: d\n");
});

test("glossary prints the text and writes nothing with --dry-run", async () => {
  const ddd = withoutGlossary();
  const result = await run(ddd, "--dry-run");
  assert.deepEqual([result, fs.existsSync(glossaryMd(ddd))], [{ code: 0, out: FRESH, err: "" }, false]);
});

test("glossary writes to --glossary and leaves glossary.md unchanged", async () => {
  const ddd = workspace();
  const target = path.join(ddd, "sub", "words.md");
  const result = await run(ddd, "--glossary", target, "--title", "Words");
  assert.deepEqual([result.out, fs.existsSync(glossaryMd(ddd)) && readGlossary(ddd)], [wrote(target, 2), fs.readFileSync(path.join(workspace(), "glossary.md"), "utf8")]);
});

test("glossary titles a --glossary file from the manifest next to it", async () => {
  const ddd = workspace();
  const target = path.join(ddd, "sub", "glossary.md");
  await run(ddd, "--glossary", target, "--title", "Words");
  assert.equal(fs.readFileSync(target, "utf8"), `# Ubiquitous language: Words\n\n## Shared\n${SUBSCRIPTION}\n${BOX}\n`);
});

test("glossary falls back to the title project without a manifest", async () => {
  const ddd = workspace();
  const target = path.join(ddd, "sub", "glossary.md");
  await run(ddd, "--glossary", target);
  assert.equal(fs.readFileSync(target, "utf8").split("\n")[0], "# Ubiquitous language: project");
});

test("glossary exits 2 when discover.json cannot be read", async () => {
  const result = await runArgs("/no/such.json");
  const err = "error: cannot read /no/such.json: [Errno 2] No such file or directory: '/no/such.json'\n";
  assert.deepEqual(result, { code: 2, out: "", err });
});

test("glossary exits 2 when glossary.md cannot be read", async () => {
  const ddd = workspace();
  fs.rmSync(glossaryMd(ddd));
  fs.mkdirSync(glossaryMd(ddd));
  const result = await run(ddd);
  assert.deepEqual([result.code, result.out, result.err.startsWith(`error: cannot read ${glossaryMd(ddd)}: `)], [2, "", true]);
});

test("glossary exits 2 when glossary.md cannot be written", async () => {
  const ddd = workspace();
  const target = path.join(ddd, "glossary.md", "words.md");
  const result = await run(ddd, "--glossary", target);
  assert.deepEqual([result.code, result.out, result.err.startsWith(`error: cannot write ${target}: `)], [2, "", true]);
});

test("glossary exits 2 on a usage error", async () => {
  const result = await runArgs();
  assert.deepEqual([result.code, result.err.split("\n")[1]], [2, "ddd discover glossary: error: the following arguments are required: discover_json"]);
});
