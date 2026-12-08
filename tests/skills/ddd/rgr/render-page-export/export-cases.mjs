import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { BIN, LIB, MEALKIT_DDD } from '../../paths.mjs';
import { asJson, mealkit, redact, variant } from './workspaces.mjs';
import { denseWorkspace, stackWorkspace, untitledWorkspace, warningWorkspace, wideWorkspace } from './graphs.mjs';

const bp = await import(path.join(LIB, 'render', 'export', 'blueprint.mjs'));

async function archText(ws) {
  const warnings = [];
  const spec = await bp.architectureSpec(ws, warnings);
  return asJson({ warnings, spec });
}

function graphText(ws) {
  const warnings = [];
  const graph = bp.architectureGraph(ws, warnings);
  return asJson({ warnings, graph });
}

const flowSpec = (ws, warnings) => (f) => bp.sequenceSpec(ws, f.id, warnings);

function sequenceText(ws) {
  const warnings = [];
  const specs = ws.steps.connect.flows.map(flowSpec(ws, warnings));
  return asJson({ warnings, specs });
}

const LONG_NAME = 'A subscriber household that orders far too many boxes every single week of the year';

function renameSubscriber(steps) {
  steps.discover.actors[0].name = LONG_NAME;
  steps.understand.actors = [];
  steps.connect.flows[0].steps.push({ seq: 5, from: 'billing', to: 'nobody', message: 'lost', kind: 'event' });
}

const FAKE_BIN = `import fs from 'node:fs';
const file = process.argv[4];
const reply = JSON.parse(fs.readFileSync(file + '.reply.json', 'utf8'));
process.stdout.write(reply.stdout ?? '');
process.stderr.write(reply.stderr ?? '');
process.exitCode = reply.status ?? 0;
`;

function fakeBlueprint(dir) {
  const home = path.join(dir, 'blueprint');
  fs.mkdirSync(path.join(home, 'bin'), { recursive: true });
  fs.writeFileSync(path.join(home, 'bin', 'blueprint.mjs'), FAKE_BIN);
  return { home, bin: path.join(home, 'bin', 'blueprint.mjs') };
}

function writeSpec(dir, [name, reply]) {
  const file = path.join(dir, name);
  fs.writeFileSync(file, '{}\n');
  fs.writeFileSync(`${file}.reply.json`, JSON.stringify(reply));
  return file;
}

const receipt = (body) => ({ status: 0, stdout: JSON.stringify(body) });
const failed = (body) => ({ status: 3, stdout: JSON.stringify(body) });

const DELIVER_REPLIES = [
  ['final.architecture.json', receipt({ ok: true, output: 'out/final.html', artifact: { sha256: 'abc' }, validation: { errors: 2 } })],
  ['final-f1.sequence.json', receipt({ ok: true, composition: { summary: { errors: 1 } } })],
  ['bare.architecture.json', receipt({})],
  ['refused.sequence.json', receipt({ ok: false, error: 'line one\nline two' })],
  ['diag.architecture.json', failed({ diagnostics: [{ code: 'E1', message: 'first\nsecond' }, { other: 1 }], composition: { issues: [{ severity: 'warn', subject: 's', message: 'm' }, { x: 1 }] }, checks: [{ name: 'c1', ok: false, details: ['a', 'b'] }, { name: 'c2', ok: true }, { name: 'c3', details: ['unknown'] }] })],
  ['object-error.sequence.json', failed({ error: { why: 'nested' } })],
  ['empty.architecture.json', failed({ ok: false })],
  ['noise.sequence.json', { status: 4, stdout: 'not json\nat all\n', stderr: 'boom\n' }],
  ['silent.architecture.json', { status: 5, stdout: '', stderr: '' }],
];

const specIn = (dir) => (entry) => writeSpec(dir, entry);
const collectInto = (lines) => (s) => lines.push(s);

function deliverRun(dir) {
  const blueprint = fakeBlueprint(dir);
  const written = DELIVER_REPLIES.map(specIn(dir));
  const degraded = new Map([[written[0], [{ id: 'c1', label: 'One' }, { id: 'c2', label: 'Two' }]]]);
  const lines = [];
  const result = bp.deliver(written, { blueprint, quality: 'showcase', log: collectInto(lines), degraded });
  return `${lines.join('')}${asJson({ failed: result.failed, receipts: result.receipts })}`.split(dir).join('<tmp>');
}

function inTemp(run) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'ddd-rgr10-'));
  const text = run(dir);
  fs.rmSync(dir, { recursive: true, force: true });
  return text;
}

function envWithout(name, extra) {
  const env = { ...process.env };
  delete env[name];
  return { ...env, ...extra };
}

function exportCli(args, extra = {}) {
  const r = spawnSync(process.execPath, [BIN, 'export', 'blueprint', ...args], { encoding: 'utf8', env: envWithout('BLUEPRINT_HOME', extra) });
  return `rc=${r.status}\n--- stdout\n${r.stdout}--- stderr\n${r.stderr}`;
}

function emptyRun(dir) {
  fs.writeFileSync(path.join(dir, 'manifest.json'), '{"steps":{}}\n');
  return dir;
}

const USAGE_ARGS = [[], ['--help'], ['-h', 'x', 'y'], ['--bogus'], ['a', 'b'], ['a', '--out'], ['a', '--quality', 'fancy'], ['a', '--quality=fancy']];

const usageRun = (args) => exportCli(args);

function workspaceRuns(dir) {
  const home = fakeBlueprint(dir).home;
  return [
    exportCli([path.join(dir, 'missing')]),
    exportCli([MEALKIT_DDD, '--out=x', '--quality=showcase', '--deliver']),
    exportCli([MEALKIT_DDD], { BLUEPRINT_HOME: path.join(dir, 'nothing') }),
    exportCli([emptyRun(dir), '-o', path.join(dir, 'out'), '--quality', 'standard'], { BLUEPRINT_HOME: home }),
  ];
}

function cliRuns(dir) {
  const runs = [...USAGE_ARGS.map(usageRun), ...workspaceRuns(dir)];
  return redact(runs.join('\n=====\n')).split(dir).join('<tmp>');
}

export const EXPORT_CASES = {
  'arch-mealkit': () => archText(mealkit()),
  'arch-dense-1': () => archText(denseWorkspace(1)),
  'arch-dense-3': () => archText(denseWorkspace(3)),
  'arch-dense-60': () => archText(denseWorkspace(60)),
  'arch-wide': () => archText(wideWorkspace()),
  'arch-stack': () => archText(stackWorkspace()),
  'arch-warnings': () => archText(warningWorkspace()),
  'arch-untitled': () => archText(untitledWorkspace()),
  'graph-warnings': () => graphText(warningWorkspace()),
  'sequence-mealkit': () => sequenceText(mealkit()),
  'sequence-long-name': () => sequenceText(variant(renameSubscriber)),
  'deliver-receipts': () => inTemp(deliverRun),
  'export-cli': () => inTemp(cliRuns),
};
