import assert from 'node:assert/strict';
import { test } from 'node:test';
import { prefill } from './scenarios.mjs';

const SPEC = {
  '--write': { dest: 'write', action: 'store_true' },
  '--dry': { dest: 'dry', action: 'store_true' },
  '--context': { dest: 'context', nargs: '*' },
  '--mode': { dest: 'mode', choices: ['interactive', 'auto'] },
  '--depth': { dest: 'depth' },
};
const DEFAULTS = { ddd_dir: 'ddd', write: false, dry: false, context: null, mode: null, depth: null };
const parsed = (argv) => prefill.parseArgs(SPEC, argv);
const withDefaults = (values) => ({ ...DEFAULTS, ...values });

const PARSES = [
  ['no argument', [], DEFAULTS],
  ['a positional ddd_dir', ['work/ddd'], withDefaults({ ddd_dir: 'work/ddd' })],
  ['-h', ['-h', '--nope'], { help: true }],
  ['--help after an option', ['--write', '--help'], { help: true }],
  ['a store_true flag', ['--write'], withDefaults({ write: true })],
  ['a unique prefix', ['--wr'], withDefaults({ write: true })],
  ['nargs * values up to the next option', ['--context', 'a', 'b', '--write'], withDefaults({ context: ['a', 'b'], write: true })],
  ['nargs * with no value', ['--context'], withDefaults({ context: [] })],
  ['nargs * with an inline value', ['--context=a', 'b'], withDefaults({ context: ['a'], ddd_dir: 'b' })],
  ['nargs * stopped by --', ['--context', 'a', '--', 'd'], withDefaults({ context: ['a'], ddd_dir: 'd' })],
  ['a valid choice', ['--mode', 'auto'], withDefaults({ mode: 'auto' })],
  ['an inline value', ['--mode=interactive'], withDefaults({ mode: 'interactive' })],
  ['a free value', ['--depth', 'deep'], withDefaults({ depth: 'deep' })],
  ['a negative number as a value', ['--depth', '-3'], withDefaults({ depth: '-3' })],
  ['a negative number as ddd_dir', ['-5'], withDefaults({ ddd_dir: '-5' })],
  ['a single dash as ddd_dir', ['-'], withDefaults({ ddd_dir: '-' })],
  ['an option-like word after --', ['--', '-x'], withDefaults({ ddd_dir: '-x' })],
];

const REJECTS = [
  ['an ambiguous prefix', ['--d'], 'ambiguous option: --d could match --dry, --depth'],
  ['an unknown option', ['--nope'], 'unrecognized arguments: --nope'],
  ['an inline value on a flag', ['--write=1'], "argument --write: ignored explicit argument '1'"],
  ['a missing value at the end', ['--mode'], 'argument --mode: expected one argument'],
  ['an option where a value is due', ['--depth', '--write'], 'argument --depth: expected one argument'],
  ['an invalid choice', ['--mode', 'fast'], "argument --mode: invalid choice: 'fast' (choose from 'interactive', 'auto')"],
  ['2 positionals', ['a', 'b'], 'unrecognized arguments: b'],
  ['3 positionals', ['a', 'b', 'c'], 'unrecognized arguments: b c'],
];

function checkParse(argv, expected) {
  assert.deepEqual(parsed(argv), expected);
}

function isUsageError(message, error) {
  return error instanceof prefill.UsageError && error.message === message;
}

function checkReject(argv, message) {
  assert.throws(parsed.bind(undefined, argv), isUsageError.bind(undefined, message));
}

function registerParse([name, argv, expected]) {
  test(`parseArgs reads ${name}`, checkParse.bind(undefined, argv, expected));
}

function registerReject([name, argv, message]) {
  test(`parseArgs rejects ${name}`, checkReject.bind(undefined, argv, message));
}

PARSES.forEach(registerParse);
REJECTS.forEach(registerReject);
