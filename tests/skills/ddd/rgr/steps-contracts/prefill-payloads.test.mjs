import assert from "node:assert/strict";
import fs from "node:fs";
import { test } from "node:test";
import { CONTRACTS, readJson, run, workspace, writeJson } from "./fixture.mjs";

const CONNECT = "05-connect/connect.json";
const SCHEMA = `${CONTRACTS}/schemas/choose-meals.schema.json`;

function isChooseMeals(message) {
  return message.id === "choose-meals";
}

function draftChooseMeals(t, kind) {
  const ddd = workspace(t);
  const connect = readJson(ddd, CONNECT);
  const message = connect.messages.find(isChooseMeals);
  message.kind = kind;
  message.payload = ["subscriptionId"];
  message.response_payload = ["week"];
  writeJson(ddd, CONNECT, connect);
  fs.rmSync(`${ddd}/${CONTRACTS}`, { recursive: true });
  assert.equal(run("prefill", ddd).status, 0);
  return ddd;
}

test("prefill separates a query response and its request example", (t) => {
  const ddd = draftChooseMeals(t, "query");
  assert.deepEqual(readJson(ddd, `${CONTRACTS}/examples/choose-meals.json`), { week: "TODO" });
  assert.deepEqual(readJson(ddd, `${CONTRACTS}/examples/choose-meals.request.json`), { subscriptionId: "TODO" });
});

test("prefill writes the response companion for a command", (t) => {
  const ddd = draftChooseMeals(t, "command");
  assert.deepEqual(readJson(ddd, `${CONTRACTS}/examples/choose-meals.response.json`), { week: "TODO" });
});

test("prefill preserves an existing malformed schema", (t) => {
  const ddd = workspace(t);
  const schema = `${ddd}/${SCHEMA}`;
  fs.writeFileSync(schema, "");
  assert.equal(run("prefill", ddd).status, 0);
  assert.equal(fs.readFileSync(schema, "utf8"), "");
});
