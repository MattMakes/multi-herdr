import assert from "node:assert/strict";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { openLinks } from "../links.mjs";

test("a code still gives its URL when the store opens again", (t) => {
  const folder = mkdtempSync(join(tmpdir(), "links-"));
  t.after(() => rmSync(folder, { recursive: true }));
  const code = openLinks(folder).add("https://example.com/a");
  assert.equal(openLinks(folder).find(code), "https://example.com/a");
});
