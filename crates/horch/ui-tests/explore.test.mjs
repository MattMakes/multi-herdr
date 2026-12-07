import assert from 'node:assert/strict';
import { test } from 'node:test';
import explore, {
  EVENT_DIMENSIONS, INVOCATION_DIMENSIONS, METRICS, columnsFor, csvField, csvFile, csvText, pivotOf, requestOf, settingPairs
} from '../ui/views/explore.js';
import * as state from '../ui/state.js';

const NOW = Date.parse('2026-12-01T18:00:00Z');
const PROJECT = '/Users/seed/repo/multi-herdr';
const OTHER = '/Users/seed/games/miner';
const EVENT_METRICS = ['cost', 'tokens', 'fresh', 'cache_read', 'output', 'events'];
const TOKENS = { input: 1, cache_write_5m: 2, cache_write_1h: 3, cache_read: 40, output: 500, reasoning: 7 };

const stateOf = search => ({ ...state.decode(search), sorts: {} });

const SERIES = {
  metric: 'cost', bucket: '1d', from: '2026-11-30T00:00:00Z', to: '2026-12-01T18:00:00Z',
  buckets: ['2026-11-30T00:00:00Z', '2026-12-01T00:00:00Z'],
  series: [
    { key: 'opus', values: [1.5, 2], total: 3.5, unpriced_events: 0 },
    { key: 'sonnet', values: [0, 4.25], total: 4.25, unpriced_events: 2 }
  ]
};
const SINGLE = {
  by: ['teammate'],
  rows: [
    { key: 'opus', tokens: TOKENS, cost_usd: 3.5, records: 2, done: 1, unpriced_events: 0 },
    { key: 'sonnet', tokens: TOKENS, cost_usd: 4.25, records: 1, done: 1, unpriced_events: 1 }
  ],
  totals: {}
};
const cell = (row, col, cost) => ({ row, col, tokens: TOKENS, cost_usd: cost, records: 1, done: 1, unpriced_events: 0 });
const PAIR = {
  by: ['teammate', 'project'],
  row_keys: ['opus', 'sonnet'],
  col_keys: [PROJECT, OTHER],
  cells: [cell('opus', PROJECT, 1), cell('opus', OTHER, 2), cell('sonnet', OTHER, 3)]
};
const INVOCATION_PAIR = {
  by: ['requested', 'outcome'],
  row_keys: ['opus'],
  col_keys: ['spawned', 'refused'],
  cells: [{ row: 'opus', col: 'spawned', count: 4 }, { row: 'opus', col: 'refused', count: 1 }]
};
const EMPTY_SERIES = { ...SERIES, buckets: [], series: [] };
const EMPTY_PAIR = { ...PAIR, row_keys: [], col_keys: [], cells: [] };

const SNAPSHOT = { filter_options: { projects: [PROJECT, OTHER], teammates: ['opus', 'sonnet'] } };
const recorded = (calls, responses, call) => calls.push(call) && responses[call.route];
const answer = (calls, responses) => route => async (params, signal) => recorded(calls, responses, { route, params, signal });
const fakeApi = (calls, responses) => Object.fromEntries(['series', 'breakdown', 'invocations'].map(route => [route, answer(calls, responses)(route)]));
const collector = list => item => list.push(item);

function fakeContext(search, responses = {}) {
  const log = { calls: [], settings: [], toasts: [] };
  const ctx = {
    state: stateOf(search),
    snapshot: SNAPSHOT,
    api: fakeApi(log.calls, responses),
    setSettings: collector(log.settings),
    toast: collector(log.toasts)
  };
  return { ctx, ...log };
}

const routeFor = search => requestOf(pivotOf(stateOf(search)), stateOf(search), NOW);
const routeSummary = search => [routeFor(search)[0], routeFor(search)[1].metric, routeFor(search)[1].bucket, routeFor(search)[1].by];

const routeCase = (search, expected) => () => assert.deepEqual(routeSummary(search), expected);

function eventRouteTests(metric) {
  test(`${metric} reads /api/series for a time bucket`, routeCase(`?metric=${metric}&rows=model&cols=bucket&bucket=1h`, ['series', metric, '1h', 'model']));
  test(`${metric} reads the 1-key breakdown for Time bucket All`, routeCase(`?metric=${metric}&rows=model&cols=bucket&bucket=all`, ['breakdown', undefined, undefined, 'model']));
  test(`${metric} reads the 2-key breakdown for 2 dimensions`, routeCase(`?metric=${metric}&rows=model&cols=phase&bucket=1d`, ['breakdown', undefined, undefined, 'model,phase']));
}

