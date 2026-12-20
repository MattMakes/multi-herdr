import assert from "node:assert/strict";
import { test } from "node:test";
import { both, dropField, inField, noChange, pushTo, setField } from "./fixture.mjs";
import { addedBy, addedContaining, addedStarting } from "./understand.mjs";

const PACKER_NO_IMPACT = "actor packer has no impact — whose behaviour changes? give it one, mark it role: off-stage, or record it as a constraint";
const LONG_DELIVERABLE = "deliverable D1 is long and technical — deliverables are the smallest thing that could cause the impact";
const NO_MEASURE = "goal G1 has no metric/target — a goal without a measure is a wish";
const BAND = " capabilities at depth ";

const goal = (change) => inField("goals", inField(0, change));
const cap = (change) => inField("capabilities", inField(2, change));
const deliverable = (change) => inField("deliverables", inField(0, change));
const technical = (n) => deliverable(setField("description", `An api ${"x".repeat(n)}`));
const atDepth = (depth, change = noChange) => both(setField("depth", depth), inField("actors", inField(1, change)));
const scale = (min, max) => inField("scale_target", both(setField("deployables_min", min), setField("deployables_max", max)));
const newCap = (i) => ({ id: `cap-x${i}`, name: `X ${i}`, description: "d", evolution: "custom" });
const capsCount = (n) => setField("capabilities", Array.from({ length: n }, (_, i) => newCap(i)));
const capsAndDepth = (n, depth) => both(capsCount(n), setField("depth", depth));
const anotherGoal = pushTo("goals", { id: "G2", metric: "m", target: "t" });
const impactChange = inField("impacts", inField(0, setField("change", "  Set up the menu")));

test("understand lint warns about a goal without a metric", async () => {
  assert.deepEqual(await addedBy(goal(setField("metric", "")), "warnings"), [NO_MEASURE]);
});

test("understand lint warns about a goal without a target", async () => {
  assert.deepEqual(await addedBy(goal(dropField("target")), "warnings"), [NO_MEASURE]);
});

test("understand lint warns about a goal without impacts", async () => {
  assert.deepEqual(await addedStarting(anotherGoal, "warnings", "goal "), ["goal G2 has no impacts — a 'why' with no 'how'"]);
});

test("understand lint checks only the first person at light depth", async () => {
  assert.deepEqual(await addedStarting(atDepth("light"), "warnings", "actor "), []);
});

test("understand lint checks every person at standard depth", async () => {
  assert.deepEqual(await addedStarting(atDepth("standard"), "warnings", "actor "), [PACKER_NO_IMPACT]);
});

test("understand lint skips an off-stage person", async () => {
  assert.deepEqual(await addedStarting(atDepth("deep", setField("role", "off-stage")), "warnings", "actor "), []);
});

test("understand lint checks an organisation like a person", async () => {
  assert.deepEqual(await addedStarting(atDepth("deep", setField("kind", "organisation")), "warnings", "actor "), [PACKER_NO_IMPACT]);
});

test("understand lint skips an actor that is a system", async () => {
  assert.deepEqual(await addedStarting(atDepth("deep", setField("kind", "system")), "warnings", "actor "), []);
});

test("understand lint warns about an impact that reads like a deliverable", async () => {
  const expected = ["impact I1 '  Set up the menu' reads like a deliverable — phrase it as a behaviour change of subscriber"];
  assert.deepEqual(await addedBy(impactChange, "warnings"), expected);
});

test("understand lint warns about a long technical must deliverable", async () => {
  assert.deepEqual(await addedBy(technical(114), "warnings"), [LONG_DELIVERABLE]);
});

test("understand lint accepts a technical must deliverable of 120 characters", async () => {
  assert.deepEqual(await addedBy(technical(113), "warnings"), []);
});

test("understand lint accepts a long must deliverable without solution words", async () => {
  assert.deepEqual(await addedBy(deliverable(setField("description", "y".repeat(200))), "warnings"), []);
});

