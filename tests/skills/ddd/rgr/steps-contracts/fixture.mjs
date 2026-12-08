import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { BIN, MEALKIT_DDD } from "../../paths.mjs";

export const CONTRACTS = "10-contracts";

export function workspace(t) {
  const parent = fs.mkdtempSync(path.join(os.tmpdir(), "contracts-"));
  t.after(() => fs.rmSync(parent, { recursive: true, force: true }));
  const ddd = `${parent}/ddd`;
  fs.cpSync(MEALKIT_DDD, ddd, { recursive: true });
  return ddd;
}

export function readJson(ddd, file) {
  return JSON.parse(fs.readFileSync(`${ddd}/${file}`, "utf8"));
}

export function writeJson(ddd, file, value) {
  fs.writeFileSync(`${ddd}/${file}`, JSON.stringify(value));
}

export function run(verb, ddd, ...args) {
  const result = spawnSync(process.execPath,
    [BIN, "contracts", verb, ddd, ...args], { encoding: "utf8" });
  assert.ifError(result.error);
  return { status: result.status, stdout: result.stdout, stderr: result.stderr };
}

export function check(t, prepare, ...args) {
  const ddd = workspace(t);
  prepare(ddd);
  const { status, stdout, stderr } = run("check", ddd, "--json", ...args);
  assert.equal(stderr, "");
  return { status, report: JSON.parse(stdout) };
}

export function expectedCheck(errors = [], warnings = [], { strict = false, count = 3, messages = 3 } = {}) {
  const ok = errors.length === 0 && (!strict || warnings.length === 0);
  return { status: ok ? 0 : 1, report: { ok, entries: count, cross_party_messages: messages, errors, warnings } };
}
