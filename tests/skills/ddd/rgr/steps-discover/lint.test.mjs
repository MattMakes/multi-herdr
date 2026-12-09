import assert from "node:assert/strict";
import path from "node:path";
import { test } from "node:test";
import { main } from "../../../../../skills/ddd-orchestrate/scripts/steps/ddd-discover/lint.mjs";
import { capture, extraEvents, mealkit, pushTo, setAt, setIn, setKey, writeDiscover } from "./harness.mjs";

const BASELINE = [
  "note: pivotal_events: 'subscription-started' is the very first event - pivotal events split the flow, so they sit in the middle",
  "note: pivotal_events: 'box-shipped' is the very last event - pivotal events split the flow, so they sit in the middle",
  "note: commands[charge-card]: produces nothing - every command must lead to at least one event (or it is not a command)",
  "note: commands[charge-card]: no actor and no policy issues it - who or what decides to run this?",
  "note: glossary: 2 terms - the nouns in your events/commands usually give 5-15 shared terms",
  "note: events: 5 events; depth light usually needs 10-25 - missing failure paths, time-based events, or the ends of the timeline?",
];
const SUMMARY = "(review notes, not a gate; ddd validate decides pass/fail)";
const LIGHT_EVENTS = BASELINE[5];
const FIRST_PIVOTAL = BASELINE[0];
const LAST_PIVOTAL = BASELINE[1];
const CONFLICT = "note: hotspots[H1]: conflict hotspot with no notes_for_downstream entry - decompose never sees hotspot prose; " +
  "name the hotspot id in a note, or add one with kind: language, for: [decompose, define] if it is about vocabulary";
const LATER = "decompose|strategize|connect|organise|balance|define|code";
const KINDS = "language|boundary|process|risk|decision|other";

const lintFile = (file, ...args) => capture(main.bind(null, [file, ...args]));
const noteLines = (out) => out.split("\n").filter((line) => line.startsWith("note: "));
const notIn = (list) => (line) => !list.includes(line);
const added = (...lines) => ({ added: lines, removed: [] });

async function delta(doc, ...args) {
  const notes = noteLines((await lintFile(writeDiscover(doc), ...args)).out);
  return { added: notes.filter(notIn(BASELINE)), removed: BASELINE.filter(notIn(notes)) };
}

const changed = (...changes) => delta(mealkit(...changes));
const conflictHotspot = setIn("hotspots", "H1", { kind: "conflict" });
const downstreamNote = (fields) => setKey("notes_for_downstream", [{ id: "N1", text: "x", for: ["decompose"], kind: "risk", ...fields }]);
const sequenceAt = (sequence, index) => setAt("events", index, { sequence });
const coverNote = (text) =>[conflictHotspot, downstreamNote({ text })];

test("discover lint prints the notes of the mealkit board and a summary, and exits 0", async () => {
  const result = await lintFile(writeDiscover(mealkit()));
  const out = [...BASELINE, `lint: 6 notes ${SUMMARY}`, ""].join("\n");
  assert.deepEqual(result, { code: 0, out, err: "" });
});

test("discover lint reports a missing file on stderr and still exits 0", async () => {
  const file = path.join(path.dirname(writeDiscover({})), "absent.json");
  const err = `error: cannot read ${file}: [Errno 2] No such file or directory: '${file}'\n`;
  assert.deepEqual(await lintFile(file), { code: 0, out: "", err });
});

test("discover lint rejects an unknown depth with exit 2", async () => {
  const result = await lintFile(writeDiscover(mealkit()), "--depth", "huge");
  assert.deepEqual([result.code, result.out], [2, ""]);
});

test("discover lint counts 0 notes for an empty object", async () => {
  const result = await lintFile(writeDiscover({}));
  assert.deepEqual(noteLines(result.out), [
    "note: hotspots: none recorded - a storm with no disagreements or unknowns is unusual; check the assumptions list",
    "note: scenarios: 0 scenarios; depth standard expects 2-4 (happy path + alternatives that exercise policies)",
    "note: glossary: 0 terms - the nouns in your events/commands usually give 5-15 shared terms",
    "note: events: 0 events; depth standard usually needs 25-60 - missing failure paths, time-based events, or the ends of the timeline?",
  ]);
});