EVENT_METRICS.forEach(eventRouteTests);

test('invocations read the series, 1-key and 2-key modes of /api/invocations', () => {
  const [series, seriesParams] = routeFor('?metric=invocations&rows=requested&cols=bucket&bucket=1w');
  assert.deepEqual([series, seriesParams.mode, seriesParams.bucket, seriesParams.by], ['invocations', 'series', '1w', 'requested']);
  const [single, singleParams] = routeFor('?metric=invocations&rows=requested&cols=bucket&bucket=all');
  assert.deepEqual([single, singleParams.mode, singleParams.by], ['invocations', 'breakdown', 'requested']);
  const [pair, pairParams] = routeFor('?metric=invocations&rows=requested&cols=outcome');
  assert.deepEqual([pair, pairParams.mode, pairParams.by], ['invocations', 'breakdown', 'requested,outcome']);
});

test('the request carries the time window and only the filters valid for the route', () => {
  const search = '?metric=invocations&rows=requested&cols=outcome&filter=outcome:refused&filter=via:pane';
  const [, params] = routeFor(search);
  assert.deepEqual(params.filter, ['outcome:refused']);
  assert.equal(params.to, new Date(NOW).toISOString());
  const [, eventParams] = routeFor('?metric=cost&rows=model&cols=phase&filter=outcome:refused&filter=via:pane');
  assert.deepEqual(eventParams.filter, ['via:pane']);
});

const isNot = key => other => other !== key;

test('the columns of a metric are the time bucket and every other valid dimension', () => {
  assert.deepEqual(columnsFor('cost', 'model'), ['bucket', ...EVENT_DIMENSIONS.filter(isNot('model'))]);
  assert.deepEqual(columnsFor('invocations', 'outcome'), ['bucket', ...INVOCATION_DIMENSIONS.filter(isNot('outcome'))]);
});

test('events offer the time bucket and every other event dimension as columns', () => {
  assert.deepEqual(columnsFor('events', 'model'), ['bucket', ...EVENT_DIMENSIONS.filter(isNot('model'))]);
});

test('a metric change replaces an invalid row and column dimension', () => {
  const pairs = Object.fromEntries(settingPairs(stateOf('?metric=cost&rows=via&cols=effort'), 'metric', 'invocations'));
  assert.equal(pairs.metric, 'invocations');
  assert.ok(INVOCATION_DIMENSIONS.includes(pairs.rows));
  assert.notEqual(pairs.rows, 'via');
  assert.equal(pairs.cols, 'project');
  const back = Object.fromEntries(settingPairs(stateOf('?metric=invocations&rows=ran_as&cols=outcome'), 'metric', 'tokens'));
  assert.ok(EVENT_DIMENSIONS.includes(back.rows));
  assert.ok(EVENT_DIMENSIONS.includes(back.cols));
});

test('a metric change keeps a dimension that stays valid', () => {
  const pairs = Object.fromEntries(settingPairs(stateOf('?metric=cost&rows=model&cols=phase'), 'metric', 'invocations'));
  assert.deepEqual([pairs.rows, pairs.cols], ['model', 'phase']);
});

test('events keep a dimension column', () => {
  const pairs = Object.fromEntries(settingPairs(stateOf('?metric=cost&rows=model&cols=phase'), 'metric', 'events'));
  assert.equal(pairs.cols, 'phase');
});

test('a row that equals the column moves the column to another dimension', () => {
  const pairs = Object.fromEntries(settingPairs(stateOf('?metric=cost&rows=model&cols=project'), 'rows', 'project'));
  assert.equal(pairs.rows, 'project');
  assert.notEqual(pairs.cols, 'project');
  assert.ok(columnsFor('cost', 'project').includes(pairs.cols));
});

test('an invalid URL value falls back to a valid pivot', () => {
  const pivot = pivotOf(stateOf('?metric=nope&rows=outcome&cols=nope&bucket=2m&plot=pie'));
  assert.deepEqual(pivot, { metric: 'cost', rows: 'teammate', cols: 'project', bucket: 'all', plot: 'table' });
});

