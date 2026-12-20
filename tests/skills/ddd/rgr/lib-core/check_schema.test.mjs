import assert from "node:assert/strict";
import { test } from "node:test";
import { checkSchema } from "../../../../../skills/ddd-orchestrate/scripts/lib/jsonschema.mjs";

const OBJ = { type: "object" };

const CASES = [
  ["a false schema allows nothing", 5, false, ["$: schema is `false` — nothing is allowed here"]],
  ["a schema that is not an object is ignored", 5, [1], []],
  ["a type mismatch stops the other checks", "x", { type: "integer", enum: [1] }, ["$: expected integer, got str"]],
  ["a type list prints as a Python list", 1.5, { type: ["string", "null"] }, ["$: expected ['string', 'null'], got float"]],
  ["an empty type list checks nothing", "x", { type: [], minLength: 2 }, ["$: 1 character(s), minLength is 2"]],
  ["undefined is named NoneType", undefined, { type: "integer" }, ["$: expected integer, got NoneType"]],
  ["enum compares numbers with booleans the Python way", true, { enum: [1] }, []],
  ["a value outside the enum is reported", "c", { enum: ["a", "b"] }, ["$: 'c' not in ['a', 'b']"]],
  ["an enum that is an object matches its keys", "a", { enum: { a: 1 } }, []],
  ["a const mismatch is reported", { a: 1 }, { const: { a: 2 } }, ["$: {'a': 1} is not the required const {'a': 2}"]],
  ["allOf reports each failing subschema", 5, { allOf: [{ minimum: 6 }, { maximum: 4 }] }, ["$: 5 is below minimum 6", "$: 5 is above maximum 4"]],
  ["anyOf reports when no alternative matches", 5, { anyOf: [{ type: "string" }, { minimum: 9 }] }, ["$: matches none of the 2 anyOf alternatives"]],
  ["anyOf passes when 1 alternative matches", 5, { anyOf: [{ type: "string" }, { minimum: 1 }] }, []],
  ["oneOf reports 2 matches", 5, { oneOf: [{ minimum: 1 }, { maximum: 9 }] }, ["$: matches 2 of the 2 oneOf alternatives (exactly one must match)"]],
  ["oneOf reports 0 matches", 5, { oneOf: [{ minimum: 9 }] }, ["$: matches 0 of the 1 oneOf alternatives (exactly one must match)"]],
  ["oneOf passes with exactly 1 match", 5, { oneOf: [{ minimum: 9 }, { maximum: 9 }] }, []],
  ["not reports a match", 5, { not: { type: "integer" } }, ["$: matches the `not` subschema, which forbids it"]],
  ["if applies then when it matches", 5, { if: { minimum: 1 }, then: { maximum: 2 }, else: { maximum: 9 } }, ["$: 5 is above maximum 2"]],
  ["if applies else when it does not match", 5, { if: { minimum: 9 }, then: { maximum: 9 }, else: { maximum: 2 } }, ["$: 5 is above maximum 2"]],
  ["if without the branch checks nothing", 5, { if: { minimum: 9 }, then: { maximum: 2 } }, []],
  ["a missing required key is reported", {}, { ...OBJ, required: ["a", "b"] }, ["$: missing required key 'a'", "$: missing required key 'b'"]],
  ["dependentRequired reports a missing partner", { a: 1 }, { dependentRequired: { a: ["b"], c: ["d"] } }, ["$: 'a' is present, so 'b' is required too"]],
  ["dependentSchemas applies when the key is present", { a: 1 }, { dependentSchemas: { a: { required: ["z"] }, b: { required: ["y"] } } }, ["$: missing required key 'z'"]],
  ["minProperties is reported", { a: 1 }, { minProperties: 2 }, ["$: has 1 propertie(s), minProperties is 2"]],
  ["maxProperties is reported", { a: 1, b: 2 }, { maxProperties: 1 }, ["$: has 2 propertie(s), maxProperties is 1"]],
  ["properties check present keys with a dotted path", { a: "x" }, { properties: { a: { type: "integer" }, b: { type: "integer" } } }, ["$.a: expected integer, got str"]],
  ["patternProperties check every matching key", { x1: "a", y: "b" }, { patternProperties: { "^x": { type: "integer" } } }, ["$.x1: expected integer, got str"]],
  ["an invalid patternProperties regex is reported", { a: 1 }, { patternProperties: { "(": {} } }, ["$: patternProperties key '(' is not a valid regex"]],
  ["propertyNames check each key", { ab: 1 }, { propertyNames: { maxLength: 1 } }, ["$.<key ab>: 2 character(s), maxLength is 1"]],
  ["additionalProperties false reports keys outside properties and patterns", { a: 1, x2: 2, c: 3 }, { properties: { a: {} }, patternProperties: { "^x": {} }, additionalProperties: false }, ["$.c: additional property not allowed"]],
  ["additionalProperties as a schema checks the other keys", { a: 1, c: "s" }, { properties: { a: {} }, additionalProperties: { type: "integer" } }, ["$.c: expected integer, got str"]],
  ["additionalProperties ignores an invalid pattern", { c: 1 }, { patternProperties: { "(": {} }, additionalProperties: false }, ["$: patternProperties key '(' is not a valid regex", "$.c: additional property not allowed"]],
  ["object keywords are skipped for an array", [1], { required: ["a"], minProperties: 3 }, []],
  ["prefixItems check items by position", ["a", 1], { prefixItems: [{ type: "string" }, { type: "string" }, { type: "string" }] }, ["$[1]: expected string, got int"]],
  ["items check the items after prefixItems", ["a", "b", 3], { prefixItems: [{}], items: { type: "string" } }, ["$[2]: expected string, got int"]],
  ["items false reports the extra items", [1, 2, 3], { prefixItems: [{}], items: false }, ["$: 2 extra item(s) but items is `false`"]],
  ["items false allows the prefix items", [1], { prefixItems: [{}], items: false }, []],
  ["an items list is not applied to the items", [1, "a"], { items: [{ type: "string" }] }, []],
  ["minItems is reported", [], { minItems: 1 }, ["$: has 0 item(s), minItems is 1"]],
  ["maxItems is reported", [1, 2], { maxItems: 1 }, ["$: has 2 item(s), maxItems is 1"]],
  ["uniqueItems reports the first repeat once", [{ b: 1, a: 2 }, { a: 2, b: 1 }, 1, 1], { uniqueItems: true }, ['$: uniqueItems, but {"a": 2, "b": 1} appears more than once']],
  ["contains needs 1 match by default", [1, 2], { contains: { type: "string" } }, ["$: 0 item(s) match `contains`, minContains is 1"]],
  ["maxContains is reported", ["a", "b"], { contains: { type: "string" }, maxContains: 1 }, ["$: 2 item(s) match `contains`, maxContains is 1"]],
  ["minContains 0 allows no match", [1], { contains: { type: "string" }, minContains: 0 }, []],
  ["minLength counts code points", "😀", { minLength: 2 }, ["$: 1 character(s), minLength is 2"]],
  ["maxLength is reported", "abc", { maxLength: 2 }, ["$: 3 character(s), maxLength is 2"]],
  ["a pattern mismatch is reported", "abc", { pattern: "^z" }, ["$: 'abc' does not match pattern '^z'"]],
  ["an invalid pattern is reported", "abc", { pattern: "(" }, ["$: pattern '(' is not a valid regex"]],
  ["a pattern is searched, not anchored", "xabc", { pattern: "ab" }, []],
  ["exclusive bounds are reported", 5, { exclusiveMinimum: 5, exclusiveMaximum: 5 }, ["$: 5 is not above exclusiveMinimum 5", "$: 5 is not below exclusiveMaximum 5"]],
  ["inclusive bounds allow the bound", 5, { minimum: 5, maximum: 5 }, []],
  ["multipleOf is reported with Python floats", 7.5, { multipleOf: 2 }, ["$: 7.5 is not a multiple of 2"]],
  ["multipleOf 0 is ignored", 7, { multipleOf: 0 }, []],
  ["a local ref is followed", { a: "x" }, { properties: { a: { $ref: "#/$defs/n" } }, $defs: { n: { type: "integer" } } }, ["$.a: expected integer, got str"]],
  ["a ref inside a subschema resolves against the root", ["x"], { items: { $ref: "#/$defs/n" }, $defs: { n: { type: "integer" } } }, ["$[0]: expected integer, got str"]],
  ["a remote ref checks nothing", "x", { $ref: "other.json#/n" }, []],
];

for (const [name, value, schema, expected] of CASES) {
  test(`checkSchema: ${name}`, () => {
    const out = [];
    checkSchema(value, schema, "$", out);
    assert.deepEqual(out, expected);
  });
}