test("discover lint notes an id that is not a kebab-case slug", async () => {
  const note = "note: actors[Bad_Id]: id is not a kebab-case slug (downstream steps reference it verbatim)";
  assert.deepEqual(await changed(pushTo("actors", { id: "Bad_Id", name: "Chef" })), added(note));
});

test("discover lint notes a hotspot id that is not a short code", async () => {
  const note = "note: hotspots[Hot1]: expected a short code like H1";
  assert.deepEqual(await changed(setIn("hotspots", "H1", { id: "Hot1" })), added(note));
});

test("discover lint accepts a short code with a trailing newline", async () => {
  assert.deepEqual(await changed(setIn("hotspots", "H1", { id: "H1\n" })), added());
});

test("discover lint notes a downstream note id that is not a short code", async () => {
  assert.deepEqual(await changed(downstreamNote({ id: "X1" })), added("note: notes_for_downstream[X1]: expected a short code like N1"));
});

test("discover lint notes an event name that is not past tense", async () => {
  const note = "note: events[box-packed]: name 'Box Pack' does not read as past tense - events are facts that happened (Order Placed)";
  assert.deepEqual(await changed(setIn("events", "box-packed", { name: "Box Pack" })), added(note));
});

test("discover lint reads a particle, an irregular verb and a marked-as word as past tense", async () => {
  const names = [
    setIn("events", "box-packed", { name: "Box Picked Up" }),
    setIn("events", "box-shipped", { name: "Box Sent" }),
    setIn("events", "meals-chosen", { name: "Meals Marked Final" }),
  ];
  assert.deepEqual(await changed(...names), added());
});

test("discover lint does not read a lone particle as a past tense verb", async () => {
  const note = "note: events[box-packed]: name 'Up' does not read as past tense - events are facts that happened (Order Placed)";
  assert.deepEqual(await changed(setIn("events", "box-packed", { name: "Up" })), added(note));
});

test("discover lint notes a technical word in an event name", async () => {
  const note = "note: events[box-packed]: sounds technical (Saved) - what is the business fact behind it?";
  assert.deepEqual(await changed(setIn("events", "box-packed", { name: "Box Saved" })), added(note));
});

test("discover lint notes an event with no command whose actor is not external", async () => {
  const note = "note: events[box-packed]: no triggered_by command and actor is not an external system - time-based? " +
    "give it a command whose actor is the clock (external_systems[] id 'clock'), or set actor to the external system that reports it";
  assert.deepEqual(await changed(setIn("events", "box-packed", { triggered_by: null })), added(note));
});

test("discover lint accepts an event with no command that an external system reports", async () => {
  assert.deepEqual(await changed(setIn("events", "box-shipped", { triggered_by: null })), added());
});

test("discover lint notes an undeclared clock actor on an event with the declare hint", async () => {
  const note = "note: events[box-packed]: actor 'clock' is not declared in actors[] or external_systems[] - declare {id: clock, name: Clock} in external_systems[] once";
  assert.deepEqual(await changed(setIn("events", "box-packed", { actor: "clock" })), added(note));
});

test("discover lint notes an undeclared actor on an event without the hint", async () => {
  const note = "note: events[box-packed]: actor 'chef' is not declared in actors[] or external_systems[]";
  assert.deepEqual(await changed(setIn("events", "box-packed", { actor: "chef" })), added(note));
});

test("discover lint notes a pivotal event that pivotal_events does not list", async () => {
  const note = "note: events[meals-chosen]: pivotal: true but missing from pivotal_events[]";
  assert.deepEqual(await changed(setIn("events", "meals-chosen", { pivotal: true })), added(note));
});

test("discover lint notes a listed pivotal event that is not marked pivotal", async () => {
  const note = "note: pivotal_events: 'box-packed' listed but events[box-packed].pivotal is not true";
  assert.deepEqual(await changed(setIn("events", "box-packed", { pivotal: false })), added(note));
});

