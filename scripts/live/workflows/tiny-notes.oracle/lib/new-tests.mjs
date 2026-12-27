import { cpSync } from "node:fs";
import { basename, dirname, join } from "node:path";
import { copyProduct, hasPassed, nameOf, runTests, testFiles } from "./suite.mjs";

const TEST_FOLDER = /^(test|tests|__tests__)$/;

export async function noNewTestFailsOnTheSeed({ product, seed, work }) {
  const files = testFiles(product);
  const passing = namesOf(runTests(product, files).filter(hasPassed));
  const added = passing.difference(namesOf(runTests(seed, testFiles(seed))));
  const mixed = copyProduct(seed, join(work, "seed-with-new-tests"));
  copyTests(product, mixed, files);
  const failing = namesOf(runTests(mixed, files).filter(failsByAssertion));
  const names = [...added].join("; ") || "none";
  return added.isDisjointFrom(failing) ? `no assertion of the new tests fails on the seed, new tests: ${names}` : "";
}

function namesOf(results) {
  return new Set(results.map(nameOf));
}

function copyTests(from, to, files) {
  files.map(partWithHelpers).forEach(copyPart.bind(undefined, from, to));
}

function partWithHelpers(path) {
  return TEST_FOLDER.test(basename(dirname(path))) ? dirname(path) : path;
}

function copyPart(from, to, path) {
  cpSync(join(from, path), join(to, path), { recursive: true });
}

function failsByAssertion(result) {
  return result.asserted;
}
