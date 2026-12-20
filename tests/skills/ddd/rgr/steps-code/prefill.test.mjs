import assert from "node:assert/strict";
import { test } from "node:test";
import { PREFILL_CASES, runPrefillCase } from "./prefill-cases.mjs";
import { snapshot } from "./harness.mjs";

async function matchesSnapshot(c) {
  assert.equal(await runPrefillCase(c), snapshot(`prefill-${c.name}`));
}

function registerPrefillCase(c) {
  test(`code prefill: ${c.name}`, matchesSnapshot.bind(undefined, c));
}

PREFILL_CASES.forEach(registerPrefillCase);
