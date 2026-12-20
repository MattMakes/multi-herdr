import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { test } from "node:test";
import { inDir, setField, workspace } from "./fixture.mjs";
import { report, runLint, understandJson, workspaceWith } from "./understand.mjs";

const USAGE = "usage: ddd understand lint [<ddd-dir>] [--json]";
const HELP = `${USAGE}\n\n  <ddd-dir>   workspace folder (default ./ddd); understand.json is read from\n              <ddd-dir>/01-understand/\n  --json      machine-readable report\n`;
const LIFECYCLE_WARN = "  [warn]  system.lifecycle missing — record greenfield | brownfield | rewrite";
const STEP_ERROR = "step is 'discover', expected 'understand'";

const toDiscover = setField("step", "discover");

function textSummary(run) {
  const lines = run.out.trimEnd().split("\n");
  return [run.code, lines.length, lines[0], lines[1], ...lines.slice(-2)];
}

function workspaceWithBadJson() {
  const ddd = workspace();
  fs.writeFileSync(understandJson(ddd), "{");
  return ddd;
}

function workspaceWithoutJson() {
  const ddd = workspace();
  fs.rmSync(understandJson(ddd));
  return ddd;
}

test("understand lint prints the text report of a clean workspace", async () => {
  const ddd = workspace();
  const expected = [0, 21, `lint: ${understandJson(ddd)}`, LIFECYCLE_WARN, "0 error(s), 14 warning(s)", "RESULT: OK"];
  assert.deepEqual(textSummary(await runLint(ddd)), expected);
});

test("understand lint prints each info line with its marker", async () => {
  const run = await runLint(workspace());
  assert.equal(run.out.split("\n")[16], "  (info)  alternative alt-supermarket-shop (manual-process) used by subscriber competes with cap-menu-planning");
});

test("understand lint prints errors first and exits 1 with RESULT FAIL", async () => {
  const ddd = workspaceWith(toDiscover);
  const expected = [1, 22, `lint: ${understandJson(ddd)}`, `  [error] ${STEP_ERROR}`, "1 error(s), 14 warning(s)", "RESULT: FAIL"];
  assert.deepEqual(textSummary(await runLint(ddd)), expected);
});

test("understand lint --json reports ok and the message lists of a clean workspace", async () => {
  const rep = await report(workspace());
  assert.deepEqual([rep.code, rep.ok, rep.errors, rep.warnings.length, rep.info.length], [0, true, [], 14, 4]);
});

test("understand lint --json exits 1 with ok false on an error", async () => {
  const rep = await report(workspaceWith(toDiscover));
  assert.deepEqual([rep.code, rep.ok, rep.errors], [1, false, [STEP_ERROR]]);
});

test("understand lint --json writes 2-space indented JSON", async () => {
  const run = await runLint(workspace(), "--json");
  assert.equal(run.out.slice(0, 16), '{\n  "ok": true,\n');
});

test("understand lint exits 2 when understand.json is missing", async () => {
  const ddd = workspaceWithoutJson();
  assert.deepEqual(await runLint(ddd), { code: 2, out: "", err: `error: ${understandJson(ddd)} not found\n` });
});

test("understand lint exits 2 when understand.json is not JSON", async () => {
  const ddd = workspaceWithBadJson();
  const run = await runLint(ddd);
  assert.deepEqual([run.code, run.out, run.err.startsWith(`error: ${understandJson(ddd)} invalid JSON: `)], [2, "", true]);
});

test("understand lint prints its help and exits 0", async () => {
  assert.deepEqual(await runLint("--help"), { code: 0, out: HELP, err: "" });
});

test("understand lint accepts -h for help", async () => {
  assert.deepEqual(await runLint("x", "-h"), { code: 0, out: HELP, err: "" });
});

test("understand lint rejects an unknown option with exit 2", async () => {
  const err = `${USAGE}\nddd understand lint: error: unrecognized arguments: --jsonx\n`;
  assert.deepEqual(await runLint("--jsonx"), { code: 2, out: "", err });
});

test("understand lint rejects a second folder with exit 2", async () => {
  const err = `${USAGE}\nddd understand lint: error: unrecognized arguments: extra\n`;
  assert.deepEqual(await runLint("ddd", "extra"), { code: 2, out: "", err });
});

test("understand lint accepts --j as a prefix of --json", async () => {
  const run = await runLint(workspace(), "--j");
  assert.equal(run.out[0], "{");
});

test("understand lint rejects the short option -j", async () => {
  const err = `${USAGE}\nddd understand lint: error: unrecognized arguments: -j\n`;
  assert.deepEqual(await runLint("-j"), { code: 2, out: "", err });
});

test("understand lint reads an argument after -- as the folder", async () => {
  const missing = path.resolve("--json", "01-understand", "understand.json");
  assert.deepEqual(await runLint("--", "--json"), { code: 2, out: "", err: `error: ${missing} not found\n` });
});

test("understand lint reads ./ddd when no folder is given", async () => {
  const ddd = workspace();
  const run = await inDir(path.dirname(ddd), runLint);
  assert.deepEqual([run.code, run.out.split("\n")[0]], [0, `lint: ${understandJson(fs.realpathSync(ddd))}`]);
});