test("understand lint accepts a long technical should deliverable", async () => {
  assert.deepEqual(await addedBy(both(technical(150), deliverable(setField("priority", "should"))), "warnings"), []);
});

test("understand lint warns about too many capabilities for the depth", async () => {
  const expected = ["9 capabilities at depth light; expected 3–8 (merge or split, or change depth)"];
  assert.deepEqual(await addedContaining(capsCount(9), "warnings", BAND), expected);
});

test("understand lint accepts the upper capability band", async () => {
  assert.deepEqual(await addedContaining(capsCount(8), "warnings", BAND), []);
});

test("understand lint uses the standard band without a depth", async () => {
  const expected = ["3 capabilities at depth standard; expected 4–15 (merge or split, or change depth)"];
  assert.deepEqual(await addedContaining(dropField("depth"), "warnings", BAND), expected);
});

test("understand lint uses the 3 to 30 band for an unknown depth", async () => {
  const expected = ["31 capabilities at depth huge; expected 3–30 (merge or split, or change depth)"];
  assert.deepEqual(await addedContaining(capsAndDepth(31, "huge"), "warnings", BAND), expected);
});

test("understand lint accepts 30 capabilities for an unknown depth", async () => {
  assert.deepEqual(await addedContaining(capsAndDepth(30, "huge"), "warnings", BAND), []);
});

test("understand lint warns about a capability without an evolution stage", async () => {
  const expected = ["capability cap-fulfilment has no evolution stage — strategize needs it (genesis|custom|product|commodity)"];
  assert.deepEqual(await addedBy(cap(dropField("evolution")), "warnings"), expected);
});

test("understand lint warns about a capability without a description", async () => {
  const expected = ["capability cap-fulfilment has no description — decompose uses it to form subdomains"];
  assert.deepEqual(await addedBy(cap(setField("description", "")), "warnings"), expected);
});

test("understand lint warns about a capability named after a solution", async () => {
  const expected = ["capability 'Order API' names a solution, not what the business does — rename as a noun phrase"];
  assert.deepEqual(await addedBy(cap(setField("name", "Order API")), "warnings"), expected);
});

test("understand lint warns when existing_systems is missing", async () => {
  const expected = ["existing_systems missing — write [] explicitly when there are none"];
  assert.deepEqual(await addedBy(dropField("existing_systems"), "warnings"), expected);
});

test("understand lint warns when non_goals is empty", async () => {
  const expected = ["non_goals empty — name at least one thing this system will not do"];
  assert.deepEqual(await addedBy(setField("non_goals", []), "warnings"), expected);
});

test("understand lint warns when constraints is empty", async () => {
  const expected = ["constraints empty — regulatory, technical, organisational, budget or timeline; there is always one"];
  assert.deepEqual(await addedStarting(setField("constraints", []), "warnings", "constraints"), expected);
});

test("understand lint fails when deployables_min is above deployables_max", async () => {
  const expected = ["scale_target: need 1 <= deployables_min <= deployables_max (got 3, 2)"];
  assert.deepEqual(await addedBy(scale(3, 2), "errors"), expected);
});

test("understand lint fails when deployables_min is below 1", async () => {
  const expected = ["scale_target: need 1 <= deployables_min <= deployables_max (got 0, 2)"];
  assert.deepEqual(await addedBy(scale(0, 2), "errors"), expected);
});

test("understand lint accepts equal deployable bounds", async () => {
  assert.deepEqual(await addedBy(scale(2, 2), "errors"), []);
});

test("understand lint skips the deployable check for a value that is not an integer", async () => {
  assert.deepEqual(await addedBy(scale(3.5, 2), "errors"), []);
});

test("understand lint warns when scale_target has no team count", async () => {
  const expected = ["scale_target.teams missing — organise needs a team count"];
  assert.deepEqual(await addedStarting(inField("scale_target", dropField("teams")), "warnings", "scale_target"), expected);
});
