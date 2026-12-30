import { noNewTestFailsOnTheSeed } from "../lib/new-tests.mjs";
import { checkAll, folders, onProgram } from "../lib/oracle.mjs";

const NOTES = ["Buy milk", "Call Ada", "Water the plants"];

function removeNote(program, id) {
  return program.call("DELETE", `/api/notes/${id}`);
}

async function wrongCounter(ids, wanted, program) {
  await program.addNotes(NOTES);
  await Array.fromAsync(ids, removeNote.bind(undefined, program));
  const found = await program.count();
  return found === wanted ? "" : `the counter is ${found}, not ${wanted}`;
}

function counterAfter(ids, wanted) {
  return onProgram(wrongCounter.bind(undefined, ids, wanted));
}

await checkAll({
  "counter-after-1-delete": counterAfter([2], 2),
  "counter-after-2-deletes": counterAfter([1, 3], 1),
  "counter-after-unknown-delete": counterAfter([99], 3),
  "new-test": noNewTestFailsOnTheSeed.bind(undefined, folders),
});
