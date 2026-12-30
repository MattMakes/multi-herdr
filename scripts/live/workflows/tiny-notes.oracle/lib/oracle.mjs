import { join } from "node:path";
import { check, finish } from "../../green-web-app.oracle/lib/report.mjs";
import { withProgram } from "./program.mjs";
import { copyProduct, failingOldTests } from "./suite.mjs";

const [project, work] = process.argv.slice(2);
const seed = join(work, "seed");
const product = copyProduct(project, join(work, "product"));

export const folders = { project, work, seed, product };

export async function checkAll(finds) {
  await Array.fromAsync(Object.entries(finds), checkOne);
  finish();
}

function checkOne([name, find]) {
  return check(name, find);
}

export function onProgram(find, start) {
  return withProgram.bind(undefined, find, product, work, start);
}

export const oldTests = failingOldTests.bind(undefined, folders);
