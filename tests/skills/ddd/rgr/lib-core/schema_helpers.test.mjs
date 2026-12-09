import assert from "node:assert/strict";
import { test } from "node:test";
import { checkSchemaCore, hasConditional, loadSchema, pyEq, resolveRef, vocabProblems } from "../../../../../skills/ddd-orchestrate/scripts/lib/jsonschema.mjs";

function coreProblems(value, schema) {
  const out = [];
  checkSchemaCore(value, schema, "$", out);
  return out;
}

function vocab(schema) {
  const out = [];
  vocabProblems(schema, "$", out);
  return out;
}

const ROOT = { $defs: { a: { $ref: "#/$defs/b" }, b: { type: "string" }, list: [{ type: "integer" }], "x/y": { type: "null" } } };

function resolvedInRoot(ref) {
  return resolveRef(ref, ROOT);
}

test("checkSchemaCore reports a type mismatch and stops", () => {
  assert.deepEqual(coreProblems("x", { type: "object", required: ["a"] }), ["$: expected object, got str"]);
});

test("checkSchemaCore reports an enum miss", () => {
  assert.deepEqual(coreProblems(3, { enum: [1, 2] }), ["$: 3 not in [1, 2]"]);
});

test("checkSchemaCore checks required keys and nested properties", () => {
  const schema = { required: ["a", "b"], properties: { a: { properties: { c: { type: "integer" } } } } };
  assert.deepEqual(coreProblems({ a: { c: "x" } }, schema), ["$: missing required key 'b'", "$.a.c: expected integer, got str"]);
});

test("checkSchemaCore checks each array item", () => {
  assert.deepEqual(coreProblems([1, "x"], { items: { type: "integer" } }), ["$[1]: expected integer, got str"]);
});

test("checkSchemaCore ignores the keywords outside its core set", () => {
  assert.deepEqual(coreProblems("x", { minLength: 5, pattern: "^z", $ref: "#/no" }), []);
});

test("resolveRef follows a chain of local refs", () => {
  assert.deepEqual(resolveRef({ $ref: "#/$defs/a" }, ROOT), { type: "string" });
});

test("resolveRef reads an array index and an escaped key", () => {
  assert.deepEqual([resolveRef({ $ref: "#/$defs/list/0" }, ROOT), resolveRef({ $ref: "#/$defs/x~1y" }, ROOT)], [{ type: "integer" }, { type: "null" }]);
});

test("resolveRef reads a negative array index from the end", () => {
  assert.deepEqual(resolveRef({ $ref: "#/$defs/list/-1" }, ROOT), { type: "integer" });
});

test("resolveRef returns the ref itself when the target is missing", () => {
  const refs = [{ $ref: "#/$defs/none" }, { $ref: "#/$defs/list/1" }, { $ref: "#/$defs/list/x" }, { $ref: "other.json" }];
  assert.deepEqual(refs.map(resolvedInRoot), refs);
});

test("resolveRef stops after 20 hops of a cycle", () => {
  const root = { $defs: { a: { $ref: "#/$defs/b" }, b: { $ref: "#/$defs/a" } } };
  assert.deepEqual(resolveRef(root.$defs.a, root), { $ref: "#/$defs/b" });
});

test("vocabProblems reports an unknown keyword in a nested subschema", () => {
  const message = "$.properties.a: 'requred' is not a JSON Schema keyword, so no validator reads it and whatever it says is unenforced (use a keyword, or move it into `description`)";
  assert.deepEqual(vocab({ properties: { a: { requred: true } } }), [message]);
});

test("vocabProblems reports a remote ref inside a list keyword", () => {
  const message = "$.anyOf[1].$ref: 'x.json' is not a local reference (#/...) — this checker cannot follow it, so that subschema is never applied";
  assert.deepEqual(vocab({ anyOf: [{}, { $ref: "x.json" }] }), [message]);
});

test("hasConditional finds a conditional keyword in a nested subschema", () => {
  assert.deepEqual([hasConditional({ items: { properties: { a: { oneOf: [] } } } }), hasConditional({ properties: { a: { type: "string" } } })], [true, false]);
});

test("pyEq treats true as 1 and compares objects by value", () => {
  assert.deepEqual([pyEq(true, 1), pyEq({ a: [1] }, { a: [true] }), pyEq(null, undefined), pyEq("1", 1), pyEq([1], { 0: 1 })], [true, true, true, false, false]);
});

test("loadSchema reads a bundled step schema and returns null for an unknown one", () => {
  assert.deepEqual([loadSchema("manifest").title, loadSchema("nothing")], ["manifest.json", null]);
});
