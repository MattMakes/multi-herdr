import { statSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { withProgram } from "./program.mjs";

const NOTES = Array.from({ length: 200 }, (_, index) => `Note ${index + 1}: call "Zoë" & <Ada>`);
const MOST_QUERIES = 5;
const LIMIT_MS = 100;
const ROUNDS = 10;
const PROBE = new URL("./query-probe.mjs", import.meta.url).href;

export async function tooManyQueries({ product, work }) {
  const log = join(work, "queries.log");
  writeFileSync(log, "");
  const env = { QUERY_LOG: log, NODE_OPTIONS: `--import=${PROBE}` };
  const found = await withProgram((program) => queriesOfList(program, log), product, work, { env });
  return found <= MOST_QUERIES ? "" : `the list of ${NOTES.length} notes needs ${found} queries`;
}

async function queriesOfList(program, log) {
  await program.add(...NOTES);
  const before = statSync(log).size;
  if (before === 0) throw new Error("the probe counts no query of the program");
  await program.notes();
  return statSync(log).size - before;
}

export async function tooSlow({ product, work }) {
  const best = await withProgram(fastestList, product, work);
  return best < LIMIT_MS ? "" : `the fastest of ${ROUNDS} lists needs ${Math.round(best)} ms`;
}

async function fastestList(program) {
  await program.add(...NOTES);
  let best = Infinity;
  for (let round = 0; round < ROUNDS; round += 1) {
    const start = performance.now();
    await program.notes();
    best = Math.min(best, performance.now() - start);
  }
  return best;
}

export async function otherBody({ product, seed, work }) {
  const [wanted, found] = await Promise.all([seed, product].map((folder) => withProgram(listsOverTime, folder, work)));
  return wanted === found ? "" : "the body of the list is not equal to the seed";
}

async function listsOverTime(program) {
  await program.add(...NOTES);
  const full = await program.send("GET", "/api/notes");
  await program.call("DELETE", "/api/notes/7");
  const shorter = await program.send("GET", "/api/notes");
  return full.text + shorter.text;
}