test("discover lint notes an event with no data", async () => {
  const note = "note: events[box-packed]: no data[] - ddd-code will want to know what this event carries (ids at least)";
  assert.deepEqual(await changed(setIn("events", "box-packed", { data: [] })), added(note));
});

test("discover lint stops the first and last notes when no pivotal event sits at an end", async () => {
  const ends = [setIn("events", "subscription-started", { pivotal: false }), setIn("events", "box-shipped", { pivotal: false }), setKey("pivotal_events", ["box-packed"])];
  assert.deepEqual(await changed(...ends), { added: [], removed: [FIRST_PIVOTAL, LAST_PIVOTAL] });
});

test("discover lint notes more than 9 pivotal events", async () => {
  const note = "note: pivotal_events: 10 pivotal events - keep the 3-7 that really change the phase; the rest are just important";
  assert.deepEqual(await changed(extraEvents(7, 31, true)), { added: [note], removed: [LIGHT_EVENTS] });
});

test("discover lint accepts 9 pivotal events", async () => {
  assert.deepEqual(await changed(extraEvents(6, 31, true)), { added: [], removed: [LIGHT_EVENTS] });
});

test("discover lint notes duplicate sequence numbers", async () => {
  const note = "note: events: duplicate sequence numbers [20] - the timeline must be a total order";
  assert.deepEqual(await changed(setIn("events", "week-charged", { sequence: 20 })), added(note));
});

test("discover lint notes a phase whose sequence starts below the earlier phase", async () => {
  const note = "note: phases[choosing]: sequence 20 is lower than 22 in the earlier phase 'subscribing' - sequences are global and must follow phase order";
  assert.deepEqual(await changed(setIn("events", "subscription-started", { sequence: 22 })), { added: [note], removed: [FIRST_PIVOTAL] });
});

test("discover lint notes a phase with no events", async () => {
  const note = "note: phases[returning]: phase has no events";
  assert.deepEqual(await changed(pushTo("phases", { id: "returning", name: "Returning", order: 4 })), added(note));
});

test("discover lint notes consecutive sequences", async () => {
  assert.deepEqual(await changed(...[1, 2, 3, 4, 5].map(sequenceAt)), added("note: events: sequences are consecutive - use gaps (10, 20, 30) so inserts are cheap"));
});

test("discover lint notes a command name that is not imperative", async () => {
  const note = "note: commands[pack-box]: name 'Packing Box' does not read as an imperative (Place Order)";
  assert.deepEqual(await changed(setIn("commands", "pack-box", { name: "Packing Box" })), added(note));
});

test("discover lint notes a command that shares a name with an event", async () => {
  const note = "note: commands[pack-box]: command and event share the name ' Box Packed ' - command is the intent, event the fact";
  assert.deepEqual(await changed(setIn("commands", "pack-box", { name: " Box Packed " })), added(note));
});

test("discover lint accepts a command with no actor that a policy issues", async () => {
  const policy = pushTo("policies", { id: "charge-on-pack", name: "Whenever box packed, charge card", when: "box-packed", then: ["charge-card"], kind: "automatic" });
  assert.deepEqual(await changed(policy), { added: [], removed: [BASELINE[3]] });
});

test("discover lint notes an undeclared clock actor on a command with the declare hint", async () => {
  const note = "note: commands[pack-box]: actor 'clock' is not declared in actors[] or external_systems[] - declare {id: clock, name: Clock} in external_systems[] once";
  assert.deepEqual(await changed(setIn("commands", "pack-box", { actor: "clock" })), added(note));
});

test("discover lint notes a policy name that does not start with whenever", async () => {
  const note = "note: policies[pack-on-charge]: name should read 'Whenever <event>, <do command>' so the rule is explicit";
  assert.deepEqual(await changed(setIn("policies", "pack-on-charge", { name: "Pack the box" })), added(note));
});