const optionValues = (html, id) => [...html.match(new RegExp(`<select[^>]*id="${id}"[^>]*>(.*?)</select>`, 's'))[1].matchAll(/value="([^"]*)"/g)].map(match => match[1]);

test('the selects offer only the dimensions valid for the metric', async () => {
  const { ctx } = fakeContext('?view=explore&metric=invocations&rows=requested&cols=outcome', { invocations: INVOCATION_PAIR });
  const html = explore.render(await explore.load(ctx), ctx);
  assert.deepEqual(optionValues(html, 'explore-rows'), INVOCATION_DIMENSIONS);
  assert.deepEqual(optionValues(html, 'explore-cols'), columnsFor('invocations', 'requested'));
  assert.deepEqual(optionValues(html, 'explore-metric'), METRICS.map(([id]) => id));
  const events = fakeContext('?view=explore&metric=events&rows=model&cols=bucket&bucket=1d', { series: SERIES });
  const eventsHtml = explore.render(await explore.load(events.ctx), events.ctx);
  assert.deepEqual(optionValues(eventsHtml, 'explore-cols'), columnsFor('cost', 'model'));
});

test('a select change writes the whole valid pivot through setSettings', () => {
  const { ctx, settings } = fakeContext('?view=explore&metric=cost&rows=via&cols=effort');
  explore.actions.setting({ name: 'metric', value: 'invocations' }, ctx);
  const pairs = Object.fromEntries(settings[0]);
  assert.deepEqual(Object.keys(pairs).sort(), ['bucket', 'cols', 'metric', 'plot', 'rows']);
  assert.deepEqual([pairs.metric, pairs.cols], ['invocations', 'project']);
});

test('a plot button writes the plot setting', () => {
  const { ctx, settings } = fakeContext('?view=explore');
  explore.actions.plot({ dataset: { value: 'heat' } }, ctx);
  assert.deepEqual(settings, [[['plot', 'heat']]]);
});

test('the load passes the abort signal and returns the pivot with the response', async () => {
  const { ctx, calls } = fakeContext('?view=explore&metric=cost&rows=teammate&cols=project', { breakdown: PAIR });
  const signal = new AbortController().signal;
  const data = await explore.load(ctx, signal);
  assert.equal(calls[0].signal, signal);
  assert.equal(data.response, PAIR);
  assert.equal(data.pivot.cols, 'project');
});

const renderWith = async (search, responses) => {
  const { ctx } = fakeContext(search, responses);
  return explore.render(await explore.load(ctx), ctx);
};

test('the table has 1 column per bucket and a total column with the unpriced marker', async () => {
  const html = await renderWith('?view=explore&metric=cost&rows=teammate&cols=bucket&bucket=1d', { series: SERIES });
  assert.match(html, />Total</);
  assert.match(html, /2026-11-30/);
  assert.match(html, /\$4\.25\*/);
  assert.match(html, /data-filter="teammate" data-value="opus"/);
  assert.match(html, /data-sort="pivot"/);
});

test('the cost table has a cost share column of each row total', async () => {
  const html = await renderWith('?view=explore&metric=cost&rows=teammate&cols=bucket&bucket=all', { breakdown: SINGLE });
  assert.match(html, />Cost share</);
  assert.match(html, />45\.2%</);
  assert.match(html, />54\.8%</);
});

test('a token table has no cost share column', async () => {
  const html = await renderWith('?view=explore&metric=tokens&rows=teammate&cols=bucket&bucket=all', { breakdown: SINGLE });
  assert.doesNotMatch(html, /Cost share/);
});

test('the 2-key table shows a dash for a missing cell and sums the total', async () => {
  const html = await renderWith('?view=explore&metric=cost&rows=teammate&cols=project', { breakdown: PAIR });
  assert.match(html, /\$3\.00/);
  assert.doesNotMatch(html, /\$0\.00/);
  assert.match(html, /<td class="number">—<\/td>/);
  assert.match(html, /multi-herdr/);
});

const headLabels = html => [...html.matchAll(/data-sort="pivot" data-index="\d+"[^>]*>([^<]*)</g)].map(match => match[1]);

