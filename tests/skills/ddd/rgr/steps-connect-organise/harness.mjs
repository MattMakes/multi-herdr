import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { MEALKIT_DDD } from '../../paths.mjs';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const CASES = path.join(HERE, 'cases');
const GOLDENS = path.join(HERE, 'goldens');

const readJson = file => JSON.parse(fs.readFileSync(file, 'utf8'));

function writeJson(file, doc) {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, JSON.stringify(doc, null, 2));
}

const removeFile = file => fs.rmSync(file, { force: true });

function mergeJson(file, patch) {
  const base = fs.existsSync(file) ? readJson(file) : {};
  writeJson(file, { ...base, ...patch });
}

function applyFile(dir, [rel, patch]) {
  const change = patch === null ? removeFile : mergeJson;
  change(path.join(dir, rel), patch);
}

const copyMealkit = dir => fs.cpSync(MEALKIT_DDD, dir, { recursive: true });
const emptyDir = dir => fs.mkdirSync(dir);
const SEEDS = new Map([['mealkit', copyMealkit]]);

function seed(dir, base) {
  (SEEDS.get(base) ?? emptyDir)(dir);
}

export function workspace(t, name) {
  const spec = readJson(path.join(CASES, `${name}.json`));
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'ddd-rgr-'));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  const dir = path.join(root, 'ddd');
  seed(dir, spec.base);
  for (const entry of Object.entries(spec.files ?? {})) applyFile(dir, entry);
  return dir;
}

function collect(chunks, text) {
  return chunks.push(String(text)) > 0;
}

function redirect(out, err) {
  const saved = [process.stdout.write, process.stderr.write];
  process.stdout.write = collect.bind(null, out);
  process.stderr.write = collect.bind(null, err);
  return saved;
}

function restore(saved) {
  [process.stdout.write, process.stderr.write] = saved;
}

export function capture(t, run, args) {
  const out = [];
  const err = [];
  const saved = redirect(out, err);
  t.after(() => restore(saved));
  const rc = run(args);
  restore(saved);
  return { rc, stdout: out.join(''), stderr: err.join('') };
}

export function transcript(result, dir) {
  const text = `rc=${result.rc}\n--- stdout\n${result.stdout}--- stderr\n${result.stderr}`;
  return text.split(dir).join('<ddd>');
}

export function written(dir, rel) {
  return fs.readFileSync(path.join(dir, rel), 'utf8').split(dir).join('<ddd>');
}

export function golden(name) {
  return fs.readFileSync(path.join(GOLDENS, `${name}.txt`), 'utf8');
}
