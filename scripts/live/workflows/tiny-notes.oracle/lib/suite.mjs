import { cpSync, readdirSync, rmSync } from "node:fs";
import { basename, join } from "node:path";
import { fileURLToPath } from "node:url";
import { runBounded } from "../../green-web-app.oracle/lib/bounded.mjs";

const REPORTER = fileURLToPath(new URL("./reporter.mjs", import.meta.url));
const LIMIT_S = 120;
const OLD_TESTS = "test/notes.test.mjs";
const OLD_TEST_COUNT = 6;
const NOT_PRODUCT = new Set([".git", ".worktrees", "node_modules"]);

export async function failingOldTests({ project, seed, work }) {
  const folder = copyProduct(project, join(work, "old-tests"));
  cpSync(join(seed, OLD_TESTS), join(folder, OLD_TESTS));
  const passed = runTests(folder, [OLD_TESTS]).filter(hasPassed).map(nameOf);
  rmSync(folder, { recursive: true });
  return passed.length === OLD_TEST_COUNT ? "" : `${passed.length} of ${OLD_TEST_COUNT} old tests pass: ${passed.join("; ")}`;
}

export function copyProduct(from, to) {
  cpSync(from, to, { recursive: true, filter: isProductFile });
  return to;
}

export function testFiles(folder) {
  return readdirSync(folder, { recursive: true }).filter(isTestFile);
}

export function runTests(folder, files) {
  const { NODE_TEST_CONTEXT, ...env } = process.env;
  const command = [process.execPath, "--test", `--test-reporter=${REPORTER}`, ...files];
  const { stdout } = runBounded(LIMIT_S, command, { cwd: folder, env });
  return JSON.parse(`[${stdout.trim().split("\n").join()}]`);
}

export function hasPassed(result) {
  return result.passed;
}

export function nameOf(result) {
  return result.name;
}

function isProductFile(path) {
  return !NOT_PRODUCT.has(basename(path));
}

function isTestFile(path) {
  return /\.test\.m?js$/.test(path);
}
