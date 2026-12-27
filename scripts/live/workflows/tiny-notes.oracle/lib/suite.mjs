import { spawnSync } from "node:child_process";
import { cpSync, readdirSync, rmSync } from "node:fs";
import { basename, join } from "node:path";
import { fileURLToPath } from "node:url";

const REPORTER = fileURLToPath(new URL("./reporter.mjs", import.meta.url));
const LIMIT_MS = 120_000;
const OLD_TESTS = "test/notes.test.mjs";
const OLD_TEST_COUNT = 6;
const NOT_PRODUCT = new Set([".git", ".worktrees", "node_modules"]);

export function copyProduct(from, to) {
  cpSync(from, to, { recursive: true, filter: (path) => !NOT_PRODUCT.has(basename(path)) });
  return to;
}

export function runTests(folder, files) {
  const { NODE_TEST_CONTEXT, ...env } = process.env;
  const { stdout } = spawnSync(process.execPath, ["--test", `--test-reporter=${REPORTER}`, ...files], {
    cwd: folder,
    env,
    encoding: "utf8",
    timeout: LIMIT_MS,
  });
  return stdout.split("\n").filter(Boolean).map((line) => JSON.parse(line));
}

export function testFiles(folder) {
  return readdirSync(folder, { recursive: true }).filter((path) => /\.test\.m?js$/.test(path));
}

export function oldTestsFail(project, seed, work) {
  const folder = copyProduct(project, join(work, "old-tests"));
  cpSync(join(seed, OLD_TESTS), join(folder, OLD_TESTS));
  const results = runTests(folder, [OLD_TESTS]);
  rmSync(folder, { recursive: true });
  const failed = results.filter(({ passed }) => !passed).map(({ name }) => name);
  if (failed.length) return `these old tests fail: ${failed.join("; ")}`;
  return results.length === OLD_TEST_COUNT ? "" : `${results.length} of ${OLD_TEST_COUNT} old tests ran`;
}
