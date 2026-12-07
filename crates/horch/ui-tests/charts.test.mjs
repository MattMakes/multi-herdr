import assert from 'node:assert/strict';
import { test } from 'node:test';
import * as charts from '../ui/charts.js';
import * as format from '../ui/format.js';
import * as tables from '../ui/tables.js';

const HOSTILE = '<script>alert("x")</script>';
const DAY = 86400000;
const NOW = Date.parse('2026-12-01T18:00:00Z');
const iso = time => new Date(time).toISOString();
const days = count => Array.from({ length: count }, (_, i) => iso(Date.parse('2026-11-01T00:00:00Z') + i * DAY));
const count = (markup, pattern) => (markup.match(pattern) ?? []).length;

function assertClean(markup) {
  assert.equal(typeof markup, 'string');
  assert.doesNotMatch(markup, /NaN|Infinity|undefined|\[object/);
  assert.doesNotMatch(markup, /<script|\sstyle=|\son[a-z]+=/i);
}

const MARK_ATTRIBUTES = ['tabindex="0"', 'data-tip="', 'aria-label="'];
const isIncomplete = ([tag]) => !MARK_ATTRIBUTES.every(attribute => tag.includes(attribute));

function assertActionableMarks(markup) {
  const marks = markup.matchAll(/<(?:path|rect|circle|g|text)\b[^>]*data-(?:filter|session|teammate-drawer)=[^>]*>/g);
  assert.deepEqual([...marks].filter(isIncomplete), []);
}

const seriesOf = (groups, buckets, value) => ({
  metric: 'cost', bucket: '1d', buckets: days(buckets),
  series: groups.map((key, i) => ({ key, values: days(buckets).map((_, j) => value(i, j)), total: 1, unpriced_events: 0 }))
});
const NORMAL_SERIES = seriesOf(['opus', 'sonnet'], 5, (i, j) => 1 + i + j);
const EMPTY_SERIES = { metric: 'cost', bucket: '1d', buckets: [], series: [] };
const ONE_POINT_SERIES = seriesOf(['opus'], 1, () => 2);
const ZERO_SERIES = seriesOf(['opus', 'sonnet'], 4, () => 0);
const WIDE_SERIES = seriesOf(Array.from({ length: 25 }, (_, i) => `mate-${i}`), 3, (i, j) => i + j);
const GAP_SERIES = { ...EMPTY_SERIES, buckets: days(3), series: [{ key: 'opus', values: [1, null] }] };

const WINDOW = { name: '7d', minutes: 10080, scope_model: null, used: 0.79, resets_at: iso(NOW + 2 * DAY) };
const HISTORY = [
  { ts: iso(NOW - 4 * DAY), pool: 'claude', window: '7d', scope_model: null, used: 0.2, source: 'get_usage' },
  { ts: iso(NOW - 2 * DAY), pool: 'claude', window: '7d', scope_model: null, used: 0.5, source: 'get_usage' },
  { ts: iso(NOW - DAY), pool: 'claude', window: '7d', scope_model: null, used: 0.79, source: 'manual', action: 'set' }
];
const burn = (window, entries = HISTORY, pool = 'claude') => charts.burnChart({ pool, window, entries, now: NOW });

const session = (id, start, minutes, extra = {}) => ({
  record_id: id, role: `${id}-1`, teammate: 'opus', started_at: start, minutes, cost_usd: 2, unpriced_events: 0, ...extra
});
const turn = (index, extra = {}) => ({
  index, subagent: false, cost_usd: 0.1, cumulative_cost_usd: index * 0.1, context_tokens: index * 1000,
  ts: iso(NOW + index * 60000), unpriced: false,
  tokens: { input: 10, cache_write_5m: 5, cache_write_1h: 7, cache_read: 100, output: 40, reasoning: 20 }, ...extra
});
const TURNS = [turn(1), turn(2, { subagent: true, context_tokens: 999 }), turn(3)];
const CONTEXT = { current_tokens: 3000, threshold: 300000, compactions: [{ at: iso(NOW + 150000), pre_tokens: 9000, post_tokens: 100 }] };
const LINKS = [
  { requested: 'opus', target: 'opus', outcome: 'spawned', count: 8 },
  { requested: 'opus', target: 'codex-sol', outcome: 'substituted', count: 2 },
  { requested: 'sonnet', target: 'refused', outcome: 'refused', count: 1 }
];
const rhythm = value => ({
  weekdays: ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'],
  hours: Array.from({ length: 24 }, (_, i) => String(i).padStart(2, '0')),
  counts: Array.from({ length: 7 }, () => Array(24).fill(value))
});
const PIVOT = {
  by: ['teammate', 'project'], row_keys: ['opus', 'sonnet'], col_keys: ['/x/a'],
  cells: [{ row: 'opus', col: '/x/a', cost_usd: 4, records: 2, unpriced_events: 1 }]
};

const CASES = {
  streamGraph: {
    draw: data => charts.streamGraph(data, { key: 'teammate' }),
    inputs: { normal: NORMAL_SERIES, empty: EMPTY_SERIES, 'one point': ONE_POINT_SERIES, zeros: ZERO_SERIES, 'many groups': WIDE_SERIES, gaps: GAP_SERIES }
  },
  stackedBars: {
    draw: data => charts.stackedBars(data, { key: 'teammate' }),
    inputs: { normal: NORMAL_SERIES, empty: EMPTY_SERIES, 'one point': ONE_POINT_SERIES, zeros: ZERO_SERIES, 'many groups': WIDE_SERIES, gaps: GAP_SERIES, pivot: PIVOT }
  },
  lineChart: {
    draw: data => charts.lineChart(data, { key: 'teammate', endLabels: true }),
    inputs: { normal: NORMAL_SERIES, empty: EMPTY_SERIES, 'one point': ONE_POINT_SERIES, zeros: ZERO_SERIES, 'many groups': WIDE_SERIES, gaps: GAP_SERIES, pivot: PIVOT }
  },
  heatMap: {
    draw: data => charts.heatMap(data, { key: 'teammate' }),
    inputs: { normal: PIVOT, empty: { row_keys: [], col_keys: [], cells: [] }, 'one point': { ...PIVOT, row_keys: ['opus'] }, series: NORMAL_SERIES, zeros: ZERO_SERIES }
  },
  rhythmHeat: {
    draw: charts.rhythmHeat,
    inputs: { normal: rhythm(3), empty: { weekdays: [], hours: [], counts: [] }, 'one point': { ...rhythm(0), counts: [[4]] }, zeros: rhythm(0) }
  },
  spendCalendar: {
    draw: charts.spendCalendar,
    inputs: { normal: seriesOf(['a'], 35, (_, j) => j), empty: EMPTY_SERIES, 'one point': ONE_POINT_SERIES, zeros: ZERO_SERIES, long: seriesOf(['a'], 36, () => 1) }
  },
  flowChart: {
    draw: links => charts.flowChart({ links }),
    inputs: { normal: LINKS, empty: [], 'one point': LINKS.slice(0, 1), zeros: [{ ...LINKS[0], count: 0 }], 'many groups': Array.from({ length: 25 }, (_, i) => ({ requested: `m${i}`, target: `m${i}`, outcome: 'spawned', count: 1 })) }
  },
  burnChart: {
    draw: ({ window, entries }) => burn(window, entries),
    inputs: {
      normal: { window: WINDOW, entries: HISTORY }, empty: { window: WINDOW, entries: [] }, 'one point': { window: WINDOW, entries: HISTORY.slice(0, 1) },
      'past reset': { window: { ...WINDOW, resets_at: iso(NOW - DAY) }, entries: HISTORY }, 'no reset': { window: { ...WINDOW, resets_at: null }, entries: HISTORY },
      'no minutes': { window: { ...WINDOW, minutes: 0 }, entries: HISTORY }, 'just started': { window: { ...WINDOW, resets_at: iso(NOW + 7 * DAY) }, entries: [] },
      zeros: { window: { ...WINDOW, used: 0 }, entries: [] }, full: { window: { ...WINDOW, used: 1 }, entries: HISTORY }
    }
  },
  timeline: {
    draw: rows => charts.timeline(rows, '2026-12-01'),
    inputs: { normal: [session('a', '2026-12-01T10:00:00Z', 30), session('b', '2026-12-01T11:00:00Z', 90)], empty: [], 'one point': [session('a', '2026-12-01T10:00:00Z', 0)], zeros: [session('a', '2026-12-01T10:00:00Z', 0, { cost_usd: 0 })] }
  },
  brushContour: {
    draw: data => charts.brushContour(data, { from: NOW - 35 * DAY, to: NOW, selection: [NOW - DAY, NOW] }),
    inputs: { normal: NORMAL_SERIES, empty: EMPTY_SERIES, 'one point': ONE_POINT_SERIES, zeros: ZERO_SERIES }
  },
  turnTokens: { draw: charts.turnTokens, inputs: { normal: TURNS, empty: [], 'one point': TURNS.slice(0, 1) } },
  cumulativeCost: { draw: charts.cumulativeCost, inputs: { normal: TURNS, empty: [], 'one point': TURNS.slice(0, 1) } },
  contextSize: {
    draw: ({ turns, context }) => charts.contextSize(turns, context),
    inputs: {
      normal: { turns: TURNS, context: CONTEXT }, empty: { turns: [], context: CONTEXT }, 'one point': { turns: TURNS.slice(0, 1), context: CONTEXT },
      'null context': { turns: TURNS, context: null }, 'no threshold': { turns: TURNS, context: { current_tokens: null, threshold: null } },
      'subagents only': { turns: [TURNS[1]], context: CONTEXT }
    }
  },
  tickTiming: {
    draw: charts.tickTiming,
    inputs: { normal: [{ ts: iso(NOW), total_ms: 14, phases: { read: 4, build: 3 } }, { ts: iso(NOW + 2000), total_ms: 10, phases: {} }], empty: [], 'one point': [{ ts: iso(NOW), total_ms: 14 }] }
  },
  gauge: { draw: reading => charts.gauge('claude', reading), inputs: { normal: { used: 0.79, state: 'tight' }, empty: null, 'one point': { used: 0, state: 'ok' }, 'no used': { used: null, state: 'unknown' } } },
  sparkline: { draw: values => charts.sparkline(values, 'opus'), inputs: { normal: [1, 2, 3], empty: [], 'one point': [4], zeros: [0, 0] } },
  trendCard: { draw: values => charts.trendCard('opus', values, 3), inputs: { normal: [1, 2], empty: [], 'one point': [1] } },
  flowList: { draw: charts.flowList, inputs: { normal: LINKS, empty: [], 'one point': LINKS.slice(0, 1), zeros: [{ ...LINKS[0], count: 0 }] } },
  legend: { draw: groups => charts.legend(groups, { key: 'teammate' }), inputs: { normal: ['opus', 'sonnet'], empty: [], 'one point': ['opus'] } }
};

for (const [name, { draw, inputs }] of Object.entries(CASES)) {
  for (const [label, input] of Object.entries(inputs)) {
    test(`${name} draws ${label} input`, () => {
      const markup = draw(input);
      assertClean(markup);
      assertActionableMarks(markup);
    });
  }
}

const HOSTILE_CASES = {
  streamGraph: () => charts.streamGraph(seriesOf([HOSTILE], 2, () => 1), { key: 'teammate' }),
  stackedBars: () => charts.stackedBars(seriesOf([HOSTILE], 2, () => 1), { key: HOSTILE }),
  lineChart: () => charts.lineChart(seriesOf([HOSTILE], 2, () => 1), { endLabels: true }),
  heatMap: () => charts.heatMap({ ...PIVOT, row_keys: [HOSTILE], col_keys: [HOSTILE] }, { key: 'teammate' }),
  rhythmHeat: () => charts.rhythmHeat({ ...rhythm(1), weekdays: [HOSTILE] }),
  flowChart: () => charts.flowChart({ links: [{ requested: HOSTILE, target: HOSTILE, outcome: 'spawned', count: 1 }] }),
  burnChart: () => burn({ ...WINDOW, name: HOSTILE }, HISTORY, HOSTILE),
  timeline: () => charts.timeline([session(HOSTILE, '2026-12-01T10:00:00Z', 5, { teammate: HOSTILE })], '2026-12-01'),
  tickTiming: () => charts.tickTiming([{ ts: iso(NOW), total_ms: 1, phases: { [HOSTILE]: 1 } }]),
  gauge: () => charts.gauge(HOSTILE, { used: 0.1, state: HOSTILE }),
  sparkline: () => charts.sparkline([1], HOSTILE),
  trendCard: () => charts.trendCard(HOSTILE, [1], 1),
  flowList: () => charts.flowList([{ requested: 'a', target: HOSTILE, outcome: 'spawned', count: 1 }]),
  legend: () => charts.legend([HOSTILE], { key: 'teammate' }),
  table: () => tables.table(HOSTILE, [{ label: HOSTILE, value: row => row.a, live: HOSTILE }], [{ a: HOSTILE }], { rowId: row => row.a, rowAttrs: row => tables.rowFilter('teammate', row.a) }),
  badge: () => tables.badge(HOSTILE),
  emptyState: () => format.emptyState(HOSTILE)
};

for (const [name, draw] of Object.entries(HOSTILE_CASES)) {
  test(`${name} escapes a script label`, () => {
    const markup = draw();
    assertClean(markup);
    assert.match(markup, /&lt;script&gt;/);
  });
}

const EMPTY_DRAWINGS = {
  streamGraph: () => charts.streamGraph(EMPTY_SERIES, {}),
  flowChart: () => charts.flowChart({ links: [] })
};

for (const [name, draw] of Object.entries(EMPTY_DRAWINGS)) {
  test(`an empty ${name} shows the chart empty state`, () => assert.equal(draw(), format.emptyChart()));
}

test('a stream layer filters by its group and keeps 1 tip per bucket', () => {
  const markup = charts.streamGraph(NORMAL_SERIES, { key: 'teammate', roster: ['opus', 'sonnet'] });
  assert.equal(count(markup, /class="stream-layer"/g), 2);
  assert.match(markup, /data-filter="teammate" data-value="opus"/);
  const tips = JSON.parse(markup.match(/data-stream-tips="([^"]*)"/)[1].replaceAll('&quot;', '"'));
  assert.equal(tips.length, 5);
  assert.equal(tips[0], 'Nov 1 · opus · $1.00');
});

test('2 stream graphs on 1 page can use different gradient ids', () => {
  assert.match(charts.streamGraph(NORMAL_SERIES, { id: 'drawer' }), /url\(#drawer-0\)/);
});

const numberOf = match => Number(match[1]);
const captured = (markup, pattern) => [...markup.matchAll(pattern)].map(numberOf);
const evenBars = () => charts.stackedBars(seriesOf(['a', 'b'], 1, () => 5), {});
const baseName = path => path.split('/').at(-1);

test('stacked bars sum each bucket to the height of the tallest', () => {
  assert.deepEqual(captured(evenBars(), /<rect[^>]* height="([\d.]+)"/g), [149.5, 149.5]);
});

test('a pivot filters bars by column and lists row labels', () => {
  const markup = charts.stackedBars(PIVOT, { key: 'project', label: baseName });
  assert.match(markup, /data-filter="project" data-value="\/x\/a"/);
  assert.match(markup, />opus<\/text>/);
});

test('a label formatter changes the text and keeps the raw filter value', () => {
  const markup = charts.legend(['/x/multi-herdr'], { key: 'project', label: baseName });
  assert.match(markup, /data-value="\/x\/multi-herdr"/);
  assert.match(markup, /multi-herdr<\/button>/);
});

const ROSTER = Array.from({ length: 21 }, (_, i) => `mate-${i}`);
const rosterColor = name => format.colorClass(name, ROSTER);

test('21 teammates get 21 colors', () => assert.equal(new Set(ROSTER.map(rosterColor)).size, 21));

test('the roster order does not change a color', () => {
  assert.equal(rosterColor('mate-3'), format.colorClass('mate-3', ROSTER.toReversed()));
});

test('a teammate outside the roster keeps 1 color', () => {
  assert.match(rosterColor('not-in-roster'), /^c(?:1?\d|20)$/);
  assert.equal(rosterColor('not-in-roster'), format.colorClass('not-in-roster', []));
});

test('the position in a chart does not change a teammate color', () => {
  const roster = ['opus', 'sonnet'];
  const markup = charts.stackedBars(seriesOf(['sonnet', 'opus'], 1, () => 1), { key: 'teammate', roster });
  const expected = `<span class="swatch ${format.colorClass('opus', roster)}"></span>opus`;
  assert.ok(markup.includes(expected));
});

test('the last axis label stays inside the drawing', () => {
  assert.match(charts.lineChart(NORMAL_SERIES, {}), /<text x="800" y="212" text-anchor="end">Nov 5</);
});

test('small flow nodes keep their labels 16 units apart', () => {
  const links = [{ ...LINKS[0], count: 100 }, { ...LINKS[0], requested: 'a', count: 4 }, { ...LINKS[0], requested: 'b', count: 1 }];
  const [, second, third] = captured(charts.flowChart({ links }), /<text x="168" y="([\d.]+)"/g);
  assert.ok(third - second >= 16, `${third - second}`);
});

test('the gauge draws the used fraction and a dash without a signal', () => {
  assert.match(charts.gauge('claude', { used: 0.79, state: 'tight' }), /stroke="var\(--tight\)"[^>]*stroke-dasharray="79 100"/);
  assert.match(charts.gauge('claude', { used: 0.79, state: 'tight' }), />79%</);
  assert.match(charts.gauge('local', null), />—</);
  assert.match(charts.gauge('x', { used: 0.1, state: 'new-state' }), /var\(--unknown\)/);
});

test('the calendar shows 35 days and filters by date', () => {
  const markup = charts.spendCalendar(seriesOf(['a', 'b'], 36, () => 2));
  assert.equal(count(markup, /data-filter="date"/g), 35);
  assert.match(markup, /data-filter="date" data-value="2026-12-06"/);
  assert.match(markup, /2026-12-06 · \$4\.00/);
  assert.doesNotMatch(markup, /2026-11-01/);
});

test('a rhythm cell filters by hour and weekday', () => {
  const markup = charts.rhythmHeat(rhythm(2));
  assert.equal(count(markup, /<rect/g), 168);
  assert.match(markup, /data-filter="hour" data-value="9" data-weekday="1"/);
});

test('a series heat map filters by the series key', () => {
  assert.match(charts.heatMap(NORMAL_SERIES, { key: 'teammate' }), /data-filter="teammate" data-value="opus"/);
});

test('the flow separates teammates from outcomes', () => {
  const markup = charts.flowChart({ links: LINKS });
  assert.match(markup, /data-filter="requested" data-value="opus"/);
  assert.match(markup, /data-filter="ran_as" data-value="codex-sol"/);
  assert.match(markup, /data-filter="outcome" data-value="refused"/);
});

test('a teammate named refused stays a teammate in the flow', () => {
  const markup = charts.flowChart({ links: [{ requested: 'refused', target: 'refused', outcome: 'spawned', count: 1 }] });
  assert.match(markup, /data-filter="ran_as" data-value="refused"/);
  assert.doesNotMatch(markup, /data-filter="outcome"/);
});

for (const line of ['ideal', 'actual', 'forecast', 'reset', 'override']) {
  test(`the burn-down draws the ${line} line`, () => assert.ok(burn(WINDOW).includes(`data-line="${line}"`)));
}

test('the manual step names both values', () => assert.match(burn(WINDOW), /Manual override · 50\.0% → 79\.0%/));

test('the burn-down ignores other windows, scopes and pools', () => {
  const others = [{ ...HISTORY[2], window: '5h' }, { ...HISTORY[2], scope_model: 'fable' }, { ...HISTORY[2], pool: 'codex' }];
  assert.doesNotMatch(burn(WINDOW, others), /data-line="override"/);
});

for (const resets_at of [iso(NOW - DAY), null, 'not a date']) {
  test(`the burn-down has no forecast with reset ${resets_at}`, () => assert.doesNotMatch(burn({ ...WINDOW, resets_at }), /data-line="forecast"/));
}

test('a reading over 100% stays inside the burn-down', () => {
  const levels = captured(burn({ ...WINDOW, used: 1.5 }), /cy="(-?[\d.]+)"/g);
  assert.equal(Math.min(...levels), 14);
});

test('the forecast stops at 100%', () => {
  const path = burn(WINDOW).match(/data-line="forecast" d="([^"]*)"/)[1];
  const heights = captured(path, /,([\d.]+)/g);
  assert.equal(Math.min(...heights), 14);
  assert.equal(heights.length, 3);
});

test('a timeline lane opens its session and clips at midnight', () => {
  const markup = charts.timeline([session('late', '2026-11-30T23:00:00Z', 120)], '2026-12-01');
  assert.match(markup, /data-session="late"/);
  assert.match(markup, /<line x1="156" x2="186"/);
});

test('the timeline drops a session of another day', () => {
  assert.equal(charts.timeline([session('old', '2026-11-29T10:00:00Z', 5)], '2026-12-01'), format.emptyChart());
});

test('turn bars do not add reasoning to output and tag subagents', () => {
  const markup = charts.turnTokens(TURNS);
  assert.match(markup, /Turn 2 \(subagent\) · Output · 40 · reasoning 20/);
  assert.doesNotMatch(markup, /· Reasoning · /);
});

test('a subagent turn has no point on the context curve', () => {
  const markup = charts.contextSize(TURNS, CONTEXT);
  assert.equal(count(markup, /<circle/g), 2);
  assert.match(markup, /Compaction threshold/);
  assert.match(markup, /data-line="compaction"/);
});

test('a tick tip lists the phases', () => {
  assert.match(charts.tickTiming([{ ts: iso(NOW), total_ms: 14.2, phases: { read: 4.1 } }]), /14\.2 ms · read 4\.1 ms/);
});

test('the brush draws its selection and a tip per day', () => {
  const markup = charts.brushContour(NORMAL_SERIES, { from: Date.parse(NORMAL_SERIES.buckets[0]), to: Date.parse(NORMAL_SERIES.buckets[4]) + DAY, selection: [Date.parse(NORMAL_SERIES.buckets[0]), Date.parse(NORMAL_SERIES.buckets[1])] });
  assert.match(markup, /class="brush-selection" x="0" width="200"/);
  assert.match(markup, /data-tip="Nov 1 · \$3\.00"/);
});

const COLUMNS = [
  { label: 'Name', value: row => row.name },
  { label: 'Cost', value: row => row.cost, format: format.money, live: 'cost', bar: true }
];
const ROWS = [{ name: 'a', cost: 1 }, { name: 'b', cost: null }, { name: 'c', cost: 4 }];
const firstCells = markup => [...markup.matchAll(/<tr[^>]*><td[^>]*>([a-z])/g)].map(match => match[1]);

test('a table marks the sorted column', () => {
  const markup = tables.table('costs', COLUMNS, ROWS, { sort: { index: 1, direction: -1 } });
  assert.match(markup, /aria-sort="descending"><button data-sort="costs" data-index="1">Cost ↓/);
});

test('a table sorts numbers and keeps missing values last in both directions', () => {
  assert.deepEqual(firstCells(tables.table('t', COLUMNS, ROWS, { sort: { index: 1, direction: 1 } })), ['a', 'c', 'b']);
  assert.deepEqual(firstCells(tables.table('t', COLUMNS, ROWS, { sort: { index: 1, direction: -1 } })), ['c', 'a', 'b']);
});

test('a server-sorted table keeps the row order', () => {
  assert.deepEqual(firstCells(tables.table('t', COLUMNS, ROWS, { sort: { index: 1, direction: -1 }, serverSorted: true })), ['a', 'b', 'c']);
});

test('a table draws live cells, proportional bars and row attributes', () => {
  const markup = tables.table('t', COLUMNS, ROWS, { rowId: row => row.name, rowAttrs: row => tables.rowFilter('teammate', row.name), barColor: () => 'c4' });
  assert.match(markup, /<span data-live="a" data-field="cost">\$1\.00<\/span>/);
  assert.match(markup, /<rect width="25" height="4" fill="var\(--c4\)"\/>/);
  assert.match(markup, /<tr data-row="filter" data-filter="teammate" data-value="a" tabindex="0"/);
  assertClean(markup);
});

const barTable = cost => tables.table('t', COLUMNS, [{ name: 'a', cost }], { barColor: () => 'c1' });

test('a zero value makes no broken bar', () => assertClean(barTable(0)));

for (const name of [NaN, Infinity, undefined, null]) {
  test(`a cell with ${name} is a dash`, () => assert.match(tables.table('t', COLUMNS, [{ name, cost: 1 }]), /<td[^>]*>—<\/td>/));
}

test('a limit applies after the sort', () => {
  assert.deepEqual(firstCells(tables.table('t', COLUMNS, ROWS, { sort: { index: 1, direction: -1 }, limit: 1 })), ['c']);
});

test('money carries the unpriced suffix', () => {
  assert.equal(format.money(1234.5), '$1,234.50');
  assert.equal(format.money(1, 2), '$1.00*');
  assert.equal(format.money(null), '—');
});

test('numbers format', () => {
  assert.equal(format.integer(95135), '95,135');
  assert.equal(format.compact(95135), '95.1K');
  assert.equal(format.percent(0.914), '91.4%');
});

for (const name of ['integer', 'compact', 'percent', 'duration', 'money']) {
  test(`${name} writes a dash for each non-finite value`, () => {
    const dashes = [NaN, Infinity, undefined, null].map(value => format[name](value));
    assert.deepEqual(dashes, ['—', '—', '—', '—']);
    assert.notEqual(format[name](0), '—');
    assert.equal(typeof format[name](0), 'string');
  });
}

test('durations show days, hours and minutes', () => {
  assert.equal(format.duration(46), '0h 46m');
  assert.equal(format.duration(125), '2h 5m');
  assert.equal(format.duration(3 * 1440 + 130), '3d 2h');
  assert.equal(format.duration(-5), '0h 0m');
});

for (const name of ['utcDate', 'clock', 'shortDate', 'dateTime']) {
  test(`${name} writes a dash for a bad date`, () => {
    assert.equal(format[name]('no'), '—');
    assert.equal(format[name](null), '—');
  });
}

test('dates are UTC', () => {
  assert.equal(format.utcDate('2026-12-01T23:30:00-05:00'), '2026-12-02');
  assert.equal(format.clock('2026-12-01T18:05:00Z'), '18:05');
  assert.equal(format.shortDate('2026-12-01T18:05:00Z'), 'Dec 1');
  assert.equal(format.dateTime('2026-12-01T18:05:00Z'), '2026-12-01 18:05');});

test('project names add parents only where base names collide', () => {
  const names = format.projectNames(['/a/app', '/b/app', '/b/solo/', '/a/app']);
  assert.deepEqual([...names], [['/a/app', 'a/app'], ['/b/app', 'b/app'], ['/b/solo/', 'solo']]);
  assert.equal(format.projectNames(['/app', '/b/app']).get('/app'), '/app');
});

test('esc escapes every markup character', () => {
  assert.equal(format.esc(`<a b="c" d='e'>&`), '&lt;a b=&quot;c&quot; d=&#39;e&#39;&gt;&amp;');
  assert.equal(format.esc(null), '');
});

const tickSample = (i, total) => ({ ts: iso(NOW + i * 2000), total_ms: total, phases: { read: 1 } });
const STARTUP_TICKS = [tickSample(0, 5735.8), ...Array.from({ length: 79 }, (_, i) => tickSample(i + 1, 9 + (i % 4)))];
const axisTexts = markup => [...markup.matchAll(/<text x="([\d.]+)" y="[\d.]+" text-anchor="end">([^<]*)<\/text>/g)].map(match => ({ x: Number(match[1]), text: match[2] }));
const textWidth = text => text.length * 7.4;
const scaledWidth = text => text.length * 7.7 * charts.MAX_TEXT_SCALE;
const narrowLabels = (labels, width) => labels.filter(label => label.x < width(label.text));
const labelTexts = labels => labels.map(label => label.text);
const headAttrs = markup => [...markup.matchAll(/<th scope="col"([^>]*)>/g)].map(match => match[1]);

test('the tick chart scales its axis to the usual ticks, not the startup tick', () => {
  const top = axisTexts(charts.tickTiming(STARTUP_TICKS))[0];
  assert.ok(Number.parseFloat(top.text) <= 20, top.text);
});

test('a tick above the axis is marked at the top with its value', () => {
  assert.match(charts.tickTiming(STARTUP_TICKS), /<text x="[\d.]+" y="[\d.]+" text-anchor="start" class="over">5735\.8 ms<\/text>/);
});

test('the axis gutter fits the widest axis label', () => {
  const labels = axisTexts(charts.tickTiming([tickSample(0, 5735.8), tickSample(1, 5000)]));
  assert.ok(labelTexts(labels).includes('8000.0 ms'));
  assert.deepEqual(narrowLabels(labels, textWidth), []);
});

test('the tick chart x labels show seconds', () => {
  assert.match(charts.tickTiming(STARTUP_TICKS), />18:0\d:\d\d</);
});

const PROBE_ONLY = [{ ts: iso(NOW - DAY), pool: 'codex', window: '7d', scope_model: null, used: 0.02, source: 'app-server' }];
const PINNED = { ...WINDOW, used: 0.5, probe_used: 0.02, manual: true };
const burnPinned = () => burn(PINNED, PROBE_ONLY, 'codex');
const levelAt = used => 14 + 150 * (1 - used);

test('a pinned override with no history entry draws the green step from the probe value', () => {
  assert.match(burnPinned(), /data-line="override"[^>]*data-tip="Manual override · 2\.0% → 50\.0%"/);
});

test('a pinned override is not plotted as an actual reading', () => {
  const levels = captured(burnPinned(), /cy="(-?[\d.]+)"/g);
  assert.ok(!levels.includes(levelAt(0.5)), levels.join(','));
});

test('the actual line of a pinned override ends at the probe value', () => {
  const path = burnPinned().match(/data-line="actual" d="([^"]*)"/)[1];
  assert.equal(captured(path, /,([\d.]+)/g).at(-1), levelAt(0.02));
});

test('only the highest tick above the axis gets a value label', () => {
  const ticks = [...STARTUP_TICKS, tickSample(80, 2607), tickSample(81, 1424)];
  assert.equal(count(charts.tickTiming(ticks), /class="over"/g), 1);
});

const CLIP_COLUMNS = [{ label: 'Model', value: row => row.model, clip: true }];

test('a clipped cell keeps the full text in its tooltip', () => {
  const markup = tables.table('t', CLIP_COLUMNS, [{ model: 'claude-sonnet-5-5' }]);
  assert.match(markup, /<td><span class="clip" data-tip="claude-sonnet-5-5">claude-sonnet-5-5<\/span><\/td>/);
});

test('a clipped cell escapes its text and tooltip', () => {
  assert.doesNotMatch(tables.table('t', CLIP_COLUMNS, [{ model: HOSTILE }]), /<script/);
});

test('a clipped missing value is a plain dash', () => {
  assert.match(tables.table('t', CLIP_COLUMNS, [{ model: null }]), /<td>—<\/td>/);
});

test('the text scale is the viewBox width over the shown width', () => {
  assert.equal(charts.textScale(1000, 500), 2);
  assert.equal(charts.textScale(1000, 0), 1);
});

test('the minimum chart width keeps the text scale at most the maximum', () => {
  assert.equal(charts.textScale(1000, charts.minChartWidth(1000)), charts.MAX_TEXT_SCALE);
});

test('a label that overlaps the last shown label on its row is crowded', () => {
  const boxes = [{ left: 0, right: 50 }, { left: 40, right: 90 }, { left: 62, right: 110 }, { left: 130, right: 170 }];
  assert.deepEqual(charts.crowdedIndexes(boxes), [1]);
});

test('labels with room between them are not crowded', () => {
  assert.deepEqual(charts.crowdedIndexes([{ left: 0, right: 50 }, { left: 62, right: 90 }]), []);
});

test('the axis gutter fits labels drawn at the maximum text scale', () => {
  const labels = axisTexts(charts.tickTiming([tickSample(0, 5735.8), tickSample(1, 5000)]));
  assert.deepEqual(narrowLabels(labels, scaledWidth), []);
});

test('an empty chart uses the chart empty state', () => {
  assert.match(charts.streamGraph(EMPTY_SERIES), /<p class="note empty-chart">No records in this selection\.<\/p>/);
});

test('an empty table keeps the plain empty note', () => {
  assert.match(tables.table('t', CLIP_COLUMNS, []), /<p class="note">/);
});

test('a numeric column header is right-aligned like its cells', () => {
  assert.deepEqual(headAttrs(tables.table('t', COLUMNS, ROWS)), ['', ' class="number"']);
});

test('the burn-down marks only the first reading and Now with a dot', () => {
  assert.equal(count(burn(WINDOW), /<circle /g), 2);
});

test('a flow node label fits 14 characters and keeps the full name in its tip', () => {
  const markup = charts.flowChart({ links: [{ requested: 'frontend-developer-extra', target: 'opus', outcome: 'spawned', count: 2 }] });
  assert.match(markup, /data-tip="frontend-developer-extra · 2"/);
  assert.match(markup, />frontend-dev…</);
});

const moneyBars = max => charts.stackedBars(seriesOf(['a'], 2, (_, j) => j ? max : 0), {});

for (const [max, ceiling] of [[559.72, '$800.00'], [301.7, '$400.00'], [100, '$100.00'], [9, '$10.00'], [0.07, '$0.08'], [36, '$40.00'], [0, '$1.00']]) {
  test(`a money maximum of ${max} rounds up to an axis top of ${ceiling}`, () => assert.equal(axisTexts(moneyBars(max))[0].text, ceiling));
}

test('a money axis uses round steps', () => {
  assert.deepEqual(labelTexts(axisTexts(moneyBars(559.72))).slice(0, 5), ['$800.00', '$600.00', '$400.00', '$200.00', '$0.00']);
});

test('the tick axis uses round steps', () => {
  assert.deepEqual(labelTexts(axisTexts(charts.tickTiming(STARTUP_TICKS))).slice(0, 5), ['20.0 ms', '15.0 ms', '10.0 ms', '5.0 ms', '0.0 ms']);
});

test('the tick outlier label stays below the top edge', () => {
  const y = Number(charts.tickTiming(STARTUP_TICKS).match(/y="([\d.]+)" text-anchor="(?:start|end)" class="over"/)[1]);
  assert.ok(y > 14 + 8, `${y}`);
});

test('the tick chart keeps 8 units more between the lowest y label and the x labels', () => {
  const markup = charts.tickTiming(STARTUP_TICKS);
  const zero = Number(markup.match(/<text x="[\d.]+" y="([\d.]+)" text-anchor="end">0\.0 ms</)[1]);
  assert.equal(260 - 8 - zero, 32 - 12 + 8);
});

test('the tick line uses the accent and dots only the newest and the highest sample', () => {
  const markup = charts.tickTiming(STARTUP_TICKS);
  assert.match(markup, /stroke="var\(--accent\)"/);
  assert.equal(count(markup, /<circle /g), 2);
});

test('the brush contour uses the accent', () => {
  const markup = charts.brushContour(NORMAL_SERIES, { from: NOW - 35 * DAY, to: NOW });
  assert.doesNotMatch(markup, /--c0/);
  assert.match(markup, /fill="var\(--accent\)" fill-opacity="0.22"/);
});

const alternating = (_, j) => j % 2;
const alternatingLine = length => charts.lineChart(seriesOf(['a'], length, alternating), {});

test('a line chart dots only values above 0, with a small dot above 20 points', () => {
  assert.equal(count(alternatingLine(4), /<circle [^>]*r="5"/g), 2);
  assert.equal(count(alternatingLine(21), /<circle [^>]*r="3"/g), 10);
});

const dayIndex = (_, j) => j;
const calendar = charts.spendCalendar(seriesOf(['a'], 36, dayIndex));
const MONDAY_FIRST = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'];
const weekdayHeads = markup => [...markup.matchAll(/<text x="[\d.]+" y="13" text-anchor="middle">(\w+)</g)].map(firstGroup);
const firstGroup = match => match[1];
const cellPlace = (markup, day) => markup.match(new RegExp(`<rect x="([\\d.]+)" y="([\\d.]+)"[^>]*data-value="${day}"`)).slice(1).map(Number);
const oneDollar = () => 1;

test('the calendar weeks start on Monday', () => {
  assert.deepEqual(weekdayHeads(calendar), MONDAY_FIRST);
  assert.deepEqual(cellPlace(calendar, '2026-11-02'), [80, 25]);
});

test('the calendar leaves the days before the first day empty', () => {
  assert.deepEqual(cellPlace(charts.spendCalendar(seriesOf(['a'], 35, oneDollar)), '2026-11-01'), [80 + 6 * 84, 25]);
});

test('the calendar has a scale row from Less to More with the highest day', () => {
  assert.match(calendar, />Less</);
  assert.match(calendar, />More</);
  assert.match(calendar, />Highest day \$35\.00</);
  assert.equal(count(calendar, /data-scale="\d"/g), 5);
  assert.match(calendar, /class="chart calendar"/);
});

const mateName = (_, i) => `mate-${i}`;
const growingTotal = i => i === 0 ? 0.5 : i;
const WIDE_STREAM = seriesOf(Array.from({ length: 13 }, mateName), 2, growingTotal);
const mateValues = part => [...part.matchAll(/data-value="(mate-\d+)"/g)].map(firstGroup);
const LARGEST_TEN = Array.from({ length: 13 }, mateName).slice(3);

test('the legend shows the 10 largest keys in stack order and folds the rest', () => {
  const [shown, folded] = charts.streamGraph(WIDE_STREAM, { key: 'teammate' }).split('<details');
  assert.deepEqual(mateValues(shown.split('class="legend"')[1]), LARGEST_TEN);
  assert.deepEqual(mateValues(folded), ['mate-0', 'mate-1', 'mate-2']);
  assert.match(folded, /<summary>\+3 more<\/summary>/);
});

test('a legend of 10 keys or less has no fold', () => assert.doesNotMatch(charts.streamGraph(NORMAL_SERIES, { key: 'teammate' }), /<details/));

const EARLY = { ...WINDOW, minutes: 10000, used: 0.01, resets_at: iso(NOW + 9600 * 60000) };

test('the burn-down draws no forecast before 5% of the window', () => {
  assert.doesNotMatch(burn(EARLY, []), /data-line="forecast"/);
  assert.match(burn({ ...EARLY, resets_at: iso(NOW + 9400 * 60000) }, []), /data-line="forecast"/);
});

const LONG_PIVOT = { ...PIVOT, row_keys: ['a-very-long-teammate-name-that-goes-on', 'b'] };

test('category labels rotate, cut at 22 characters and keep every label', () => {
  const markup = charts.stackedBars(LONG_PIVOT, {});
  assert.match(markup, /text-anchor="end" transform="rotate\(-40 [\d.]+ [\d.]+\)">a-very-long-teammate…</);
  assert.match(markup, /transform="rotate\(-40 [\d.]+ [\d.]+\)">b</);
});

test('time bucket labels do not rotate', () => assert.doesNotMatch(charts.stackedBars(NORMAL_SERIES, {}), /rotate/));

test('category bars leave 110 units under the plot', () => {
  const zero = Number(charts.stackedBars(LONG_PIVOT, {}).match(/<line class="gridline"[^>]*y1="([\d.]+)"[^>]*\/><text[^>]*>\$0\.00/)[1]);
  assert.equal(zero, 345 - 110);
});

test('the burn-down draws a dashed Now guide and a Now label clear of the axis', () => {
  const markup = burn(WINDOW);
  assert.match(markup, /data-line="now"[^>]*stroke="var\(--muted\)"[^>]*stroke-dasharray="2 4"/);
  const early = burn({ ...WINDOW, resets_at: iso(NOW + 6.99 * DAY) }, []);
  assert.match(early, /<text x="96" y="10" text-anchor="start">Now</);
});

test('the burn-down axis shows whole percents and starts at Start', () => {
  const markup = burn(WINDOW);
  assert.match(markup, />100%</);
  assert.doesNotMatch(markup, />100\.0%</);
  assert.match(markup, />Start</);
});

test('the burn-down Start baseline is at least 44 units below the 0% baseline, inside the view box', () => {
  const markup = burn(WINDOW);
  const zero = Number(markup.match(/<text x="[\d.]+" y="([\d.]+)" text-anchor="end">0%</)[1]);
  const start = Number(markup.match(/<text x="[\d.]+" y="([\d.]+)" text-anchor="middle">Start</)[1]);
  const height = Number(markup.match(/viewBox="0 0 640 ([\d.]+)"/)[1]);
  assert.ok(start - zero >= 44);
  assert.ok(start + 8 <= height);
});

test('the burn-down fits its box',() => assert.match(burn(WINDOW), /class="chart-scroll fit"/));

test('the heat map rotates category column labels and keeps a wide row gutter', () => {
  const markup = charts.heatMap({ ...PIVOT, row_keys: ['a-very-long-teammate-name-that-goes-on'] }, {});
  assert.match(markup, />a-very-long-teammate-nam…</);
  assert.match(markup, /text-anchor="end" transform="rotate\(-40/);
  assert.match(markup, /<rect x="190"/);
});

test('a 0 heat cell has no fill and the scale is a square root', () => {
  const markup = charts.heatMap({ ...PIVOT, row_keys: ['a', 'b', 'c'], cells: [{ row: 'a', col: '/x/a', cost_usd: 4 }, { row: 'b', col: '/x/a', cost_usd: 1 }] }, {});
  assert.match(markup, /fill="none" stroke="var\(--rule\)"/);
  assert.match(markup, /fill="var\(--accent\)" opacity="0.56"/);
});

test('the right flow heading ends at the right edge', () => {
  assert.match(charts.flowChart({ links: [{ requested: 'opus', target: 'opus', outcome: 'spawned', count: 1 }] }), /<text x="800" y="15" text-anchor="end">RAN AS \/ OUTCOME<\/text>/);
});
