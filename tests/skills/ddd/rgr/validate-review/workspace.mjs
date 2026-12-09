import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { BIN, MEALKIT_DDD } from '../../paths.mjs';
import { FOLDER, validate } from '../../../../../skills/ddd-orchestrate/scripts/lib/validate.mjs';

export function workspaceCopy(t) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'ddd-rgr08-'));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  const dir = path.join(root, 'ddd');
  fs.cpSync(MEALKIT_DDD, dir, { recursive: true });
  return dir;
}

export const stepFile = (dir, step) => path.join(dir, FOLDER[step], `${step}.json`);
export const manifestFile = (dir) => path.join(dir, 'manifest.json');
export const readJson = (file) => JSON.parse(fs.readFileSync(file, 'utf8'));
export const writeJson = (file, doc) => fs.writeFileSync(file, `${JSON.stringify(doc, null, 2)}\n`);

export function editFile(file, edit) {
  const doc = readJson(file);
  edit(doc);
  writeJson(file, doc);
}

const applyEdit = (dir, [step, edit]) => editFile(stepFile(dir, step), edit);

export function workspaceWith(t, edits) {
  const dir = workspaceCopy(t);
  edits.forEach(applyEdit.bind(undefined, dir));
  return dir;
}

export const editedStep = (t, step, edit) => workspaceWith(t, [[step, edit]]);

const isStep = (step) => (finding) => finding[0] === step;
const messageOf = (finding) => finding[1];
export const messagesOf = (findings, step) => findings.filter(isStep(step)).map(messageOf);

export function stepFindings(dir, step, opts = {}) {
  const r = validate(dir, { persist: false, ...opts });
  return { errors: messagesOf(r.errors, step), warnings: messagesOf(r.warnings, step), info: messagesOf(r.info, step) };
}

export const findingsAfterEdit = (t, step, edit) => stepFindings(editedStep(t, step, edit), step);

export const runDdd = (args, env = {}) => spawnSync(process.execPath, [BIN, ...args], { encoding: 'utf8', env: { ...process.env, ...env } });
