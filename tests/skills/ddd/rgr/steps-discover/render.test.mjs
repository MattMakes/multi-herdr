import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { main } from "../../../../../skills/ddd-orchestrate/scripts/steps/ddd-discover/render.mjs";
import { capture, extraEvents, FIXTURE_STORM, mealkit, pushTo, setIn, setKey, writeDiscover } from "./harness.mjs";

const SNAPSHOTS = path.join(path.dirname(fileURLToPath(import.meta.url)), "snapshots");
const snapshot = (name) => fs.readFileSync(path.join(SNAPSHOTS, name), "utf8");
const lineCount = (text) => text.split("\n").length - 1;

const renderFile = (file, ...args) => capture(main.bind(null, [file, ...args]));
const rendered = async (doc, ...args) => (await renderFile(writeDiscover(doc), "--stdout", ...args)).out;
const changed = (...changes) => rendered(mealkit(...changes));
const lines = (text) => text.split("\n");
const diagramCount = (text) => lines(text).filter((line) => line === "```mermaid").length;
const reverseEvents = (doc) => { doc.events.reverse(); };
const missing = (text, expected) => expected.filter((line) => !lines(text).includes(line));

function section(text, heading) {
  const start = text.indexOf(`\n${heading}\n`) + 1;
  const end = text.indexOf("\n## ", start);
  return text.slice(start, end === -1 ? undefined : end);
}

test("discover render prints the mealkit event storm on stdout", async () => {
  const result = await renderFile(writeDiscover(mealkit()), "--stdout");
  assert.deepEqual(result, { code: 0, out: FIXTURE_STORM, err: "" });
});

test("discover render writes event-storm.md next to discover.json", async () => {
  const file = writeDiscover(mealkit());
  const target = path.join(path.dirname(file), "event-storm.md");
  const result = await renderFile(file);
  const expected = { code: 0, out: `wrote ${target} (${lineCount(FIXTURE_STORM)} lines)\n`, err: "" };
  assert.deepEqual([result, fs.readFileSync(target, "utf8")], [expected, FIXTURE_STORM]);
});

test("discover render writes to the -o path", async () => {
  const file = writeDiscover(mealkit());
  const target = path.join(path.dirname(file), "board.md");
  const result = await renderFile(file, "-o", target);
  const expected = { code: 0, out: `wrote ${target} (${lineCount(FIXTURE_STORM)} lines)\n`, err: "" };
  assert.deepEqual([result, fs.readFileSync(target, "utf8")], [expected, FIXTURE_STORM]);
});

test("discover render takes the title flag over the manifest title", async () => {
  assert.equal(lines(await rendered(mealkit(), "--title", "Other"))[0], "# Event storm - Other");
});

test("discover render renders an empty object with the fallback title and the empty markers", async () => {
  const file = writeDiscover({});
  fs.rmSync(path.join(path.dirname(path.dirname(file)), "manifest.json"));
  assert.deepEqual(await renderFile(file, "--stdout"), { code: 0, out: snapshot("empty.md"), err: "" });
});

test("discover render exits 2 when discover.json is missing", async () => {
  const file = path.join(path.dirname(writeDiscover({})), "absent.json");
  const err = `error: cannot read ${file}: [Errno 2] No such file or directory: '${file}'\n`;
  assert.deepEqual(await renderFile(file), { code: 2, out: "", err });
});

test("discover render exits 2 when discover.json is not an object", async () => {
  assert.deepEqual(await renderFile(writeDiscover([])), { code: 2, out: "", err: "error: discover.json must be an object\n" });
});

test("discover render exits 2 when the output cannot be written", async () => {
  const file = writeDiscover(mealkit());
  const target = path.join(path.dirname(file), "absent", "board.md");
  const err = `error: cannot write ${target}: ENOENT: no such file or directory, open '${target}'\n`;
  assert.deepEqual(await renderFile(file, "-o", target), { code: 2, out: "", err });
});

test("discover render orders events by phase and sequence, not by array order", async () => {
  assert.equal(await changed(reverseEvents), FIXTURE_STORM);
});

test("discover render draws 1 diagram per phase with split always", async () => {
  assert.equal(await rendered(mealkit(), "--split", "always"), snapshot("split-always.md"));
});

test("discover render keeps 1 board for 40 events with split auto", async () => {
  const text = await changed(extraEvents(35, 41, false));
  assert.deepEqual([diagramCount(text), text.includes("\n## Board (mermaid)\n")], [1, true]);
});