test("discover lint accepts a policy name that starts with when", async () => {
  assert.deepEqual(await changed(setIn("policies", "pack-on-charge", { name: "  When charged, pack" })), added());
});

test("discover lint notes a policy with an empty then", async () => {
  const note = "note: policies[pack-on-charge]: then[] is empty - a policy that does nothing is a hotspot, not a policy";
  assert.deepEqual(await changed(setIn("policies", "pack-on-charge", { then: [] })), { added: [note], removed: [] });
});

test("discover lint notes a read model that informs no command", async () => {
  const note = "note: read_models[weekly-menu]: informs 'meals-chosen' is not a command - a read model exists to inform a decision";
  assert.deepEqual(await changed(setIn("read_models", "weekly-menu", { informs: "meals-chosen" })), added(note));
});

test("discover lint notes a read model used by an undeclared actor", async () => {
  const note = "note: read_models[weekly-menu]: used_by 'chef' is not a declared actor";
  assert.deepEqual(await changed(setIn("read_models", "weekly-menu", { used_by: "chef" })), added(note));
});

test("discover lint notes a hotspot near an unknown event", async () => {
  assert.deepEqual(await changed(setIn("hotspots", "H1", { near: "box-lost" })), added("note: hotspots[H1]: near 'box-lost' is not an event id"));
});

test("discover lint notes a hotspot that reads like a solution", async () => {
  const note = "note: hotspots[H1]: reads like a solution - record the question, disagreement or risk instead";
  assert.deepEqual(await changed(setIn("hotspots", "H1", { text: " Fix the retry of a failed payment" })), added(note));
});

test("discover lint notes a hotspot text of 14 characters and accepts 15", async () => {
  const note = "note: hotspots[H1]: text is very short - say what is unclear/contested and why it matters";
  const results = [await changed(setIn("hotspots", "H1", { text: "Payment fails?" })), await changed(setIn("hotspots", "H1", { text: "Payment failed?" }))];
  assert.deepEqual(results, [added(note), added()]);
});

test("discover lint notes a downstream note with empty text", async () => {
  const note = "note: notes_for_downstream[N1]: empty text - the note is all the next step will see";
  assert.deepEqual(await changed(downstreamNote({ text: "  " })), added(note));
});

test("discover lint notes a downstream note for an earlier step", async () => {
  const note = `note: notes_for_downstream[N1]: for[] should name later steps only (${LATER}); got ['discover']`;
  assert.deepEqual(await changed(downstreamNote({ for: ["discover"] })), added(note));
});

test("discover lint notes a downstream note with an empty for even from balance", async () => {
  const note = `note: notes_for_downstream[N1]: for[] should name later steps only (${LATER}); got []`;
  assert.deepEqual(await changed(downstreamNote({ for: [], from: "balance" })), added(note));
});

test("discover lint accepts an earlier-step note that comes from balance", async () => {
  assert.deepEqual(await changed(downstreamNote({ for: ["discover"], from: "balance" })), added());
});

test("discover lint notes a downstream note with an unknown kind", async () => {
  const note = `note: notes_for_downstream[N1]: kind None is not one of ${KINDS} - it tells the next step how to use the note`;
  assert.deepEqual(await changed(downstreamNote({ kind: null })), added(note));
});

test("discover lint notes a conflict hotspot that no downstream note covers", async () => {
  assert.deepEqual(await changed(...coverNote("H10: a different hotspot")), added(CONFLICT));
});

test("discover lint pairs a conflict hotspot with a note that names its id", async () => {
  assert.deepEqual(await changed(...coverNote("see H1 for the wording")), added());
});

test("discover lint pairs a conflict hotspot with a note that quotes the same term", async () => {
  const hotspot = setIn("hotspots", "H1", { text: "Two teams mean different things by 'charge' here" });
  assert.deepEqual(await changed(...coverNote("Billing and packing disagree on \"Charge\"."), hotspot), added());
});

test("discover lint pairs a conflict hotspot with a note that shares 2 content words", async () => {
  assert.deepEqual(await changed(...coverNote("If payment fails nobody knows.")), added());
});

