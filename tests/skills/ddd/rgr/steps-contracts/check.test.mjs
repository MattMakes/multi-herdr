import assert from "node:assert/strict";
import fs from "node:fs";
import { test } from "node:test";
import { CONTRACTS, check, expectedCheck, readJson, run, workspace, writeJson } from "./fixture.mjs";

const ENTRY_FILE = `${CONTRACTS}/contracts.json`;
const EXAMPLE = `${CONTRACTS}/examples/choose-meals.json`;
const SCHEMA = `${CONTRACTS}/schemas/choose-meals.schema.json`;
const NEGATIVE = `${CONTRACTS}/examples/choose-meals.invalid.json`;
const STALE = "contracts.md is stale — entries[] or plain_words changed since the last render; run ddd contracts render";

function removeEntries(ddd) {
  const doc = readJson(ddd, ENTRY_FILE);
  doc.entries = [];
  writeJson(ddd, ENTRY_FILE, doc);
}

function makeNegativeValid(ddd) {
  const example = readJson(ddd, EXAMPLE);
  writeJson(ddd, NEGATIVE, [{ why: "must fail", payload: example }]);
}

function changePlainWords(ddd) {
  const doc = readJson(ddd, ENTRY_FILE);
  doc.plain_words.what = "Changed";
  writeJson(ddd, ENTRY_FILE, doc);
}

function addOrphan(ddd) {
  writeJson(ddd, `${CONTRACTS}/examples/orphan.json`, {});
}

function removeSchema(ddd) {
  fs.rmSync(`${ddd}/${SCHEMA}`);
  fs.rmSync(`${ddd}/${NEGATIVE}`);
}

function removeCompanionSchema(ddd) {
  fs.rmSync(`${ddd}/${CONTRACTS}/schemas/choose-meals.response.schema.json`);
}

test("check accepts the rendered mealkit workspace", (t) => {
  assert.deepEqual(check(t, () => {}), expectedCheck());
});

const missingEntries = expectedCheck([
    "cross-party message 'choose-meals' (subscriber → subscriptions) has no contract entry",
    "cross-party message 'week-charged' (billing → fulfilment) has no contract entry",
    "cross-party message 'charge-card' (billing → stripe) has no contract entry",
    STALE,
  ], [
    "schemas/charge-card.schema.json has no contract entry — orphan file",
    "schemas/choose-meals.response.schema.json has no contract entry — orphan file",
    "schemas/choose-meals.schema.json has no contract entry — orphan file",
    "schemas/week-charged.schema.json has no contract entry — orphan file",
    "examples/charge-card.invalid.json has no contract entry — orphan file",
    "examples/charge-card.json has no contract entry — orphan file",
    "examples/choose-meals.invalid.json has no contract entry — orphan file",
    "examples/choose-meals.json has no contract entry — orphan file",
    "examples/choose-meals.response.json has no contract entry — orphan file",
    "examples/week-charged.json has no contract entry — orphan file",
  ], { count: 0 });

test("check rejects missing cross-party entries in catalogue order", (t) => {
  assert.deepEqual(check(t, removeEntries), missingEntries);
});

test("check rejects a negative example that validates", (t) => {
  const error = "[choose-meals] negative example 0 ('must fail') VALIDATES against the schema — " +
    "the rule is described but not encoded; use anyOf/oneOf/if/const/not so it actually fails";
  assert.deepEqual(check(t, makeNegativeValid), expectedCheck([error]));
});

test("check rejects a negative example without a reason", (t) => {
  const prepare = (ddd) => writeJson(ddd, NEGATIVE, [{ why: " ", payload: {} }]);
  const error = '[choose-meals] examples/choose-meals.invalid.json must be a non-empty list of ' +
    '{"why": "<the rule this payload breaks>", "payload": <the payload>} objects';
  assert.deepEqual(check(t, prepare), expectedCheck([error]));
});

test("check detects a change to plain words after render", (t) => {
  assert.deepEqual(check(t, changePlainWords), expectedCheck([STALE]));
});

test("check treats an orphan example as a warning", (t) => {
  assert.deepEqual(check(t, addOrphan), expectedCheck([], [
    "examples/orphan.json has no contract entry — orphan file",
  ]));
});

test("check fails on a warning in strict mode", (t) => {
  assert.deepEqual(check(t, addOrphan, "--strict"), expectedCheck([], [
    "examples/orphan.json has no contract entry — orphan file",
  ], { strict: true }));
});

test("check reports a missing primary schema", (t) => {
  assert.deepEqual(check(t, removeSchema), expectedCheck([
    "[choose-meals] schema file 'ddd/10-contracts/schemas/choose-meals.schema.json' not found",
  ]));
});

test("check reports a companion example with no companion schema", (t) => {
  assert.deepEqual(check(t, removeCompanionSchema), expectedCheck([
    "[choose-meals] examples/choose-meals.response.json exists but schemas/choose-meals.response.schema.json does not — " +
    "an example nothing validates proves nothing",
  ]));
});

test("check exits 1 when contracts JSON is absent", (t) => {
  const prepare = (ddd) => fs.rmSync(`${ddd}/${ENTRY_FILE}`);
  assert.deepEqual(check(t, prepare), expectedCheck([
    "10-contracts/contracts.json missing — run ddd contracts prefill first",
  ], [], { count: 0, messages: 0 }));
});

test("check exits 2 when connect is absent", (t) => {
  const ddd = workspace(t);
  fs.rmSync(`${ddd}/05-connect/connect.json`);
  assert.deepEqual(run("check", ddd), {
    status: 2, stdout: "", stderr: `error: 05-connect/connect.json not found under ${ddd}\n`,
  });
});
