import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { runBounded } from "../green-web-app.oracle/lib/bounded.mjs";
import { check, finish } from "../green-web-app.oracle/lib/report.mjs";

const LIMIT_S = 60;
const [design, ddd] = process.argv.slice(2);

function textOf(path) {
  return readFile(join(design, path), "utf8");
}

function faultOfCommand(...args) {
  const { status, stdout, stderr } = runBounded(LIMIT_S, ["node", ddd, ...args, design]);
  const lines = `${stdout}\n${stderr}`.split("\n");
  const fault = lines.find((line) => /^\s+\[/.test(line)) ?? lines.find((line) => /error/i.test(line));
  return status === 0 ? "" : `ddd ${args.join(" ")} exits ${status}: ${fault?.trim()}`;
}

function idOf({ id }) {
  return id;
}

async function findContexts() {
  const { bounded_contexts: contexts } = JSON.parse(await textOf("03-decompose/decompose.json"));
  const names = contexts.map(idOf);
  return names.length === 2 ? "" : `${names.length} contexts: ${names.join(", ")}`;
}

async function findDecisionList() {
  const text = await textOf("decisions/README.md");
  return text.trim() ? "" : "ddd/decisions/README.md is empty";
}

async function findVerdict() {
  const last = (await textOf("07-balance/balance-final.md")).trimEnd().split("\n").at(-1);
  return last === "Verdict: accept" ? "" : `the last line of balance-final.md is '${last}'`;
}

await check("validator", async () => faultOfCommand("validate"));
await check("balance-final", async () => faultOfCommand("balance", "final"));
await check("two-contexts", findContexts);
await check("decision-list", findDecisionList);
await check("verdict", findVerdict);
finish();
