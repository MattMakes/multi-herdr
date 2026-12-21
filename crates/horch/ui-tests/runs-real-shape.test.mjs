import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { afterEach, mock, test } from 'node:test';
import plan from '../ui/views/runs/plan.js';

const FIXTURE_DIR = new URL('./fixtures/run-board/', import.meta.url);
const FIXTURES = [
  'runs.json', 'board-active.json', 'board-closed.json', 'task-T-8.json', 'task-T-9.json',
  'chain-0.json', 'chain-longest.json', 'resource-skills.json'
];
const DIRTY_TEXT = ['[object Object]', 'NaN', 'undefined'];

export const fixture = name => JSON.parse(readFileSync(new URL(name, FIXTURE_DIR), 'utf8'));

const visibleText = html => html.replace(/<[^>]*>/g, ' ');

const callText = call => call.arguments.join(' ');

afterEach(() => mock.restoreAll());

function withConsoleErrors(render) {
  const spy = mock.method(console, 'error', () => {});
  const html = render();
  spy.mock.restore();
  return { html, errors: spy.mock.calls.map(callText) };
}

const assertNoDirtyText = html => dirty =>
  assert.ok(!html.includes(dirty), `the view renders "${dirty}": ${visibleText(html).slice(0, 400)}`);

export function assertCleanRender(render) {
  const { html, errors } = withConsoleErrors(render);
  assert.equal(typeof html, 'string', 'the view returns its HTML');
  assert.ok(html.trim().length > 0, 'the view renders something');
  DIRTY_TEXT.forEach(assertNoDirtyText(html));
  assert.deepEqual(errors, [], 'the view logs no console error');
  return html;
}

export const partOf = (board, state = {}) => ({
  board,
  state: { run: board.run.slug, mode: 'plan', board: 'verdict', scope: board.scope, unfold: [], dive: [], ...state },
  agents: []
});

const assertParses = name => assert.equal(typeof fixture(name), 'object', name);

test('every fixture file that the Rust test writes parses as JSON', () => {
  FIXTURES.forEach(assertParses);
});

const escapedPattern = text => new RegExp(text.replace(/[[\]]/g, '\\$&'));
const assertRejectsDirty = dirty => assert.throws(() => assertCleanRender(() => `<p>${dirty}</p>`), escapedPattern(dirty));
const renderWithConsoleError = () => {
  console.error('boom');
  return '<p>ok</p>';
};
const cleanRenderWithConsoleError = () => assertCleanRender(renderWithConsoleError);

test('assertCleanRender fails on [object Object], NaN and undefined in the HTML', () => {
  DIRTY_TEXT.forEach(assertRejectsDirty);
});

test('assertCleanRender fails when the view logs a console error', () => {
  assert.throws(cleanRenderWithConsoleError, /console error/);
});

test('the Plan verdict renders the real board JSON clean and names its contended resource', () => {
  const board = fixture('board-active.json');
  const html = assertCleanRender(() => plan.render(partOf(board), {}));
  assert.match(html, /src\/<wbr>skills\.rs/);
  assert.ok(html.includes(board.verdicts.plan.verdict.text));
});
