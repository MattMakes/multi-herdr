import assert from "node:assert/strict";
import { test } from "node:test";
import { CHECK_CASES, runCheckCase } from "./check-cases.mjs";
import { snapshot } from "./harness.mjs";

async function matchesSnapshot(c) {
  assert.equal(await runCheckCase(c), snapshot(`check-${c.name}`));
}

function registerCheckCase(c) {
  test(`code check: ${c.name}`, matchesSnapshot.bind(undefined, c));
}

CHECK_CASES.forEach(registerCheckCase);
