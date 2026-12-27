import { cpSync } from "node:fs";
import { basename, dirname, join } from "node:path";
import { copyProduct, runTests, testFiles } from "./suite.mjs";

const TEST_FOLDER = /^(test|tests|__tests__)$/;

export function noNewTestFailsOnTheSeed({ product, seed, work }) {
  const old = new Set(runTests(seed, testFiles(seed)).map(({ name }) => name));
  const files = testFiles(product);
  const passing = runTests(product, files).filter(({ name, passed }) => passed && !old.has(name));
  if (passing.length === 0) return "the project has no new test that passes";
  const mixed = seedWithTestsOf(product, files, seed, work);
  const failing = new Set(runTests(mixed, files).filter(({ asserted }) => asserted).map(({ name }) => name));
  if (passing.some(({ name }) => failing.has(name))) return "";
  return `no assertion of these new tests fails on the seed: ${passing.map(({ name }) => name).join("; ")}`;
}

function seedWithTestsOf(product, files, seed, work) {
  const mixed = copyProduct(seed, join(work, "seed-with-new-tests"));
  for (const path of files) {
    const from = TEST_FOLDER.test(basename(dirname(path))) ? dirname(path) : path;
    cpSync(join(product, from), join(mixed, from), { recursive: true });
  }
  return mixed;
}