test("discover render splits 41 events into 1 diagram per phase with split auto", async () => {
  const text = await changed(extraEvents(36, 41, false));
  assert.deepEqual([diagramCount(text), text.includes("\n## Board (mermaid)\n")], [3, false]);
});

test("discover render keeps 1 board for 41 events with split never", async () => {
  const text = await rendered(mealkit(extraEvents(36, 41, false)), "--split", "never");
  assert.deepEqual([diagramCount(text), text.includes("\n## Board (mermaid)\n")], [1, true]);
});

test("discover render shows the external system of an event with no command", async () => {
  const text = await changed(setIn("events", "box-shipped", { triggered_by: null }));
  assert.deepEqual(missing(text, [
    "| 40 | **Box Shipped** (pivotal) `box-shipped` | external: Courier | Courier |  |  | Handed to courier - data: boxId, tracking |",
    "    x_courier[[\"Courier\"]]:::external",
    "  x_courier --> e_box_shipped",
  ]), []);
});

test("discover render marks an event with no command and no external actor", async () => {
  const text = await changed(setIn("events", "box-packed", { triggered_by: null }));
  assert.deepEqual(missing(text, ["| 30 | **Box Packed** (pivotal) `box-packed` | (no command) | Packer |  |  | Physical box ready - data: boxId |"]), []);
});

test("discover render takes the actor of the command when the event has none", async () => {
  const text = await changed(setIn("events", "box-packed", { actor: null }));
  assert.deepEqual(missing(text, ["| 30 | **Box Packed** (pivotal) `box-packed` | Pack Box `pack-box` | Packer |  |  | Physical box ready - data: boxId |"]), []);
});

test("discover render marks a manual policy in the timeline", async () => {
  const text = await changed(setIn("policies", "charge-on-choice", { kind: "manual" }));
  const row = "| 20 | **Meals Chosen** `meals-chosen` | Choose Meals `choose-meals` | Subscriber | Weekly menu | Charge Week (manual) | Weekly choice locked in - data: subscriptionId, week, recipeIds |";
  assert.deepEqual(missing(text, [row]), []);
});

test("discover render escapes a pipe and a newline in a table cell", async () => {
  const text = await changed(setIn("events", "box-packed", { description: "ready | sealed\nlabelled", data: [] }));
  assert.deepEqual(missing(text, ["| 30 | **Box Packed** (pivotal) `box-packed` | Pack Box `pack-box` | Packer |  |  | ready \\| sealed labelled |"]), []);
});

test("discover render lists an event of an unknown phase as unphased", async () => {
  const text = await changed(setIn("events", "box-shipped", { phase: "returns" }));
  assert.equal(section(text, "### Unphased events"), [
    "### Unphased events", "", "_Events whose `phase` is not in `phases[]` - fix the JSON._", "",
    "| # | Event | Triggered by | Actor | Read model | Whenever this, then | Notes |",
    "|---|---|---|---|---|---|---|",
    "| 40 | **Box Shipped** (pivotal) `box-shipped` | Ship Box `ship-box` | Courier |  |  | Handed to courier - data: boxId, tracking |",
    "",
  ].join("\n"));
});

test("discover render marks a phase with no events", async () => {
  const text = await changed(pushTo("phases", { id: "returning", name: "Returning", order: 4 }));
  assert.equal(section(text, "### Phase 4 - Returning"), "### Phase 4 - Returning\n\n_0 events - id `returning`_\n\n(no events in this phase yet)\n");
});

test("discover render shows the raw id of an undeclared command actor", async () => {
  const text = await changed(setIn("commands", "ship-box", { actor: "chef" }));
  assert.deepEqual(missing(text, ["| Ship Box | `ship-box` | chef | `box-shipped` |  |", "    c_ship_box[\"Ship Box\"]:::command"]), []);
});

test("discover render shows the raw id of an undeclared read model user", async () => {
  const text = await changed(setIn("read_models", "weekly-menu", { used_by: "chef" }));
  assert.deepEqual(missing(text, ["| Weekly menu | `weekly-menu` | `choose-meals` | chef |"]), []);
});

test("discover render leaves the user of a read model empty when it is null", async () => {
  const text = await changed(setIn("read_models", "weekly-menu", { used_by: null }));
  assert.deepEqual(missing(text, ["| Weekly menu | `weekly-menu` | `choose-meals` |  |"]), []);
});

