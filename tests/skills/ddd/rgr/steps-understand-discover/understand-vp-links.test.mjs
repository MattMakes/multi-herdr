import assert from "node:assert/strict";
import { test } from "node:test";
import { both, dropField, inField, pushTo, setField } from "./fixture.mjs";
import { addedBy, removedBy, VP_LINK } from "./understand.mjs";

const VP = "Pre-portioned weekly meals";
const NO_ENTRY = `value proposition '${VP}' has no value_proposition_links entry — which capability does it rest on?`;
const CONTESTED_HINT = " and no value proposition rests on it — if the alternative wins, say so in a notes_for_downstream entry for strategize (\"…do not build\")";
const contested = (cap, who) => `capability ${cap} is contested by ${who}${CONTESTED_HINT}`;
const BEATS_NOTHING = `${VP_LINK}: beats nothing — fine when no alternative competes here`;

const inModel = (change) => inField("business_model", change);
const setLinks = (links) => inModel(setField("value_proposition_links", links));
const editLink = (change) => inModel(inField("value_proposition_links", inField(0, change)));
const dropLinks = inModel(dropField("value_proposition_links"));
const dropLinksAndVps = both(dropLinks, inModel(setField("value_propositions", [])));
const noteTo = (step) => pushTo("notes_for_downstream", {
  id: "N2", text: "cap-subscription-management: do not build", for: [step], kind: "decision",
});
const suffixedVp = editLink(setField("value_proposition", " pre-portioned WEEKLY meals (Assumed) "));

test("understand lint warns when value propositions have no links", async () => {
  const expected = ["business_model.value_proposition_links missing — one line per value proposition: {value_proposition: <the string>, capabilities: [cap-…], beats: [alt-…]}"];
  assert.deepEqual(await addedBy(dropLinks, "warnings"), expected);
});

test("understand lint skips missing links when there is no value proposition", async () => {
  assert.deepEqual(await addedBy(dropLinksAndVps, "warnings"), []);
});

test("understand lint drops the contested note when links are missing", async () => {
  assert.deepEqual(await removedBy(dropLinks, "info"), [contested("cap-subscription-management", "alt-rival-mealkit")]);
});

test("understand lint fails when links is not a list", async () => {
  const expected = ["business_model.value_proposition_links must be a list of {value_proposition, capabilities, beats}"];
  assert.deepEqual(await addedBy(setLinks({ a: 1 }), "errors"), expected);
});

test("understand lint fails on a link that is not an object", async () => {
  assert.deepEqual(await addedBy(setLinks(["x"]), "errors"), ["value_proposition_links[0]: not an object"]);
});

test("understand lint warns about a value proposition without a link", async () => {
  assert.deepEqual(await addedBy(setLinks([]), "warnings"), [NO_ENTRY]);
});

test("understand lint fails on a link to an unknown value proposition", async () => {
  const expected = ["value_proposition_links[0]: 'Other' is not one of business_model.value_propositions — copy the canvas string verbatim"];
  assert.deepEqual(await addedBy(editLink(setField("value_proposition", "Other")), "errors"), expected);
});

test("understand lint matches a value proposition without case and the assumed suffix", async () => {
  assert.deepEqual([await addedBy(suffixedVp, "errors"), await addedBy(suffixedVp, "warnings")], [[], []]);
});

test("understand lint warns about a link without capabilities", async () => {
  const expected = [`${VP_LINK}: links to no capability — strategize cannot see what this proposition rests on`];
  assert.deepEqual(await addedBy(editLink(setField("capabilities", [])), "warnings"), expected);
});

test("understand lint reports contested capabilities that no link backs", async () => {
  const expected = [contested("cap-menu-planning", "alt-supermarket-shop, alt-rival-mealkit"), contested("cap-fulfilment", "alt-rival-mealkit")];
  assert.deepEqual(await addedBy(editLink(setField("capabilities", "x")), "info"), expected);
});

test("understand lint fails on a link to an unknown capability", async () => {
  const expected = [`${VP_LINK}.capabilities: unknown capability 'cap-x'`];
  assert.deepEqual(await addedBy(editLink(pushTo("capabilities", "cap-x")), "errors"), expected);
});

test("understand lint notes a link that beats nothing", async () => {
  assert.deepEqual(await addedBy(editLink(setField("beats", [])), "info"), [BEATS_NOTHING]);
});

test("understand lint notes a beaten id that is not an alternative", async () => {
  const expected = [`${VP_LINK}.beats: 'alt-x' is not an alternatives[] id`];
  assert.deepEqual(await addedBy(editLink(pushTo("beats", "alt-x")), "info"), expected);
});

test("understand lint treats beats that is not a list as nothing beaten", async () => {
  assert.deepEqual(await addedBy(editLink(setField("beats", "alt-x")), "info"), [BEATS_NOTHING]);
});

test("understand lint drops the contested note when a strategize note names the capability", async () => {
  assert.deepEqual(await removedBy(noteTo("strategize"), "info"), [contested("cap-subscription-management", "alt-rival-mealkit")]);
});

test("understand lint keeps the contested note when the note goes to another step", async () => {
  assert.deepEqual(await removedBy(noteTo("define"), "info"), []);
});