test('the table puts Total and Cost share right after the row label', async () => {
  const html = await renderWith('?view=explore&metric=cost&rows=teammate&cols=project', { breakdown: PAIR });
  assert.deepEqual(headLabels(html), ['Teammate', 'Total', 'Cost share', 'multi-herdr', 'miner']);
});

test('the row label is clipped and keeps its full name in a tip', async () => {
  const html = await renderWith('?view=explore&metric=cost&rows=teammate&cols=project', { breakdown: PAIR });
  assert.match(html, /<span class="clip" data-tip="opus">opus<\/span>/);
});

test('the pivot controls, the plot toggle and the result share 1 card', async () => {
  const html = await renderWith('?view=explore&metric=cost&rows=teammate&cols=project', { breakdown: PAIR });
  assert.equal(html.split('<section class="card').length - 1, 1);
  assert.doesNotMatch(html, /Pivot builder|>Results</);
  assert.match(html, /<div class="pivot-toolbar"><div class="lineup pivot-controls">.*Export CSV<\/button><\/div><div class="segmented" role="group" aria-label="Plot mode">/s);
});

test('the token metrics read the token classes of a breakdown row', async () => {
  const fresh = await renderWith('?view=explore&metric=fresh&rows=teammate&cols=bucket&bucket=all', { breakdown: SINGLE });
  assert.match(fresh, />6</);
  const tokens = await renderWith('?view=explore&metric=tokens&rows=teammate&cols=bucket&bucket=all', { breakdown: SINGLE });
  assert.match(tokens, />546</);
});

const withEvents = (row, events) => ({ ...row, events });

test('events with Time bucket All read the events of each breakdown row', async () => {
  const single = { ...SINGLE, rows: [withEvents(SINGLE.rows[0], 7), withEvents(SINGLE.rows[1], 11)] };
  const html = await renderWith('?view=explore&metric=events&rows=teammate&cols=bucket&bucket=all', { breakdown: single });
  assert.match(html, />All</);
  assert.match(html, />7</);
  assert.match(html, />11</);
});

test('events by 2 dimensions read the events of each breakdown cell', async () => {
  const pair = { ...PAIR, cells: [withEvents(PAIR.cells[0], 13), withEvents(PAIR.cells[1], 17), withEvents(PAIR.cells[2], 19)] };
  const html = await renderWith('?view=explore&metric=events&rows=teammate&cols=project', { breakdown: pair });
  assert.match(html, />13</);
  assert.match(html, />30</);
  assert.match(html, />19</);
});

test('each plot mode draws marks that cross-filter', async () => {
  const base = '?view=explore&metric=cost&rows=teammate&cols=project';
  const bars = await renderWith(`${base}&plot=bars`, { breakdown: PAIR });
  assert.match(bars, /<rect[^>]*data-filter="project"/);
  const lines = await renderWith('?view=explore&metric=cost&rows=model&cols=bucket&bucket=1d&plot=lines', { series: SERIES });
  assert.match(lines, /<circle[^>]*data-filter="model"/);
  const heat = await renderWith(`${base}&plot=heat`, { breakdown: PAIR });
  assert.match(heat, /data-filter="teammate" data-value="opus"/);
  const timeBars = await renderWith('?view=explore&metric=cost&rows=model&cols=bucket&bucket=1d&plot=bars', { series: SERIES });
  assert.match(timeBars, /<rect[^>]*data-filter="model" data-value="sonnet"/);
});

test('the pressed plot button matches the plot setting', async () => {
  const html = await renderWith('?view=explore&plot=heat', { breakdown: PAIR });
  assert.match(html, /data-value="heat" aria-pressed="true"/);
  assert.match(html, /data-value="table" aria-pressed="false"/);
});

test('Lines is disabled and falls back to bars when the columns are not time', async () => {
  assert.equal(pivotOf(stateOf('?view=explore&cols=project&plot=lines')).plot, 'bars');
  const html = await renderWith('?view=explore&cols=project&plot=lines', { breakdown: PAIR });
  assert.match(html, /data-value="lines" aria-pressed="false" disabled title="Lines need Columns = Time bucket"/);
  assert.match(html, /data-value="bars" aria-pressed="true"/);
});

test('Lines stays enabled when the columns are time buckets', () => {
  assert.equal(pivotOf(stateOf('?view=explore&cols=bucket&bucket=1d&plot=lines')).plot, 'lines');
});

