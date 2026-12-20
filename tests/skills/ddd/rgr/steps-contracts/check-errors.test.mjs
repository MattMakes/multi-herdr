import assert from "node:assert/strict";
import fs from "node:fs";
import { test } from "node:test";
import { CONTRACTS, check, expectedCheck, readJson, run, workspace, writeJson } from "./fixture.mjs";

const DOC = `${CONTRACTS}/contracts.json`;
const MARKDOWN = `${CONTRACTS}/contracts.md`;
const SCHEMA = `${CONTRACTS}/schemas/choose-meals.schema.json`;
const EXAMPLE = `${CONTRACTS}/examples/choose-meals.json`;
const NEGATIVE = `${CONTRACTS}/examples/choose-meals.invalid.json`;
const CONNECT = "05-connect/connect.json";

function emptyFile(file, ddd) {
  fs.writeFileSync(`${ddd}/${file}`, "");
}

function removeFile(file, ddd) {
  fs.rmSync(`${ddd}/${file}`);
}

function conditionalWithoutNegative(ddd) {
  const schema = readJson(ddd, SCHEMA);
  schema.if = { properties: { week: { const: "2026-W36" } } };
  schema.then = { required: ["recipeIds"] };
  writeJson(ddd, SCHEMA, schema);
  removeFile(NEGATIVE, ddd);
}

function wrongExampleType(ddd) {
  const example = readJson(ddd, EXAMPLE);
  example.week = 36;
  writeJson(ddd, EXAMPLE, example);
}

function nonObjectSchema(ddd) {
  writeJson(ddd, SCHEMA, []);
}

test("check reports malformed contracts JSON as a gate failure", (t) => {
  const ddd = workspace(t);
  emptyFile(DOC, ddd);
  const result = run("check", ddd, "--json");
  const error = `invalid JSON in ${ddd}/${DOC}: Unexpected end of JSON input`;
  const expected = expectedCheck([error], [], { count: 0, messages: 0 });
  assert.equal(result.stderr, "");
  assert.deepEqual({ status: result.status, report: JSON.parse(result.stdout) }, expected);
});

test("check reports malformed connect JSON as a workspace error", (t) => {
  const ddd = workspace(t);
  emptyFile(CONNECT, ddd);
  assert.deepEqual(run("check", ddd), {
    status: 2, stdout: "", stderr: `error: invalid JSON in ${ddd}/${CONNECT}: Unexpected end of JSON input\n`,
  });
});

test("check reports missing generated markdown", (t) => {
  assert.deepEqual(check(t, removeFile.bind(undefined, MARKDOWN)), expectedCheck([
    "10-contracts/contracts.md missing — run ddd contracts render (never hand-write it)",
  ]));
});

test("check reports a missing generated marker", (t) => {
  assert.deepEqual(check(t, emptyFile.bind(undefined, MARKDOWN)), expectedCheck([
    "contracts.md has no generated marker — hand-written? run ddd contracts render",
  ]));
});

test("check rejects malformed example JSON", (t) => {
  assert.deepEqual(check(t, emptyFile.bind(undefined, EXAMPLE)), expectedCheck([
    "[choose-meals] example ddd/10-contracts/examples/choose-meals.json is not valid JSON: Unexpected end of JSON input",
  ]));
});

test("check rejects an example with the wrong type", (t) => {
  assert.deepEqual(check(t, wrongExampleType), expectedCheck([
    "[choose-meals] example does not validate against its schema: example.week: expected string, got int",
  ]));
});

test("check reports a missing primary example", (t) => {
  assert.deepEqual(check(t, removeFile.bind(undefined, EXAMPLE)), expectedCheck([
    "[choose-meals] example file 'ddd/10-contracts/examples/choose-meals.json' not found",
  ]));
});

test("check rejects malformed schema JSON", (t) => {
  assert.deepEqual(check(t, emptyFile.bind(undefined, SCHEMA)), expectedCheck([
    "[choose-meals] schema ddd/10-contracts/schemas/choose-meals.schema.json is not valid JSON: Unexpected end of JSON input",
  ]));
});

test("check rejects a schema with a non-object root", (t) => {
  assert.deepEqual(check(t, nonObjectSchema), expectedCheck([
    "[choose-meals] schema ddd/10-contracts/schemas/choose-meals.schema.json is not an object",
  ]));
});

test("check rejects malformed negative example JSON", (t) => {
  assert.deepEqual(check(t, emptyFile.bind(undefined, NEGATIVE)), expectedCheck([
    "[choose-meals] negative examples examples/choose-meals.invalid.json are not valid JSON: Unexpected end of JSON input",
  ]));
});

test("check warns about a conditional schema with no negative example", (t) => {
  assert.deepEqual(check(t, conditionalWithoutNegative), expectedCheck([], [
    "[choose-meals] schema encodes a conditional rule but has no examples/choose-meals.invalid.json — " +
    "add a payload the rule must reject, so a later edit cannot quietly loosen it",
  ]));
});

test("check reports a companion schema with no example", (t) => {
  const companion = `${CONTRACTS}/examples/choose-meals.response.json`;
  assert.deepEqual(check(t, removeFile.bind(undefined, companion)), expectedCheck([
    "[choose-meals] schemas/choose-meals.response.schema.json has no examples/choose-meals.response.json to validate it",
  ]));
});