test("discover render cuts a hotspot label after 59 characters", async () => {
  const text = await changed(setIn("hotspots", "H1", { text: "What happens if payment fails after meals are chosen and the box is packed?" }));
  assert.deepEqual(missing(text, ["    h_H1>\"H1: What happens if payment fails after meals are chosen and th...\"]:::hotspot"]), []);
});

test("discover render stubs a policy target of no phase as later in split mode", async () => {
  const text = await rendered(mealkit(setIn("policies", "pack-on-charge", { then: ["charge-card"] })), "--split", "always");
  assert.deepEqual(missing(text, ["    stub_charge_card[\"Charge Card -> later\"]:::command", "  p_pack_on_charge --> stub_charge_card"]), []);
});

test("discover render declares a policy target with no event after the phases", async () => {
  const board = lines(section(await changed(setIn("policies", "pack-on-charge", { then: ["charge-card"] })), "## Board (mermaid)"));
  const after = board.lastIndexOf("  end") + 1;
  assert.deepEqual(board.slice(after, after + 2), ["  c_charge_card[\"Charge Card\"]:::command", "  c_start_subscription --> e_subscription_started"]);
});

test("discover render shows only the filled plain words", async () => {
  const text = await changed(setKey("plain_words", { what: " ", riskiest: "Refunds." }));
  assert.deepEqual(lines(text).slice(2, 9), ["## In plain words", "", "**Riskiest:** Refunds.", "", "---", "", "_Step 2 (discover) - produced by `ddd-discover` - mode `auto` - depth `light` - 2026-08-29T10:00:00Z_"]);
});

test("discover render leaves out the plain words block when it is not an object", async () => {
  const text = await changed(setKey("plain_words", "We walked the week."));
  assert.equal(lines(text)[2], "_Step 2 (discover) - produced by `ddd-discover` - mode `auto` - depth `light` - 2026-08-29T10:00:00Z_");
});

test("discover render lists deprecated items as JSON or text", async () => {
  const text = await changed(setKey("deprecated", [{ id: "old" }, "gone-event"]));
  assert.equal(section(text, "## Deprecated (kept for id stability)"), "## Deprecated (kept for id stability)\n\n- {\"id\": \"old\"}\n- gone-event\n");
});

test("discover render counts a pivotal id that is not an event last in the summary", async () => {
  const text = await changed(pushTo("pivotal_events", "ghost"));
  const summary = "- **5 events** in **3 phases** (depth `light` expects roughly 10-25); **4 pivotal**: Subscription Started (subscription-started), Box Packed (box-packed), Box Shipped (box-shipped), ghost";
  assert.deepEqual(missing(text, [summary]), []);
});

test("discover render leaves out the depth band for an unknown depth", async () => {
  const text = await changed(setKey("depth", "huge"));
  const summary = "- **5 events** in **3 phases**; **3 pivotal**: Subscription Started (subscription-started), Box Packed (box-packed), Box Shipped (box-shipped)";
  assert.deepEqual(missing(text, [summary]), []);
});

test("discover render marks a looping scenario and keeps an unknown event id", async () => {
  const text = await changed(setIn("scenarios", "S1", { loops: true, events: ["meals-chosen", "box-lost"] }));
  assert.equal(section(text, "## Scenarios"), "## Scenarios\n\n**S1 - Happy path weekly box** (Subscriber, Packer) _(loops)_\n\nMeals Chosen -> box-lost\n");
});

test("discover render leaves out the aggregate section when there are no candidates", async () => {
  const text = await changed(setKey("aggregate_candidates", []));
  assert.deepEqual([text.includes("## Aggregate candidates"), FIXTURE_STORM.includes("## Aggregate candidates")], [false, true]);
});

test("discover render marks a blocking open question without an owner", async () => {
  const text = await changed(setKey("open_questions", [{ id: "Q1", text: "Who refunds?", blocking: true }]));
  assert.deepEqual(missing(text, ["- **Q1** (blocking): Who refunds?", "- 1 hotspots, 1 scenarios, 2 glossary terms, 1 assumptions, 1 open questions (1 blocking)"]), []);
});

test("discover render lists the notes for downstream", async () => {
  const text = await changed(setKey("notes_for_downstream", [{ id: "N1", text: "H1 decides billing", for: ["decompose", "define"] }]));
  assert.deepEqual(missing(text, ["- **N1** (other -> decompose, define): H1 decides billing"]), []);
});