const EMPTY_NOTE = /No records in this selection\./;
const HOSTILE = { ...PAIR, row_keys: ['<b>x</b>'], cells: [cell('<b>x</b>', PROJECT, 1)] };

const matchCase = (search, responses, pattern) => async () => assert.match(await renderWith(search, responses), pattern);
const noMatchCase = (search, responses, pattern) => async () => assert.doesNotMatch(await renderWith(search, responses), pattern);

function emptyPlotTests(plot) {
  test(`an empty 2-key result shows the empty note in plot ${plot}`, matchCase(`?view=explore&plot=${plot}`, { breakdown: EMPTY_PAIR }, EMPTY_NOTE));
  test(`an empty series shows the empty note in plot ${plot}`, matchCase(`?view=explore&cols=bucket&bucket=1h&plot=${plot}`, { series: EMPTY_SERIES }, EMPTY_NOTE));
}

function safePlotTests(plot) {
  test(`plot ${plot} escapes every value`, noMatchCase(`?view=explore&plot=${plot}`, { breakdown: HOSTILE }, /<b>x/));
  test(`plot ${plot} has no inline style`, noMatchCase(`?view=explore&plot=${plot}`, { breakdown: HOSTILE }, /style=/));
}

const PLOT_MODES = ['table', 'bars', 'lines', 'heat'];
PLOT_MODES.forEach(emptyPlotTests);
PLOT_MODES.forEach(safePlotTests);

test('a CSV field is quoted only when it holds a quote, a comma or a line break', () => {
  assert.equal(csvField('plain'), 'plain');
  assert.equal(csvField('a,b'), '"a,b"');
  assert.equal(csvField('say "hi"'), '"say ""hi"""');
  assert.equal(csvField('line\nbreak'), '"line\nbreak"');
  assert.equal(csvField('cr\rhere'), '"cr\rhere"');
  assert.equal(csvField(4.25), '4.25');
  assert.equal(csvField(null), '');
});

test('CSV records end with CRLF', () => {
  assert.equal(csvText([['a', 'b'], ['1', 'x,y']]), 'a,b\r\n1,"x,y"\r\n');
});

test('the CSV file has the header, the table rows in table order and the totals', async () => {
  const { ctx } = fakeContext('?view=explore&metric=cost&rows=teammate&cols=project');
  ctx.state.sorts = { pivot: { index: 4, direction: -1 } };
  const file = csvFile({ pivot: pivotOf(ctx.state), response: PAIR }, ctx);
  assert.equal(file.name, 'horch-telemetry-cost-teammate-project.csv');
  assert.equal(file.rows, 2);
  assert.equal(file.text, `Teammate,multi-herdr,miner,Total\r\nsonnet,0,3,3\r\nopus,1,2,3\r\n`);
});

test('the CSV of a time bucket uses the bucket timestamps as columns', () => {
  const { ctx } = fakeContext('?view=explore&metric=cost&rows=teammate&cols=bucket&bucket=1d');
  const file = csvFile({ pivot: pivotOf(ctx.state), response: SERIES }, ctx);
  assert.equal(file.name, 'horch-telemetry-cost-teammate-bucket.csv');
  assert.equal(file.text, 'Teammate,2026-11-30T00:00:00Z,2026-12-01T00:00:00Z,Total\r\nopus,1.5,2,3.5\r\nsonnet,0,4.25,4.25\r\n');
});

test('the CSV quotes a dimension value with a comma, a quote or a newline', () => {
  const { ctx } = fakeContext('?view=explore&metric=cost&rows=plan&cols=bucket&bucket=all');
  const response = { ...SINGLE, rows: [{ ...SINGLE.rows[0], key: 'a "b",\nc' }] };
  const file = csvFile({ pivot: pivotOf(ctx.state), response }, ctx);
  assert.equal(file.text, 'Plan,All,Total\r\n"a ""b"",\nc",3.5,3.5\r\n');
});

test('the CSV of an empty result has only the header', () => {
  const { ctx } = fakeContext('?view=explore&metric=cost&rows=teammate&cols=project');
  const file = csvFile({ pivot: pivotOf(ctx.state), response: EMPTY_PAIR }, ctx);
  assert.equal(file.rows, 0);
  assert.equal(file.text, 'Teammate,Total\r\n');
});

