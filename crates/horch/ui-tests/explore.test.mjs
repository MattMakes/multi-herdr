import assert from 'node:assert/strict';
import { test } from 'node:test';
import explore, {
  EVENT_DIMENSIONS, INVOCATION_DIMENSIONS, METRICS, columnsFor, csvField, csvFile, csvText, pivotOf, requestOf, settingPairs
} from '../ui/views/explore.js';
import * as state from '../ui/state.js';

const NOW = Date.parse('2026-12-01T18:00:00Z');
const PROJECT = '/Users/seed/repo/multi-herdr';
const OTHER = '/Users/seed/games/miner';
const EVENT_METRICS = ['cost', 'tokens', 'fresh', 'cache_read', 'output'];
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

function fakeContext(search, responses = {}) {
  const calls = [];
  const settings = [];
  const toasts = [];
  const answer = route => async (params, signal) => {
    calls.push({ route, params, signal });
    return responses[route];
  };
  const ctx = {
    state: stateOf(search),
    snapshot: { filter_options: { projects: [PROJECT, OTHER], teammates: ['opus', 'sonnet'] } },
    api: { series: answer('series'), breakdown: answer('breakdown'), invocations: answer('invocations') },
    setSettings: pairs => settings.push(pairs),
    toast: message => toasts.push(message)
  };
  return { ctx, calls, settings, toasts };
}

const routeFor = search => requestOf(pivotOf(stateOf(search)), stateOf(search), NOW);

test('each event metric reads /api/series for a time bucket', () => {
  for (const metric of EVENT_METRICS) {
    const [route, params] = routeFor(`?metric=${metric}&rows=model&cols=bucket&bucket=1h`);
    assert.equal(route, 'series', metric);
    assert.equal(params.metric, metric);
    assert.equal(params.bucket, '1h');
    assert.equal(params.by, 'model');
  }
});

test('each event metric reads the 1-key breakdown for Time bucket All', () => {
  for (const metric of EVENT_METRICS) {
    const [route, params] = routeFor(`?metric=${metric}&rows=model&cols=bucket&bucket=all`);
    assert.equal(route, 'breakdown', metric);
    assert.equal(params.by, 'model');
    assert.equal(params.metric, undefined);
  }
});

test('each event metric reads the 2-key breakdown for 2 dimensions', () => {
  for (const metric of EVENT_METRICS) {
    const [route, params] = routeFor(`?metric=${metric}&rows=model&cols=phase&bucket=1d`);
    assert.equal(route, 'breakdown', metric);
    assert.equal(params.by, 'model,phase');
  }
});

test('events read /api/series for a time bucket and for Time bucket All', () => {
  const [bucketed, bucketParams] = routeFor('?metric=events&rows=model&cols=bucket&bucket=5m');
  assert.equal(bucketed, 'series');
  assert.deepEqual([bucketParams.metric, bucketParams.bucket], ['events', '5m']);
  const [all, allParams] = routeFor('?metric=events&rows=model&cols=bucket&bucket=all');
  assert.equal(all, 'series');
  assert.deepEqual([allParams.metric, allParams.bucket, allParams.by], ['events', 'auto', 'model']);
});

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

