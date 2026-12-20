import assert from "node:assert/strict";
import fs from "node:fs";
import { test } from "node:test";
import { CONTRACTS, readJson, run, workspace, writeJson } from "./fixture.mjs";

const CONTRACT_FILE = `${CONTRACTS}/contracts.json`;
const MARKDOWN = `${CONTRACTS}/contracts.md`;
const CONNECT = "05-connect/connect.json";
const SCHEMA = `${CONTRACTS}/schemas/choose-meals.schema.json`;

function snapshot(name) {
  return fs.readFileSync(new URL(name, import.meta.url), "utf8");
}

function read(ddd, file) {
  return fs.readFileSync(`${ddd}/${file}`, "utf8");
}

function assertCliError(result, stderr) {
  assert.deepEqual(result, { status: 2, stdout: "", stderr: stderr + "\n" });
}

function isChooseMeals(message) {
  return message.id === "choose-meals";
}

function addPayloadField(ddd) {
  const connect = readJson(ddd, CONNECT);
  connect.messages.find(isChooseMeals).payload.push("newField: string");
  writeJson(ddd, CONNECT, connect);
}

test("prefill drafts the exact fresh mealkit contracts", (t) => {
  const ddd = workspace(t);
  fs.rmSync(`${ddd}/${CONTRACTS}`, { recursive: true });
  assert.deepEqual(run("prefill", ddd, "--mode", "interactive", "--depth", "deep"), {
    status: 0, stdout: snapshot("prefill.stdout.txt").replace("<ddd>", ddd), stderr: "",
  });
  assert.equal(read(ddd, CONTRACT_FILE), snapshot("prefill.contracts.json"));
});

test("prefill preserves a filled example", (t) => {
  const ddd = workspace(t);
  const file = `${CONTRACTS}/examples/choose-meals.json`;
  const before = read(ddd, file);
  assert.equal(run("prefill", ddd).status, 0);
  assert.equal(read(ddd, file), before);
});

test("prefill adds a schema property without changing authored fields", (t) => {
  const ddd = workspace(t);
  const before = readJson(ddd, SCHEMA);
  addPayloadField(ddd);
  assert.equal(run("prefill", ddd).status, 0);
  before.properties.newField = { description: "TODO — connect payload notation: newField: string" };
  assert.deepEqual(readJson(ddd, SCHEMA), before);
});

test("prefill skips schema updates when refresh is disabled", (t) => {
  const ddd = workspace(t);
  const before = read(ddd, SCHEMA);
  addPayloadField(ddd);
  assert.equal(run("prefill", ddd, "--no-schema-refresh").status, 0);
  assert.equal(read(ddd, SCHEMA), before);
});

test("prefill requires define", (t) => {
  const ddd = workspace(t);
  fs.rmSync(`${ddd}/08-define/define.json`);
  assertCliError(run("prefill", ddd), "error: missing required input(s): 08-define/define.json — run ddd-define first");
});

test("prefill refuses to overwrite malformed contracts JSON", (t) => {
  const ddd = workspace(t);
  fs.writeFileSync(`${ddd}/${CONTRACT_FILE}`, "");
  assertCliError(run("prefill", ddd), `error: invalid JSON in ${ddd}/${CONTRACT_FILE}: Unexpected end of JSON input`);
  assert.equal(read(ddd, CONTRACT_FILE), "");
});

test("render reproduces the mealkit markdown byte for byte", (t) => {
  const ddd = workspace(t);
  const before = read(ddd, MARKDOWN);
  assert.deepEqual(run("render", ddd), {
    status: 0, stdout: `render: wrote ${ddd}/${MARKDOWN} — 3 contract(s) across 3 context section(s), 1 in-process call(s) listed\n`, stderr: "",
  });
  assert.equal(read(ddd, MARKDOWN), before);
});

test("render requires contracts JSON", (t) => {
  const ddd = workspace(t);
  fs.rmSync(`${ddd}/${CONTRACT_FILE}`);
  assertCliError(run("render", ddd), `error: ${ddd}/${CONTRACT_FILE} not found — run ddd contracts prefill first`);
});

test("render reports malformed contracts JSON", (t) => {
  const ddd = workspace(t);
  fs.writeFileSync(`${ddd}/${CONTRACT_FILE}`, "");
  assertCliError(run("render", ddd), `error: invalid JSON in ${ddd}/${CONTRACT_FILE}: Unexpected end of JSON input`);
});

test("render puts entries with unknown producers and domains under unplaced contracts", (t) => {
  const ddd = workspace(t);
  writeJson(ddd, CONTRACT_FILE, { entries: [{ id: "ghost", domain: "unknown", name: "Ghost" }] });
  assert.equal(run("render", ddd).status, 0);
  assert.equal(read(ddd, MARKDOWN).split("\n").find((line) => line.startsWith("## ")), "## Unplaced contracts");
});

test("render help prints usage without opening the workspace", () => {
  assert.deepEqual(run("render", "/missing-contracts-workspace", "--help"), {
    status: 0, stdout: "usage: ddd contracts render [ddd_dir]\n", stderr: "",
  });
});

test("render rejects an unknown option with usage and the error on stderr", () => {
  assertCliError(run("render", "/missing-contracts-workspace", "--bad"),
    "usage: ddd contracts render [ddd_dir]\nddd contracts render: error: unrecognized arguments: --bad");
});
