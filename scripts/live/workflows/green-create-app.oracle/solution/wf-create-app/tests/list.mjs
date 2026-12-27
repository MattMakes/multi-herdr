import assert from "node:assert/strict";
import { test } from "node:test";
import { addItem, removeItem, renderPage, tickItem } from "../list.mjs";

test("add, tick and remove change the list", () => {
  const items = new Map();
  addItem(items, "Tea");
  addItem(items, "Rice");
  tickItem(items, "Tea");
  removeItem(items, "Rice");
  assert.deepEqual([...items], [["Tea", true]]);
});

test("the page shows the text of an item as text", () => {
  const page = renderPage(new Map([["<b>Tea", false]]));
  assert.ok(page.includes("Remove &lt;b>Tea"));
  assert.ok(!page.includes("<b>Tea"));
});
