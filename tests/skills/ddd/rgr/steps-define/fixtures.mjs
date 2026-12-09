import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { materialise } from '../../upstream/fixtures/build.mjs';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const SNAPSHOTS = path.join(HERE, 'snapshots');
const TIMESTAMP = /\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ/g;
const REMOVE_TREE = { recursive: true, force: true };

const ROOT_LENGTH = 200;

function fixedLengthRoot(temp) {
  const pad = ROOT_LENGTH - temp.length - 1;
  if (pad < 1) {
    throw new Error(`temp folder ${temp} has ${temp.length} characters: the snapshots wrap a workspace path of exactly ${ROOT_LENGTH} characters, so set TMPDIR to a shorter folder`);
  }
  return path.join(temp, 'r'.repeat(pad));
}

export function workspace(t, name = 'mealkit') {
  const temp = fs.mkdtempSync(path.join(os.tmpdir(), 'ddd-define-rgr-'));
  t.after(fs.rmSync.bind(fs, temp, REMOVE_TREE));
  return path.join(materialise(name, fixedLengthRoot(temp)), 'ddd');
}

export function readJson(dir, rel) {
  return JSON.parse(fs.readFileSync(path.join(dir, rel), 'utf8'));
}

export function writeJson(dir, rel, value) {
  fs.writeFileSync(path.join(dir, rel), JSON.stringify(value, null, 2) + '\n');
}

export function editJson(dir, rel, change) {
  const value = readJson(dir, rel);
  change(value);
  writeJson(dir, rel, value);
}

export function writeText(dir, rel, text) {
  fs.mkdirSync(path.dirname(path.join(dir, rel)), { recursive: true });
  fs.writeFileSync(path.join(dir, rel), text);
}

export function readText(dir, rel) {
  return fs.readFileSync(path.join(dir, rel), 'utf8');
}

const accept = () => true;
const firstArgument = (call) => String(call.arguments[0]);
const written = (spy) => spy.mock.calls.map(firstArgument).join('');

export function runMain(t, main, argv) {
  const out = t.mock.method(process.stdout, 'write', accept);
  const err = t.mock.method(process.stderr, 'write', accept);
  const code = main(argv);
  out.mock.restore();
  err.mock.restore();
  return { code, stdout: written(out), stderr: written(err) };
}

export function normalise(text, dir) {
  const root = path.dirname(dir);
  return text.split(dir).join('<DDD>').split(root).join('<ROOT>').replace(TIMESTAMP, '<NOW>');
}

function entryFiles(base, rel, entry) {
  const child = path.posix.join(rel, entry.name);
  return entry.isDirectory() ? filesUnder(base, child) : [child];
}

function filesUnder(base, rel = '') {
  return fs.readdirSync(path.join(base, rel), { withFileTypes: true }).flatMap(entryFiles.bind(undefined, base, rel));
}

function treeEntry(dir, base, file) {
  return [file, normalise(fs.readFileSync(path.join(base, file), 'utf8'), dir)];
}

function sortedFiles(base) {
  return fs.existsSync(base) ? filesUnder(base).sort() : [];
}

export function tree(dir, rel) {
  const base = path.join(dir, rel);
  return Object.fromEntries(sortedFiles(base).map(treeEntry.bind(undefined, dir, base)));
}

export function outcome(run, dir) {
  return { code: run.code, stdout: normalise(run.stdout, dir), stderr: normalise(run.stderr, dir) };
}

export function snapshot(name) {
  return JSON.parse(fs.readFileSync(path.join(SNAPSHOTS, `${name}.json`), 'utf8'));
}

export function lines(text) {
  return text.split('\n').filter(Boolean);
}
