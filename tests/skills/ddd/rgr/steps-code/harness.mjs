import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { MEALKIT_DDD } from "../../paths.mjs";

const HERE = path.dirname(fileURLToPath(import.meta.url));
export const SNAPSHOTS = path.join(HERE, "snapshots");

function writeFile(file, text) {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, text);
}

function applyJson(edit, ddd) {
  const file = path.join(ddd, edit.rel);
  const value = JSON.parse(fs.readFileSync(file, "utf8"));
  edit.change(value);
  fs.writeFileSync(file, JSON.stringify(value, null, 2));
}

function applyText(edit, ddd) {
  writeFile(path.join(ddd, edit.rel), edit.text);
}

function applyRootText(edit, ddd, root) {
  writeFile(path.join(root, edit.rel), edit.text);
}

function applyRemove(edit, ddd) {
  fs.rmSync(path.join(ddd, edit.rel), { recursive: true, force: true });
}

const APPLY = { json: applyJson, text: applyText, rootText: applyRootText, remove: applyRemove };

export function editJson(rel, change) {
  return { kind: "json", rel, change };
}

export function writeText(rel, text) {
  return { kind: "text", rel, text };
}

export function writeRootText(rel, text) {
  return { kind: "rootText", rel, text };
}

export function remove(rel) {
  return { kind: "remove", rel };
}

export function workspace(edits) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "rgr-code-"));
  const ddd = path.join(root, "ddd");
  fs.cpSync(MEALKIT_DDD, ddd, { recursive: true });
  for (const edit of edits) APPLY[edit.kind](edit, ddd, root);
  return { root, ddd };
}

export function dispose(root) {
  fs.rmSync(root, { recursive: true, force: true });
}

export function hasField(field, value, item) {
  return item[field] === value;
}

export function contextOf(code, id) {
  return code.contexts.find(hasField.bind(undefined, "context", id));
}

function collect(sink, chunk) {
  sink.push(String(chunk));
  return true;
}

export async function runMain(main, argv) {
  const out = [];
  const err = [];
  const saved = [process.stdout.write, process.stderr.write];
  process.stdout.write = collect.bind(undefined, out);
  process.stderr.write = collect.bind(undefined, err);
  const code = await main(argv).finally(restoreStreams.bind(undefined, saved));
  return { code, out: out.join(""), err: err.join("") };
}

function restoreStreams(saved) {
  [process.stdout.write, process.stderr.write] = saved;
}

function fileSection(dir, name) {
  return `## ${name}\n${fs.readFileSync(path.join(dir, name), "utf8")}`;
}

function sections(dir) {
  return fs.readdirSync(dir).sort().map(fileSection.bind(undefined, dir)).join("") || "(empty)\n";
}

export function listFiles(dir) {
  return fs.existsSync(dir) ? sections(dir) : "(absent)\n";
}

export function masked(text, root) {
  return text.split(root).join("<ROOT>").replace(/"produced_at": "[^"]+"/g, '"produced_at": "<NOW>"');
}

export function report(result, extra) {
  return `exit ${result.code}\n--- stdout\n${result.out}--- stderr\n${result.err}${extra}`;
}

export function snapshotPath(name) {
  return path.join(SNAPSHOTS, `${name}.txt`);
}

export function snapshot(name) {
  return fs.readFileSync(snapshotPath(name), "utf8");
}
