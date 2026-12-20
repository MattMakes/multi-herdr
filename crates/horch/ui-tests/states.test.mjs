import assert from 'node:assert/strict';
import { test } from 'node:test';
import { loadFailed, loadingFrame, pageHeading, portLabel, rangeLabel } from '../ui/format.js';
import { table } from '../ui/tables.js';
import agents from '../ui/views/agents.js';
import explore from '../ui/views/explore.js';
import memory from '../ui/views/memory.js';
import overview from '../ui/views/overview.js';
import pools from '../ui/views/pools.js';
import sessions from '../ui/views/sessions.js';
import system from '../ui/views/system.js';
import teammates from '../ui/views/teammates.js';

const HOSTILE = '<img src=x>';
const VIEWS = { overview, agents, pools, teammates, sessions, explore, memory, system };

test('a page heading escapes its title and intro', () => {
  assert.equal(pageHeading(HOSTILE, HOSTILE), '<div class="page-heading"><div><h1>&lt;img src=x&gt;</h1><p>&lt;img src=x&gt;</p></div></div>');
});

test('a failed load keeps the heading and names the view and the error', () => {
  const markup = loadFailed({ title: 'Usage pools', intro: 'Pools intro.' }, 'HTTP 500 Internal', 'retry-view');
  assert.match(markup, /<h1>Usage pools<\/h1><p>Pools intro\.<\/p>/);
  assert.match(markup, /role="alert"[^>]*>Could not load Usage pools: HTTP 500 Internal</);
  assert.match(markup, /<button data-command="retry-view">Retry<\/button>/);
});

test('a failed load never says that the view is not built', () => {
  assert.doesNotMatch(loadFailed({ title: 'System', intro: '' }, 'x', 'retry-view'), /not built/);
});

test('a failed load escapes the error text', () => {
  assert.doesNotMatch(loadFailed({ title: 'System', intro: '' }, HOSTILE, 'retry-view'), /<img/);
});

test('the loading frame keeps the heading and says that the view loads', () => {
  const markup = loadingFrame({ title: 'Sessions', intro: 'Sessions intro.' });
  assert.match(markup, /<h1>Sessions<\/h1>/);
  assert.match(markup, /Loading Sessions…/);
});

const headedView = ([id, view]) => () => {
  assert.equal(typeof view.title, 'string', id);
  assert.ok(view.title.length > 0, id);
  assert.ok(view.intro.length > 0, id);
};

Object.entries(VIEWS).forEach(entry => test(`view ${entry[0]} has a title and an intro`, headedView(entry)));

test('the server label is the port of the URL', () => assert.equal(portLabel('http://127.0.0.1:64311/'), ':64311'));

test('a server URL without a port keeps its host', () => assert.equal(portLabel('http://example.test/'), 'example.test'));

test('a server label of a bad URL is the text itself', () => assert.equal(portLabel('not a url'), 'not a url'));

const NUMBER_COLUMNS = [
  { label: 'Name', value: row => row.name },
  { label: 'Cost', value: row => row.cost, bar: true }
];
const NUMBER_ROWS = [{ name: 'a', cost: 5 }, { name: '', cost: null }, { name: 'c', cost: 0 }];
const accentBar = () => 'accent';
const bodyRows = markup => markup.split('<tbody>')[1].split('</tr>').slice(0, 3);

test('a numeric column right-aligns every cell, the dash included', () => {
  const rows = bodyRows(table('t', NUMBER_COLUMNS, NUMBER_ROWS));
  assert.match(rows[1], /<td class="number">—<\/td>/);
  assert.match(table('t', NUMBER_COLUMNS, NUMBER_ROWS), /<th scope="col" class="number">/);
});

test('an empty string cell prints a dash', () => {
  assert.match(bodyRows(table('t', NUMBER_COLUMNS, NUMBER_ROWS))[1], /^<tr><td>—<\/td>/);
});

test('a bar cell draws no track for a value of 0', () => {
  const rows = bodyRows(table('t', NUMBER_COLUMNS, NUMBER_ROWS, { barColor: accentBar }));
  assert.match(rows[0], /class="cell-track"/);
  assert.doesNotMatch(rows[2], /class="cell-track"/);
});

test('the range label names both dates in UTC', () => {
  assert.equal(rangeLabel([Date.parse('2026-11-02T00:00:00Z'), Date.parse('2026-12-01T18:00:00Z')]), '<span class="meta">Nov 2 – Dec 1 · UTC</span>');
});
