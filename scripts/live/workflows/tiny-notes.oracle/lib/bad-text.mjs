import assert from "node:assert/strict";
import { withProgram } from "./program.mjs";

const BAD_TEXTS = [{ toString: null, valueOf: null }, 5];
const [project, work] = process.argv.slice(2);

await withProgram(refusesBadTexts, project, work);

async function refusesBadTexts(program) {
  for (const bad of BAD_TEXTS) await refuses(program, bad);
  assert.deepEqual(await program.notes(), []);
}

async function refuses(program, bad) {
  const { status } = await program.addNote(bad);
  assert.equal(status, 400, `the text ${JSON.stringify(bad)} gives ${status}`);
}
