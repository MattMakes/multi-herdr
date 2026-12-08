import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { BIN, MEALKIT_DDD, SCRIPTS } from "../../paths.mjs";
import { COMMANDS, usageText } from "../../../../../skills/ddd-orchestrate/scripts/bin/ddd.mjs";

const ISO_SECOND = /\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ/g;

function removeTree(root) {
  fs.rmSync(root, { recursive: true, force: true });
}

export function tempRoot(t) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "ddd-rgr-core-"));
  t.after(removeTree.bind(undefined, root));
  return fs.realpathSync(root);
}

export function mealkitCopy(t) {
  const dir = path.join(tempRoot(t), "ddd");
  fs.cpSync(MEALKIT_DDD, dir, { recursive: true });
  return dir;
}

export function ddd(cwd, args, bin = BIN) {
  const env = { ...process.env, DDD_NO_RENDER: "1" };
  const run = spawnSync(process.execPath, [bin, ...args], { cwd, encoding: "utf8", env });
  return { code: run.status, stdout: run.stdout, stderr: run.stderr };
}

export function binWithoutModule(t, moduleFile) {
  const scripts = path.join(tempRoot(t), "scripts");
  fs.cpSync(SCRIPTS, scripts, { recursive: true });
  fs.rmSync(path.join(scripts, "lib", moduleFile));
  return path.join(scripts, "bin", "ddd.mjs");
}

export function startedAt() {
  return new Date(Math.floor(Date.now() / 1000) * 1000).toISOString().replace(/\.\d{3}Z$/, "Z");
}

function maskSince(since, stamp) {
  return stamp >= since ? "<now>" : stamp;
}

export function masked(text, since) {
  return text.replace(ISO_SECOND, maskSince.bind(undefined, since));
}

export function maskedFile(file, since) {
  return masked(fs.readFileSync(file, "utf8"), since);
}

export function jsonText(value) {
  return JSON.stringify(value, null, 2) + "\n";
}

export function writeJsonFile(file, value) {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, jsonText(value));
}

export function readJsonFile(file) {
  return JSON.parse(fs.readFileSync(file, "utf8"));
}

function hasWords(words, command) {
  return command.words.join(" ") === words;
}

export function usageError(words, message) {
  const command = COMMANDS.find(hasWords.bind(undefined, words));
  return `usage: ddd ${words} ${command.usage}\nddd ${words}: error: ${message}\n`;
}

export function helpLine(words) {
  const command = COMMANDS.find(hasWords.bind(undefined, words));
  return `usage: ddd ${words} ${command.usage}\n`;
}

export { usageText };