test('the columns of a metric are the time bucket and every other valid dimension', () => {
  assert.deepEqual(columnsFor('cost', 'model'), ['bucket', ...EVENT_DIMENSIONS.filter(key => key !== 'model')]);
  assert.deepEqual(columnsFor('invocations', 'outcome'), ['bucket', ...INVOCATION_DIMENSIONS.filter(key => key !== 'outcome')]);
  assert.deepEqual(columnsFor('events', 'model'), ['bucket']);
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

test('events reset a dimension column to the time bucket', () => {
  const pairs = Object.fromEntries(settingPairs(stateOf('?metric=cost&rows=model&cols=phase'), 'metric', 'events'));
  assert.equal(pairs.cols, 'bucket');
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
  assert.deepEqual(optionValues(eventsHtml, 'explore-cols'), ['bucket']);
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

test('the 2-key table fills a missing cell with 0 and sums the total', async () => {
  const html = await renderWith('?view=explore&metric=cost&rows=teammate&cols=project', { breakdown: PAIR });
  assert.match(html, /\$3\.00/);
  assert.match(html, /\$0\.00/);
  assert.match(html, /multi-herdr/);
});

test('the token metrics read the token classes of a breakdown row', async () => {
  const fresh = await renderWith('?view=explore&metric=fresh&rows=teammate&cols=bucket&bucket=all', { breakdown: SINGLE });
  assert.match(fresh, />6</);
  const tokens = await renderWith('?view=explore&metric=tokens&rows=teammate&cols=bucket&bucket=all', { breakdown: SINGLE });
  assert.match(tokens, />546</);
});

test('events with Time bucket All show each series total', async () => {
  const html = await renderWith('?view=explore&metric=events&rows=teammate&cols=bucket&bucket=all', { series: { ...SERIES, metric: 'events', series: [{ key: 'opus', values: [3, 4], total: 7, unpriced_events: 0 }] } });
  assert.match(html, />All</);
  assert.match(html, />7</);
});

test('each plot mode draws marks that cross-filter', async () => {
  const base = '?view=explore&metric=cost&rows=teammate&cols=project';
  const bars = await renderWith(`${base}&plot=bars`, { breakdown: PAIR });
  assert.match(bars, /<rect[^>]*data-filter="project"/);
  const lines = await renderWith(`${base}&plot=lines`, { breakdown: PAIR });
  assert.match(lines, /<circle[^>]*data-filter="project"/);
  const heat = await renderWith(`${base}&plot=heat`, { breakdown: PAIR });
  assert.match(heat, /data-filter="teammate" data-value="opus"/);
  const timeBars = await renderWith('?view=explore&metric=cost&rows=model&cols=bucket&bucket=1d&plot=bars', { series: SERIES });
  assert.match(timeBars, /<rect[^>]*data-filter="model" data-value="sonnet"/);
});

test('the pressed plot button matches the plot setting', async () => {
  const html = await renderWith('?view=explore&plot=lines', { breakdown: PAIR });
  assert.match(html, /data-value="lines" aria-pressed="true"/);
  assert.match(html, /data-value="table" aria-pressed="false"/);
});

test('an empty result shows the empty note in every plot mode', async () => {
  for (const plot of ['table', 'bars', 'lines', 'heat']) {
    const pair = await renderWith(`?view=explore&plot=${plot}`, { breakdown: EMPTY_PAIR });
    assert.match(pair, /No records in this selection\./, plot);
    const series = await renderWith(`?view=explore&cols=bucket&bucket=1h&plot=${plot}`, { series: EMPTY_SERIES });
    assert.match(series, /No records in this selection\./, plot);
  }
});

test('the view escapes every value and has no inline style', async () => {
  const hostile = { ...PAIR, row_keys: ['<b>x</b>'], cells: [cell('<b>x</b>', PROJECT, 1)] };
  for (const plot of ['table', 'bars', 'lines', 'heat']) {
    const html = await renderWith(`?view=explore&plot=${plot}`, { breakdown: hostile });
    assert.doesNotMatch(html, /<b>x/, plot);
    assert.doesNotMatch(html, /style=/, plot);
  }
});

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
  ctx.state.sorts = { pivot: { index: 2, direction: -1 } };
  const file = csvFile({ pivot: pivotOf(ctx.state), response: PAIR }, ctx);
  assert.equal(file.name, 'horch-telemetry-cost-teammate-project.csv');
  assert.equal(file.rows, 2);
  assert.equal(file.text, `Teammate,${PROJECT},${OTHER},Total\r\nsonnet,0,3,3\r\nopus,1,2,3\r\n`);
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

test('the export action downloads the CSV and shows the row count and size', async () => {
  const { ctx, toasts } = fakeContext('?view=explore&metric=cost&rows=teammate&cols=project', { breakdown: PAIR });
  const clicked = [];
  const doc = { createElement: () => ({ click() { clicked.push({ href: this.href, download: this.download }); } }), defaultView: { setTimeout: run => run() } };
  const urls = { createObjectURL: blob => { urls.blob = blob; return 'blob:x'; }, revokeObjectURL: url => { urls.revoked = url; } };
  const saved = globalThis.URL.createObjectURL;
  const savedRevoke = globalThis.URL.revokeObjectURL;
  Object.assign(globalThis.URL, urls);
  try {
    await explore.actions.export({ ownerDocument: doc }, ctx);
  } finally {
    Object.assign(globalThis.URL, { createObjectURL: saved, revokeObjectURL: savedRevoke });
  }
  assert.deepEqual(clicked, [{ href: 'blob:x', download: 'horch-telemetry-cost-teammate-project.csv' }]);
  assert.equal(urls.revoked, 'blob:x');
  assert.equal(await urls.blob.text(), `Teammate,${PROJECT},${OTHER},Total\r\nopus,1,2,3\r\nsonnet,0,3,3\r\n`);
  assert.match(toasts[0], /2 rows/);
  assert.match(toasts[0], new RegExp(`${urls.blob.size} bytes`));
});

test('a failed export shows the error in a toast', async () => {
  const { ctx, toasts } = fakeContext('?view=explore');
  ctx.api.breakdown = async () => { throw new Error('HTTP 500'); };
  await explore.actions.export({ ownerDocument: {} }, ctx);
  assert.match(toasts[0], /Export failed: HTTP 500/);
});
