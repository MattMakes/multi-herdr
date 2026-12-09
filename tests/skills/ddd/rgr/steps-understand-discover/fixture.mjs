import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { after } from "node:test";
import { MEALKIT_DDD } from "../../paths.mjs";

const ROOT = fs.mkdtempSync(path.join(os.tmpdir(), "rgr-understand-discover-"));

function removeRoot() {
  fs.rmSync(ROOT, { recursive: true, force: true });
}

after(removeRoot);

export function workspace() {
  const project = fs.mkdtempSync(path.join(ROOT, "ws-"));
  const ddd = path.join(project, "ddd");
  fs.cpSync(MEALKIT_DDD, ddd, { recursive: true });
  fs.writeFileSync(path.join(project, "README.md"), "# mealkit\n");
  return ddd;
}

export function editJson(file, change) {
  const doc = JSON.parse(fs.readFileSync(file, "utf8"));
  change(doc);
  fs.writeFileSync(file, JSON.stringify(doc, null, 2));
}

export const setField = (key, value) => (doc) => { doc[key] = value; };
export const dropField = (key) => (doc) => { delete doc[key]; };
export const pushTo = (key, value) => (doc) => { doc[key].push(value); };
export const inField = (key, change) => (doc) => { change(doc[key]); };
export const both = (first, second) => (doc) => { first(doc); second(doc); };
export const noChange = () => {};

function collector(chunks) {
  return function write(text) {
    chunks.push(String(text));
    return true;
  };
}

export async function capture(run) {
  const out = [];
  const err = [];
  const saved = [process.stdout.write, process.stderr.write];
  process.stdout.write = collector(out);
  process.stderr.write = collector(err);
  try {
    return { code: await run(), out: out.join(""), err: err.join("") };
  } finally {
    [process.stdout.write, process.stderr.write] = saved;
  }
}

export async function inDir(dir, run) {
  const saved = process.cwd();
  process.chdir(dir);
  try {
    return await run();
  } finally {
    process.chdir(saved);
  }
}
