import fs from 'node:fs';
import path from 'node:path';
import { SCRIPTS } from '../../paths.mjs';
import { outcome, readText, runMain, tree, workspace } from './fixtures.mjs';

const AREA = path.join(SCRIPTS, 'steps', 'ddd-define');
export const prefill = await import(path.join(AREA, 'prefill.mjs'));
export const render = await import(path.join(AREA, 'render.mjs'));

const DEFINE_JSON = '08-define/define.json';

function prefillRun(t, dir, args) {
  const run = runMain(t, prefill.main, [dir, ...args]);
  return { ...outcome(run, dir), files: tree(dir, '08-define') };
}

function glossaryOf(dir) {
  return fs.existsSync(path.join(dir, 'glossary.md')) ? readText(dir, 'glossary.md') : null;
}

function renderRun(t, dir, args) {
  const run = runMain(t, render.main, [dir, ...args]);
  return { ...outcome(run, dir), files: tree(dir, '08-define'), glossary: glossaryOf(dir) };
}

function freshDraft(t, name) {
  const dir = workspace(t, name);
  fs.rmSync(path.join(dir, DEFINE_JSON));
  return dir;
}

function renderFreshDraft(t) {
  const dir = freshDraft(t, 'mealkit');
  runMain(t, prefill.main, [dir, '--write']);
  return renderRun(t, dir, []);
}

export const SCENARIOS = {
  'prefill-write-mealkit': (t) => prefillRun(t, workspace(t), ['--write']),
  'prefill-write-truncated-3': (t) => prefillRun(t, workspace(t, 'truncated-3'), ['--write']),
  'prefill-write-broken-refs': (t) => prefillRun(t, workspace(t, 'broken-refs'), ['--write']),
  'prefill-fresh-draft': (t) => prefillRun(t, freshDraft(t, 'mealkit'), ['--write']),
  'prefill-json': (t) => prefillRun(t, workspace(t), ['--json']),
  'prefill-context-print': (t) => prefillRun(t, workspace(t), ['--context', 'billing', '--write', '--print']),
  'prefill-auto-deep': (t) => prefillRun(t, freshDraft(t, 'mealkit'), ['--mode', 'auto', '--depth', 'deep', '--write']),
  'render-mealkit': (t) => renderRun(t, workspace(t), []),
  'render-check-only': (t) => renderRun(t, workspace(t), ['--check-only']),
  'render-context': (t) => renderRun(t, workspace(t), ['--context', 'billing']),
  'render-no-glossary': (t) => renderRun(t, workspace(t), ['--no-glossary']),
  'render-fresh-draft': renderFreshDraft,
};