test("discover lint does not pair a note that shares 1 content word", async () => {
  assert.deepEqual(await changed(...coverNote("Payment is slow.")), added(CONFLICT));
});

test("discover lint notes too few scenarios for the depth", async () => {
  const note = "note: scenarios: 0 scenarios; depth light expects 1-2 (happy path + alternatives that exercise policies)";
  assert.deepEqual(await changed(setKey("scenarios", [])), added(note));
});

test("discover lint takes the depth flag over the depth of the document", async () => {
  const notes = (await delta(mealkit(), "--depth", "standard")).added;
  assert.deepEqual(notes, [
    "note: scenarios: 1 scenarios; depth standard expects 2-4 (happy path + alternatives that exercise policies)",
    "note: events: 5 events; depth standard usually needs 25-60 - missing failure paths, time-based events, or the ends of the timeline?",
  ]);
});

test("discover lint uses the wide bands for an unknown depth", async () => {
  const notes = [
    "note: scenarios: 0 scenarios; depth huge expects 1-6 (happy path + alternatives that exercise policies)",
    "note: events: 5 events; depth huge usually needs 10-150 - missing failure paths, time-based events, or the ends of the timeline?",
  ];
  assert.deepEqual(await changed(setKey("depth", "huge"), setKey("scenarios", [])), { added: notes, removed: [LIGHT_EVENTS] });
});

test("discover lint notes more events than the depth band", async () => {
  const note = "note: events: 26 events; depth light usually stays within 10-25 - merge design-level detail into single business facts";
  assert.deepEqual(await changed(extraEvents(21, 41, false)), { added: [note], removed: [LAST_PIVOTAL, LIGHT_EVENTS] });
});

test("discover lint notes scenario events out of timeline order", async () => {
  const note = "note: scenarios[S1]: events are not in timeline order - a deliberate loop/retry? say so with \"loops\": true; otherwise a mistake";
  assert.deepEqual(await changed(setIn("scenarios", "S1", { events: ["week-charged", "meals-chosen"] })), added(note));
});

test("discover lint accepts scenario events out of order when the scenario loops", async () => {
  assert.deepEqual(await changed(setIn("scenarios", "S1", { events: ["week-charged", "meals-chosen"], loops: true })), added());
});

test("discover lint notes a scenario with fewer than 2 events", async () => {
  const note = "note: scenarios[S1]: fewer than two events - a scenario is a story, not a single fact";
  assert.deepEqual(await changed(setIn("scenarios", "S1", { events: ["meals-chosen"] })), added(note));
});

test("discover lint notes a glossary term with a context", async () => {
  const note = "note: glossary[Box]: context must be null at this stage (ddd-define assigns contexts)";
  assert.deepEqual(await changed(setAt("glossary", 1, { context: "fulfilment" })), added(note));
});

test("discover lint notes a duplicate glossary term in any case", async () => {
  const term = pushTo("glossary", { term: " BOX ", definition: "again", avoid: ["crate"], context: null });
  const notes = ["note: glossary[BOX]: duplicate term", "note: glossary: 3 terms - the nouns in your events/commands usually give 5-15 shared terms"];
  assert.deepEqual(await changed(term), { added: notes, removed: [BASELINE[4]] });
});

test("discover lint notes a glossary term that is not on the board", async () => {
  const note = "note: glossary[Zebra]: term does not appear in any event/command/read model name or description - is it really on the board?";
  assert.deepEqual(await changed(setAt("glossary", 1, { term: "Zebra" })), added(note));
});

test("discover lint finds a plural glossary term by its stem", async () => {
  assert.deepEqual(await changed(setAt("glossary", 0, { term: "Subscriptions" })), added());
});

test("discover lint notes a glossary term with no avoid words", async () => {
  const note = "note: glossary[Box]: no avoid[] words - if nobody ever uses a synonym, fine; otherwise record the words to avoid";
  assert.deepEqual(await changed(setAt("glossary", 1, { avoid: [] })), added(note));
});