function clickRecorder(clicked) {
  return { click() { clicked.push({ href: this.href, download: this.download }); } };
}

const fakeDocument = clicked => ({ createElement: () => clickRecorder(clicked), defaultView: { setTimeout: run => run() } });

const keepBlob = seen => blob => Object.assign(seen, { blob }) && 'blob:x';
const keepRevoked = seen => url => Object.assign(seen, { revoked: url });
const fakeUrls = seen => ({ createObjectURL: keepBlob(seen), revokeObjectURL: keepRevoked(seen) });

async function withUrls(urls, run) {
  const saved = { createObjectURL: URL.createObjectURL, revokeObjectURL: URL.revokeObjectURL };
  Object.assign(URL, urls);
  try {
    await run();
  } finally {
    Object.assign(URL, saved);
  }
}

async function exportPair() {
  const { ctx, toasts } = fakeContext('?view=explore&metric=cost&rows=teammate&cols=project', { breakdown: PAIR });
  const seen = { clicked: [] };
  await withUrls(fakeUrls(seen), () => explore.actions.export({ ownerDocument: fakeDocument(seen.clicked) }, ctx));
  return { ...seen, toasts };
}

test('the export action clicks a download link with the file name', async () => {
  const seen = await exportPair();
  assert.deepEqual(seen.clicked, [{ href: 'blob:x', download: 'horch-telemetry-cost-teammate-project.csv' }]);
  assert.equal(seen.revoked, 'blob:x');
});

test('the exported file holds the CSV rows of the table', async () => {
  const seen = await exportPair();
  assert.equal(await seen.blob.text(), `Teammate,multi-herdr,miner,Total\r\nopus,1,2,3\r\nsonnet,0,3,3\r\n`);
});

test('the export toast names the row count and the byte size', async () => {
  const seen = await exportPair();
  assert.match(seen.toasts[0], new RegExp(`2 rows · ${seen.blob.size} bytes`));
});

test('a failed export shows the error in a toast', async () => {
  const { ctx, toasts } = fakeContext('?view=explore');
  ctx.api.breakdown = async () => { throw new Error('HTTP 500'); };
  await explore.actions.export({ ownerDocument: {} }, ctx);
  assert.match(toasts[0], /Export failed: HTTP 500/);
});

const HOURS = Array.from({ length: 100 }, (_, i) => new Date(Date.parse('2026-11-27T00:00:00Z') + i * 3600000).toISOString());
const WIDE = { ...SERIES, bucket: '1h', buckets: HOURS, series: [{ key: 'opus', values: HOURS.map(() => 1), total: 100, unpriced_events: 0 }] };
const headCount = html => (html.match(/<th scope="col"/g) ?? []).length;

test('a table with more than 48 time columns shows the newest 48 and says so', async () => {
  const html = await renderWith('?view=explore&metric=tokens&rows=teammate&cols=bucket&bucket=1h', { series: { ...WIDE, metric: 'tokens' } });
  assert.equal(headCount(html), 1 + 48 + 1);
  assert.match(html, /Showing the newest 48 of 100 time columns/);
  assert.match(html, />100</);
});

test('a table with 48 time columns or fewer has no column note', async () => {
  const html = await renderWith('?view=explore&metric=cost&rows=teammate&cols=bucket&bucket=1d', { series: SERIES });
  assert.doesNotMatch(html, /Showing the newest/);
});

test('the CSV rows use the project base names of the table', () => {
  const { ctx } = fakeContext('?view=explore&metric=cost&rows=project&cols=bucket&bucket=all');
  const response = { ...SINGLE, rows: [{ ...SINGLE.rows[0], key: PROJECT }] };
  assert.equal(csvFile({ pivot: pivotOf(ctx.state), response }, ctx).text, 'Project,All,Total\r\nmulti-herdr,3.5,3.5\r\n');
});

test('the explore heading shows the selected range', async () => {
  const html = await renderWith('?view=explore&from=2026-11-02T00:00:00Z&to=2026-12-01T18:00:00Z', { breakdown: PAIR });
  assert.match(html.split('<div class="stack">')[0], /Nov 2 – Dec 1 · UTC/);
});

test('the Export CSV button uses the outline style', async () => {
  const html = await renderWith('?view=explore', { breakdown: PAIR });
  assert.match(html, /<button data-action="export">Export CSV<\/button>/);
});
