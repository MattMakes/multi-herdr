import assert from "node:assert/strict";
import { withProgram } from "./program.mjs";

const BAD_TEXTS = [{ toString: null, valueOf: null }, 5];
const [project, work] = process.argv.slice(2);

await withProgram(refusesBadTexts, project, work);

async function refusesBadTexts(program) {
  await Array.fromAsync(BAD_TEXTS, refuses.bind(undefined, program));
  assert.deepEqual(await program.notes(), []);
}

async function refuses(program, bad) {
  const { status } = await program.addNote(bad);
  assert.equal(status, 400, `the text ${JSON.stringify(bad)} gives ${status}`);
}
