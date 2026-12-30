import { statSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { withProgram } from "./program.mjs";

const NOTES = Array.from({ length: 200 }, textOfNote);
const MOST_QUERIES = 5;
const LIMIT_MS = 100;
const ROUNDS = 10;
const PROBE = new URL("./query-probe.mjs", import.meta.url).href;

export async function tooManyQueries({ product, work }) {
  const log = join(work, "queries.log");
  writeFileSync(log, "");
  const env = { QUERY_LOG: log, NODE_OPTIONS: `--import=${PROBE}` };
  const { before, found } = await withProgram(queriesOfList.bind(undefined, log), product, work, { env });
  const isRight = before > 0 && found <= MOST_QUERIES;
  return isRight ? "" : `the list of ${NOTES.length} notes needs ${found} queries, after ${before} other queries`;
}

export async function tooSlow({ product, work }) {
  const best = await withProgram(fastestList, product, work);
  return best < LIMIT_MS ? "" : `the fastest of ${ROUNDS} lists needs ${Math.round(best)} ms`;
}

export async function otherBody({ product, seed, work }) {
  const wanted = await withProgram(listsOverTime, seed, work);
  const found = await withProgram(listsOverTime, product, work);
  return wanted === found ? "" : "the body of the list is not equal to the seed";
}

async function queriesOfList(log, program) {
  await program.addNotes(NOTES);
  const before = statSync(log).size;
  await program.notes();
  return { before, found: statSync(log).size - before };
}

async function fastestList(program) {
  await program.addNotes(NOTES);
  const times = await Array.fromAsync({ length: ROUNDS }, timeOfList.bind(undefined, program));
  return Math.min(...times);
}

async function timeOfList(program) {
  const start = performance.now();
  await program.notes();
  return performance.now() - start;
}

async function listsOverTime(program) {
  await program.addNotes(NOTES);
  const full = await program.send("GET", "/api/notes");
  await program.call("DELETE", "/api/notes/7");
  const shorter = await program.send("GET", "/api/notes");
  return full.text + shorter.text;
}

function textOfNote(_, index) {
  return `Note ${index + 1}: call "Zoë" & <Ada>`;
}
