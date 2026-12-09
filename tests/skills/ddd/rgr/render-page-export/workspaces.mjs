import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { LIB, MEALKIT_DDD, REPO } from '../../paths.mjs';

const { loadWorkspace, buildIndex } = await import(path.join(LIB, 'workspace.mjs'));

const HERE = path.dirname(fileURLToPath(import.meta.url));
export const SNAPSHOTS = path.join(HERE, 'snapshots');

export function redact(text) {
  return text.split(REPO).join('<repo>');
}

export function snapshotText(name) {
  return fs.readFileSync(path.join(SNAPSHOTS, `${name}.txt`), 'utf8');
}

export function asJson(value) {
  return `${JSON.stringify(value, null, 2)}\n`;
}

export function mealkit() {
  return loadWorkspace(MEALKIT_DDD);
}

export function variant(change) {
  const ws = mealkit();
  change(ws.steps, ws);
  ws.index = buildIndex(ws.steps);
  return ws;
}

export function bare() {
  return { dddDir: MEALKIT_DDD, manifest: { title: 'Bare' }, steps: {}, files: {}, problems: [], schemas: {}, glossary: null, index: buildIndex({}) };
}

export function stepsOnly(steps) {
  return { ...bare(), steps, index: buildIndex(steps) };
}
