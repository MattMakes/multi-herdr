import assert from "node:assert/strict";
import fs from "node:fs";
import { test } from "node:test";
import { workspace } from "./fixture.mjs";
import {
  MEALKIT_IDS, markdown, markdownWarnings, report, understandMd,
} from "./understand.mjs";

const TABLE_HINT = " — put ids in the tables so readers can move between md and json";
const MIRROR_HINT = " — the Markdown mirrors the JSON; add the missing ones to notes_for_downstream[]";
const NO_NOTES_HINT = " — prose does not reach ddd-discover; write each as {id: N<n>, text, for: [steps], kind} in the JSON and render the table from it";

const addGoal = (u) => { u.goals.push({ id: "G2", statement: "s", metric: "m", target: "t" }); };
const noAlternatives = (u) => { u.alternatives = []; };
const noNotes = (u) => { u.notes_for_downstream = []; };
const notAmong = (ids) => (id) => !ids.includes(id);
const withoutId = (...ids) => MEALKIT_IDS.filter(notAmong(ids));
const notes = (body) => markdown({ extra: `## Notes for downstream\n\n${body}` });

test("understand lint fails when understand.md is missing", async () => {
  const ddd = workspace();
  fs.rmSync(understandMd(ddd));
  const rep = await report(ddd);
  assert.deepEqual([rep.code, rep.errors], [1, [`${understandMd(ddd)} missing — the human artifact is required`]]);
});

test("understand lint adds no markdown warning for a complete understand.md", async () => {
  assert.deepEqual(await markdownWarnings(markdown()), []);
});

test("understand lint warns about each missing H2", async () => {
  const expected = ["understand.md: missing H2 '## Goals' (see references/understand-template.md)"];
  assert.deepEqual(await markdownWarnings(markdown({ omit: "Goals" })), expected);
});

test("understand lint accepts a numbered H2 in any case", async () => {
  assert.deepEqual(await markdownWarnings(markdown({ omit: "Goals", extra: "## 3) GOALS" })), []);
});

test("understand lint lists the ids that understand.md does not mention", async () => {
  const expected = [`understand.md does not mention ids: G1, N1${TABLE_HINT}`];
  assert.deepEqual(await markdownWarnings(markdown({ ids: withoutId("G1", "N1") })), expected);
});

test("understand lint lists 12 missing ids and an ellipsis for more", async () => {
  const expected = [`understand.md does not mention ids: G1, G2, I1, D1, cap-subscription-management, cap-menu-planning, cap-fulfilment, alt-supermarket-shop, alt-rival-mealkit, C1, A1, Q1 …${TABLE_HINT}`];
  assert.deepEqual(await markdownWarnings(markdown({ ids: [] }), addGoal), expected);
});

test("understand lint lists exactly 12 missing ids without an ellipsis", async () => {
  const expected = [`understand.md does not mention ids: ${MEALKIT_IDS.join(", ")}${TABLE_HINT}`];
  assert.deepEqual(await markdownWarnings(markdown({ ids: [] })), expected);
});

test("understand lint does not count an id inside a longer word", async () => {
  const expected = [`understand.md does not mention ids: G1${TABLE_HINT}`];
  assert.deepEqual(await markdownWarnings(markdown({ ids: [...withoutId("G1"), "G1x", "xG1-a"] })), expected);
});

test("understand lint wants the alternatives table when alternatives exist", async () => {
  const expected = ["understand.md: no '### 8a. Alternatives today' table — render alternatives[] from the JSON (see references/understand-template.md)"];
  assert.deepEqual(await markdownWarnings(markdown({ alt: false })), expected);
});

test("understand lint does not want the alternatives table without alternatives", async () => {
  const ids = withoutId("alt-supermarket-shop", "alt-rival-mealkit");
  assert.deepEqual(await markdownWarnings(markdown({ alt: false, ids }), noAlternatives), []);
});

test("understand lint wants the value proposition table when links exist", async () => {
  const expected = ["understand.md: no '### 2b. Value proposition → capability → beats' table — render value_proposition_links[] from the JSON"];
  assert.deepEqual(await markdownWarnings(markdown({ vp: false })), expected);
});

test("understand lint counts note bullets against the JSON notes", async () => {
  const expected = [`understand.md 'Notes for downstream' lists 2 item(s) but the JSON has 1 note(s)${MIRROR_HINT}`];
  assert.deepEqual(await markdownWarnings(notes("- first\n2. second\n")), expected);
});

test("understand lint counts note table rows without the header and the rule", async () => {
  const expected = [`understand.md 'Notes for downstream' lists 2 item(s) but the JSON has 1 note(s)${MIRROR_HINT}`];
  assert.deepEqual(await markdownWarnings(notes("| id | text |\n|---|---|\n| N1 | a |\n| N2 | b |\n")), expected);
});

test("understand lint does not count placeholder note items", async () => {
  assert.deepEqual(await markdownWarnings(notes("- none\n- n/a\n- First\n| x |\n|---|\n| — | - |\n")), []);
});

test("understand lint warns when understand.md lists notes and the JSON has none", async () => {
  const expected = [`understand.md 'Notes for downstream' lists 1 item(s) but understand.json has no notes_for_downstream${NO_NOTES_HINT}`];
  assert.deepEqual(await markdownWarnings(markdown({ ids: withoutId("N1"), extra: "## Notes for downstream\n\n- one" }), noNotes), expected);
});

test("understand lint stops a notes section at the next heading of its level", async () => {
  assert.deepEqual(await markdownWarnings(notes("- a\n## Other\n- b\n- c\n")), []);
});

test("understand lint keeps a deeper heading inside the notes section", async () => {
  const expected = [`understand.md 'Notes for downstream' lists 2 item(s) but the JSON has 1 note(s)${MIRROR_HINT}`];
  assert.deepEqual(await markdownWarnings(notes("- a\n### Sub\n- b\n")), expected);
});

test("understand lint joins the titles of every notes section", async () => {
  const expected = [`understand.md 'Notes; Downstream risks' lists 2 item(s) but the JSON has 1 note(s)${MIRROR_HINT}`];
  assert.deepEqual(await markdownWarnings(markdown({ extra: "## Notes\n- a\n\n## Downstream risks\n- b\n" })), expected);
});
