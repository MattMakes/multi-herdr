import assert from 'node:assert/strict';
import { test } from 'node:test';
import { prefill } from './scenarios.mjs';

const block = (...body) => ['C4Context', ...body].join('\n');
const SYSTEM = '  System(app, "App")';

const CASES = [
  ['an empty block', '', [["must start with 'C4Context'"], []]],
  ['a block that does not start with C4Context', 'graph TD\nC4Context', [["must start with 'C4Context'"], []]],
  ['a minimal valid block', block('  title T', SYSTEM), [[], []]],
  ['a block that is not text', null, [["must start with 'C4Context'"], []]],
  ['a line it cannot parse', block(SYSTEM, '  Person a'), [["line 3: cannot parse 'Person a'"], []]],
  ['a long line it cannot parse', block(SYSTEM, `  ${'y'.repeat(90)}`), [[`line 3: cannot parse '${'y'.repeat(70)}'`], []]],
  ['unbalanced quotes', block(SYSTEM, '  Person(a, "x)'), [['line 3: unbalanced quotes in Person(…)'], []]],
  ['an alias that starts with a digit', block(SYSTEM, '  Person(1a, "x")'), [["line 3: alias '1a' must be alphanumeric/underscore"], []]],
  ['an alias declared twice', block(SYSTEM, '  Person(a, "x")', '  Person(a, "y")'), [["line 4: alias 'a' declared twice"], []]],
  ['an element without a label', block(SYSTEM, '  Person(a)'), [['line 3: Person(a) has an empty label'], []]],
  ['an element without arguments', block(SYSTEM, '  Person()'), [["line 3: alias '' must be alphanumeric/underscore", 'line 3: Person() has an empty label'], []]],
  ['a relation without a label', block(SYSTEM, '  Person(a, "x")', '  Rel(a, app)'), [['line 4: Rel(a, app) has no label'], []]],
  ['a relation to an undeclared element', block(SYSTEM, '  Rel(app, b, "go")'), [["line 3: Rel endpoint 'b' is not a declared element"], []]],
  ['an unknown keyword', block(SYSTEM, '  Widget(w)'), [[], ["line 3: unknown keyword 'Widget'"]]],
  ['a layout keyword', block(SYSTEM, '  UpdateLayoutConfig($c4ShapeInRow="3")'), [[], []]],
  ['no System box', block('  Person(a, "x")'), [['no System(...) — the system in scope must be one box'], []]],
  ['2 System boxes', block(SYSTEM, '  System(b, "B")'), [[], ['2 System(...) boxes — level 1 shows the whole product as one']]],
  ['a boundary with braces', block('  System_Boundary(sb, "Scope") {', SYSTEM, '  }'), [[], []]],
  ['a quoted comma in a label', block(SYSTEM, '  Person(a, "x, y")', '  BiRel(a, app, "uses, pays")'), [[], []]],
  ['blank lines, which do not count as lines', block('', SYSTEM, '', '  Person a'), [["line 3: cannot parse 'Person a'"], []]],
];

function checkCase(text, expected) {
  assert.deepEqual(prefill.lintC4(text), expected);
}

function registerCase([name, text, expected]) {
  test(`lintC4 on ${name}`, checkCase.bind(undefined, text, expected));
}

CASES.forEach(registerCase);
