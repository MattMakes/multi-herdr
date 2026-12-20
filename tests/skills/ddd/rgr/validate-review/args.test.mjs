import assert from 'node:assert/strict';
import { test } from 'node:test';
import { parseArgs } from '../../../../../skills/ddd-orchestrate/scripts/lib/validate.mjs';

const DEFAULTS = { dddDir: 'ddd', step: null, status: false, strict: false, json: false, notes: true, help: false };
const STEP_CHOICES = "'understand', 'discover', 'decompose', 'strategize', 'connect', 'organise', 'balance', 'define', 'code', 'contracts'";

const usageError = (message) => ({ name: 'Error', message });
const parsing = (argv) => parseArgs.bind(undefined, argv);

test('args: no argument gives the defaults', () => {
  assert.deepEqual(parseArgs([]), DEFAULTS);
});

test('args: 1 positional is the workspace folder', () => {
  assert.deepEqual(parseArgs(['work/ddd']), { ...DEFAULTS, dddDir: 'work/ddd' });
});

test('args: a lone dash is a positional', () => {
  assert.deepEqual(parseArgs(['-']), { ...DEFAULTS, dddDir: '-' });
});

test('args: after a double dash a flag is a positional', () => {
  assert.deepEqual(parseArgs(['--', '--json']), { ...DEFAULTS, dddDir: '--json' });
});

test('args: a second double dash is a positional', () => {
  assert.throws(parsing(['--', 'a', '--']), usageError('unrecognized arguments: --'));
});

test('args: 2 positionals are a usage error', () => {
  assert.throws(parsing(['a', 'b', 'c']), usageError('unrecognized arguments: b c'));
});

test('args: -h asks for help', () => {
  assert.deepEqual(parseArgs(['-h']), { ...DEFAULTS, help: true });
});

test('args: --help asks for help and keeps parsing', () => {
  assert.deepEqual(parseArgs(['--help', '--json']), { ...DEFAULTS, help: true, json: true });
});

test('args: the boolean flags set their fields', () => {
  assert.deepEqual(parseArgs(['--status', '--strict', '--json']), { ...DEFAULTS, status: true, strict: true, json: true });
});

test('args: --no-notes turns the notes off', () => {
  assert.deepEqual(parseArgs(['--no-notes']), { ...DEFAULTS, notes: false });
});

test('args: --step takes the next argument', () => {
  assert.deepEqual(parseArgs(['--step', 'code', 'dir']), { ...DEFAULTS, step: 'code', dddDir: 'dir' });
});

test('args: --step takes an inline value', () => {
  assert.deepEqual(parseArgs(['--step=connect']), { ...DEFAULTS, step: 'connect' });
});

test('args: --step without a value is a usage error', () => {
  assert.throws(parsing(['--step']), usageError('argument --step: expected one argument'));
});

test('args: --step with an unknown step is a usage error', () => {
  assert.throws(parsing(['--step', 'build']), usageError(`argument --step: invalid choice: 'build' (choose from ${STEP_CHOICES})`));
});

test('args: --step with an empty inline value is a usage error', () => {
  assert.throws(parsing(['--step=']), usageError(`argument --step: invalid choice: '' (choose from ${STEP_CHOICES})`));
});

test('args: a unique prefix names its flag', () => {
  assert.deepEqual(parseArgs(['--js', '--no']), { ...DEFAULTS, json: true, notes: false });
});

test('args: a unique prefix of --step takes a value', () => {
  assert.deepEqual(parseArgs(['--ste=code']), { ...DEFAULTS, step: 'code' });
});

test('args: an ambiguous prefix is a usage error', () => {
  assert.throws(parsing(['--st']), usageError('ambiguous option: --st could match --status, --strict, --step'));
});

test('args: an unknown flag is a usage error', () => {
  assert.throws(parsing(['--verbose']), usageError('unrecognized arguments: --verbose'));
});

test('args: an unknown short flag is a usage error', () => {
  assert.throws(parsing(['-x']), usageError('unrecognized arguments: -x'));
});

test('args: an inline value on a boolean flag is a usage error', () => {
  assert.throws(parsing(['--json=yes']), usageError("argument --json: ignored explicit argument 'yes'"));
});

test('args: an empty inline value on a boolean flag is a usage error', () => {
  assert.throws(parsing(['--json=']), usageError("argument --json: ignored explicit argument ''"));
});

test('args: an inline value on a flag prefix names the full flag', () => {
  assert.throws(parsing(['--stri=1']), usageError("argument --strict: ignored explicit argument '1'"));
});
