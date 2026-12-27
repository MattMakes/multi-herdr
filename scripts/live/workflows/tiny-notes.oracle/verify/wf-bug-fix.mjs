import { noNewTestFailsOnTheSeed } from "../lib/new-tests.mjs";
import { oracle } from "../lib/oracle.mjs";
import { withProgram } from "../lib/program.mjs";

const { check, product, work } = oracle;

function counterAfter(ids, wanted) {
  return withProgram(async (program) => {
    await program.add("Buy milk", "Call Ada", "Water the plants");
    for (const id of ids) await program.call("DELETE", `/api/notes/${id}`);
    const found = await program.count();
    return found === wanted ? "" : `the counter is ${found}, not ${wanted}`;
  }, product, work);
}

await check("counter-after-1-delete", () => counterAfter([2], 2));
await check("counter-after-2-deletes", () => counterAfter([1, 3], 1));
await check("counter-after-unknown-delete", () => counterAfter([99], 3));
await check("new-test", async () => noNewTestFailsOnTheSeed(oracle));
oracle.finish();
