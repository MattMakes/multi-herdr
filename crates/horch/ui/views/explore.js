import { heatMap, lineChart, stackedBars } from '../charts.js';
import { dateTime, emptyState, esc, integer, money, pageHeading, percent, projectNames, rangeLabel, title, utcDate } from '../format.js';
import { eventQuery, invocationQuery, timeWindow } from '../state.js';
import { rowFilter, sortRows, table } from '../tables.js';

export const METRICS = [
  ['cost', 'Cost'], ['tokens', 'Tokens'], ['fresh', 'Fresh'], ['cache_read', 'Cache read'],
  ['output', 'Output'], ['events', 'Events'], ['invocations', 'Invocations']
];
export const EVENT_DIMENSIONS = ['teammate', 'via', 'phase', 'agent', 'model', 'effort', 'project', 'plan', 'run', 'kind', 'pool', 'role'];
export const INVOCATION_DIMENSIONS = ['requested', 'ran_as', 'outcome', 'by', 'mode', 'project', 'run', 'pool', 'pool_state', 'teammate', 'agent', 'model', 'phase'];
const BUCKETS = [['all', 'All'], ['5m', '5m'], ['1h', 'Hour'], ['1d', 'Day'], ['1w', 'Week']];
const PLOTS = [['table', 'Table'], ['bars', 'Stacked bars'], ['lines', 'Lines'], ['heat', 'Heat map']];
const TIME = 'bucket';
const ALL = 'all';
const SETTING_KEYS = ['metric', 'rows', 'cols', 'bucket', 'plot'];
const DAILY = new Set(['1d', '1w']);
const ids = list => list.map(([id]) => id);
const METRIC_IDS = ids(METRICS);
const BUCKET_IDS = ids(BUCKETS);
const PLOT_IDS = ids(PLOTS);

const pick = (value, allowed, fallback) => allowed.includes(value) ? value : fallback;
const isInvocations = metric => metric === 'invocations';
export const dimensionsFor = metric => isInvocations(metric) ? INVOCATION_DIMENSIONS : EVENT_DIMENSIONS;
const dimensionColumns = (metric, rows) => dimensionsFor(metric).filter(key => key !== rows);
export const columnsFor = (metric, rows) => [TIME, ...dimensionColumns(metric, rows)];
const defaultColumn = columns => columns.includes('project') ? 'project' : TIME;

export function pivotOf(state) {
  const metric = pick(state.metric, METRIC_IDS, 'cost');
  const rows = pick(state.rows, dimensionsFor(metric), 'teammate');
  const columns = columnsFor(metric, rows);
  const pivot = { metric, rows, cols: pick(state.cols, columns, defaultColumn(columns)), bucket: pick(state.bucket, BUCKET_IDS, ALL) };
  return { ...pivot, plot: plotFor(pivot, pick(state.plot, PLOT_IDS, 'table')) };
}

export const settingPairs = (state, key, value) => Object.entries(pivotOf({ ...state, [key]: value })).filter(([name]) => SETTING_KEYS.includes(name));

const timeKind = pivot => pivot.bucket !== ALL ? 'series' : 'single';
const kindOf = pivot => pivot.cols === TIME ? timeKind(pivot) : 'pair';
const pairKey = pivot => `${pivot.rows},${pivot.cols}`;
const linesAllowed = pivot => kindOf(pivot) === 'series';
const plotFor = (pivot, plot) => plot === 'lines' && !linesAllowed(pivot) ? 'bars' : plot;

const EVENT_ROUTES = {
  series: (pivot, base) => ['series', { ...base, metric: pivot.metric, bucket: pivot.bucket, by: pivot.rows }],
  single: (pivot, base) => ['breakdown', { ...base, by: pivot.rows }],
  pair: (pivot, base) => ['breakdown', { ...base, by: pairKey(pivot) }]
};
const INVOCATION_ROUTES = {
  series: (pivot, base) => ['invocations', { ...base, mode: 'series', bucket: pivot.bucket, by: pivot.rows }],
  single: (pivot, base) => ['invocations', { ...base, mode: 'breakdown', by: pivot.rows }],
  pair: (pivot, base) => ['invocations', { ...base, mode: 'breakdown', by: pairKey(pivot) }]
};

const queryFor = (pivot, state, now) => isInvocations(pivot.metric) ? invocationQuery(state, now) : eventQuery(state, now);
const routesFor = metric => isInvocations(metric) ? INVOCATION_ROUTES : EVENT_ROUTES;
export const requestOf = (pivot, state, now) => routesFor(pivot.metric)[kindOf(pivot)](pivot, queryFor(pivot, state, now));

async function load(ctx, signal) {
  const pivot = pivotOf(ctx.state);
  const [route, params] = requestOf(pivot, ctx.state, Date.now());
  return { pivot, response: await ctx.api[route](params, signal) };
}

const num = value => Number.isFinite(value) ? value : 0;
const sum = values => values.reduce((total, value) => total + num(value), 0);
const tokenSum = names => cell => sum(names.map(name => cell.tokens?.[name]));
const ALL_TOKENS = tokenSum(['input', 'cache_write_5m', 'cache_write_1h', 'cache_read', 'output']);
const VALUES = {
  cost: cell => cell.cost_usd,
  tokens: ALL_TOKENS,
  fresh: tokenSum(['input', 'cache_write_5m', 'cache_write_1h']),
  cache_read: tokenSum(['cache_read']),
  output: tokenSum(['output']),
  events: cell => cell.events,
  invocations: cell => cell.count
};
const valueOf = (metric, cell) => num(VALUES[metric](cell));

const bucketText = size => DAILY.has(size) ? utcDate : dateTime;
const ALL_COLUMN = [{ key: ALL, label: 'All' }];
const gridRow = (key, values, marks, unpriced) => ({ key, values, marks, total: sum(values), unpriced });
const seriesRow = entry => gridRow(entry.key, entry.values.map(num), entry.values.map(() => 0), num(entry.unpriced_events));
const singleRow = metric => row => gridRow(row.key, [valueOf(metric, row)], [num(row.unpriced_events)], num(row.unpriced_events));

const seriesColumns = response => response.buckets.map(key => ({ key, label: bucketText(response.bucket)(key) }));
const cellKey = (row, col) => JSON.stringify([row, col]);
const cellLookup = cells => new Map(cells.map(cell => [cellKey(cell.row, cell.col), cell]));

const cellIn = (lookup, row) => col => lookup.get(cellKey(row, col));
const cellMark = cell => num(cell?.unpriced_events);
const cellAmount = metric => cell => cell ? valueOf(metric, cell) : 0;

function pairRow(key, { cols, lookup, metric }) {
  const cells = cols.map(cellIn(lookup, key));
  const marks = cells.map(cellMark);
  return gridRow(key, cells.map(cellAmount(metric)), marks, sum(marks));
}

const labeledColumn = label => key => ({ key, label: label(key) });
const pairRowIn = context => key => pairRow(key, context);

function pairGrid(response, metric, label) {
  const context = { cols: response.col_keys, lookup: cellLookup(response.cells), metric };
  return { columns: response.col_keys.map(labeledColumn(label)), rows: response.row_keys.map(pairRowIn(context)) };
}

const GRIDS = {
  series: response => ({ columns: seriesColumns(response), rows: response.series.map(seriesRow) }),
  single: (response, pivot) => ({ columns: ALL_COLUMN, rows: response.rows.map(singleRow(pivot.metric)) }),
  pair: (response, pivot, labels) => pairGrid(response, pivot.metric, labels.cols)
};

const gridOf = (data, labels) => GRIDS[kindOf(data.pivot)](data.response, data.pivot, labels);

const nameOr = names => key => names.get(key) ?? String(key);
const projectLabel = ctx => nameOr(projectNames(ctx.snapshot?.filter_options?.projects ?? []));
const labelFor = (dimension, ctx) => dimension === 'project' ? projectLabel(ctx) : String;
const labelsOf = (pivot, ctx) => ({ rows: labelFor(pivot.rows, ctx), cols: labelFor(pivot.cols, ctx) });
const writerOf = metric => metric === 'cost' ? money : integer;

const MAX_COLUMNS = 48;
const isQuietZero = (value, mark) => value === 0 && !mark;
const cellText = (write, value, mark) => isQuietZero(value, mark) ? '—' : write(value, mark);
const valueColumn = write => ([column, i]) => ({ label: column.label, value: row => row.values[i], format: (value, row) => cellText(write, value, row.marks[i]) });
const indexed = (column, i) => [column, i];
const shownColumns = grid => grid.columns.map(indexed).slice(-MAX_COLUMNS);
const columnsNote = grid => grid.columns.length > MAX_COLUMNS
  ? `<p class="note">Showing the newest ${MAX_COLUMNS} of ${integer(grid.columns.length)} time columns. The Total covers all of them. Choose a larger time bucket to see each one.</p>` : '';

const rowLabel = label => row => label(row.key);
const rowTotal = row => row.total;
const totalFormat = write => (value, row) => write(value, row.unpriced);
const headColumn = (pivot, labels) => ({ label: title(pivot.rows), value: rowLabel(labels.rows), clip: true });
const totalColumn = write => ({ label: 'Total', value: rowTotal, format: totalFormat(write) });

const SHARE_TIP = 'Row cost divided by the total cost in the selection';
const shareColumn = whole => ({ label: 'Cost share', tip: SHARE_TIP, value: row => whole > 0 ? row.total / whole : null, format: percent });
const shareColumns = (pivot, grid) => pivot.metric === 'cost' ? [shareColumn(sum(grid.rows.map(rowTotal)))] : [];

function tableColumns(pivot, grid, labels) {
  const write = writerOf(pivot.metric);
  return [headColumn(pivot, labels), totalColumn(write), ...shareColumns(pivot, grid), ...shownColumns(grid).map(valueColumn(write))];
}

const sortedRows = (grid, columns, ctx) => sortRows(grid.rows, columns, ctx.state.sorts?.pivot);
const rowAttrsFor = key => row => rowFilter(key, row.key);

function pivotTable(view) {
  const columns = tableColumns(view.pivot, view.grid, view.labels);
  return columnsNote(view.grid) + table('pivot', columns, view.grid.rows, { sort: view.ctx.state.sorts?.pivot, rowAttrs: rowAttrsFor(view.pivot.rows) });
}

const pivotCell = (row, column, i) => ({ row: row.key, col: column.key, value: row.values[i], unpriced_events: row.marks[i] });
const pivotCells = grid => grid.rows.flatMap(row => grid.columns.map((column, i) => pivotCell(row, column, i)));
const pivotResponse = grid => ({ row_keys: grid.rows.map(row => row.key), col_keys: grid.columns.map(column => column.key), cells: pivotCells(grid) });
const cellValue = cell => cell.value;
const columnLabel = grid => key => grid.columns.find(column => column.key === key)?.label ?? String(key);

const CHART_KEYS = { series: pivot => pivot.rows, pair: pivot => pivot.cols, single: () => undefined };

function chartInput(view) {
  const kind = kindOf(view.pivot);
  const options = { format: writerOf(view.pivot.metric), key: CHART_KEYS[kind](view.pivot) };
  return kind === 'series' ? { response: view.data.response, options: { ...options, label: view.labels.rows } }
    : { response: pivotResponse(view.grid), options: { ...options, label: columnLabel(view.grid), value: cellValue } };
}

function drawChart(view, draw, extra) {
  const input = chartInput(view);
  return draw(input.response, { ...input.options, ...extra(view) });
}

const heatOptions = view => ({ title: 'Pivot heat map', key: view.pivot.rows, rowLabel: view.labels.rows });

const PLOT_DRAWERS = {
  table: pivotTable,
  bars: view => drawChart(view, stackedBars, () => ({ title: 'Pivot stacked bars' })),
  lines: view => drawChart(view, lineChart, () => ({ title: 'Pivot lines' })),
  heat: view => drawChart(view, heatMap, heatOptions)
};

const isEmpty = grid => !grid.rows.length || !grid.columns.length;
const plotOutput = view => isEmpty(view.grid) ? emptyState() : PLOT_DRAWERS[view.pivot.plot](view);

const option = selected => ([value, label]) => `<option value="${esc(value)}"${value === selected ? ' selected' : ''}>${esc(label)}</option>`;
const disabledAttr = disabled => disabled ? ' disabled' : '';
const selectTag = (name, label, choices, selected, disabled = false) =>
  `<label>${esc(label)}<select id="explore-${name}" name="${name}" data-action="setting"${disabledAttr(disabled)}>${choices.map(option(selected)).join('')}</select></label>`;
const dimensionChoice = key => [key, key === TIME ? 'Time bucket' : title(key)];

function controls(pivot) {
  const selects = [
    selectTag('metric', 'Metric', METRICS, pivot.metric),
    selectTag('rows', 'Rows', dimensionsFor(pivot.metric).map(dimensionChoice), pivot.rows),
    selectTag('cols', 'Columns', columnsFor(pivot.metric, pivot.rows).map(dimensionChoice), pivot.cols),
    selectTag('bucket', 'Time bucket', BUCKETS, pivot.bucket, pivot.cols !== TIME)
  ];
  return `<div class="lineup pivot-controls">${selects.join('')}<button data-action="export">Export CSV</button></div>`;
}

const LINES_TIP = 'Lines need Columns = Time bucket';
const plotLock = (id, pivot) => id === 'lines' && !linesAllowed(pivot) ? ` disabled title="${LINES_TIP}"` : '';
const plotButton = pivot => ([id, label]) =>
  `<button data-action="plot" data-value="${id}" aria-pressed="${id === pivot.plot}"${plotLock(id, pivot)}>${esc(label)}</button>`;
const plotButtons = pivot => `<div class="segmented" role="group" aria-label="Plot mode">${PLOTS.map(plotButton(pivot)).join('')}</div>`;

const metricLabel = metric => METRICS.find(([id]) => id === metric)[1];
const columnsText = pivot => pivot.cols === TIME ? `time bucket ${BUCKETS.find(([id]) => id === pivot.bucket)[1]}` : title(pivot.cols);
const resultNote = pivot => `${metricLabel(pivot.metric)} by ${title(pivot.rows)} and ${columnsText(pivot)} · UTC`;

const toolbar = pivot => `<div class="pivot-toolbar">${controls(pivot)}${plotButtons(pivot)}</div>`;
const pivotCard = view =>
  `<section class="card pivot-card" aria-label="Pivot">${toolbar(view.pivot)}<p class="note pivot-note">${esc(resultNote(view.pivot))}</p>${plotOutput(view)}</section>`;

const HEAD = { title: 'Explore', intro: 'Build a pivot across the selected telemetry. Click a row, bar or cell to filter by it.' };
const heading = ctx => pageHeading(HEAD.title, HEAD.intro, rangeLabel(timeWindow(ctx.state, Date.now())));

const viewOf = (data, ctx) => {
  const labels = labelsOf(data.pivot, ctx);
  return { data, ctx, labels, pivot: data.pivot, grid: gridOf(data, labels) };
};

function render(data, ctx) {
  return `${heading(ctx)}<div class="stack">${pivotCard(viewOf(data, ctx))}</div>`;
}

const LINE_BREAK = /[",\r\n]/;
const quoted = text => `"${text.replaceAll('"', '""')}"`;
const fieldText = value => typeof value === 'number' ? String(Number(value.toFixed(6))) : String(value ?? '');

export function csvField(value) {
  const text = fieldText(value);
  return LINE_BREAK.test(text) ? quoted(text) : text;
}

export const csvText = records => records.map(record => `${record.map(csvField).join(',')}\r\n`).join('');

const columnText = (column, pivot) => pivot.cols === TIME ? column.key : column.label;
const csvColumn = pivot => column => column.key === ALL ? 'All' : columnText(column, pivot);
const csvHeader = (pivot, grid) => [title(pivot.rows), ...grid.columns.map(csvColumn(pivot)), 'Total'];
const csvRecord = label => row => [label(row.key), ...row.values, row.total];

export function csvFile(data, ctx) {
  const view = viewOf(data, ctx);
  const rows = sortedRows(view.grid, tableColumns(view.pivot, view.grid, view.labels), ctx);
  const { metric, rows: rowKey, cols } = view.pivot;
  const records = [csvHeader(view.pivot, view.grid), ...rows.map(csvRecord(view.labels.rows))];
  return { name: `horch-telemetry-${metric}-${rowKey}-${cols}.csv`, rows: rows.length, text: csvText(records) };
}

const revoke = url => () => URL.revokeObjectURL(url);

function download(doc, blob, name) {
  const url = URL.createObjectURL(blob);
  Object.assign(doc.createElement('a'), { href: url, download: name }).click();
  doc.defaultView.setTimeout(revoke(url), 1000);
}

async function saveCsv(element, ctx) {
  const file = csvFile(await load(ctx), ctx);
  const blob = new Blob([file.text], { type: 'text/csv;charset=utf-8' });
  download(element.ownerDocument, blob, file.name);
  ctx.toast(`Saved ${file.name} · ${integer(file.rows)} rows · ${integer(blob.size)} bytes`);
}

const exportFailed = ctx => error => ctx.toast(`Export failed: ${error.message}`);
const exportCsv = (element, ctx) => saveCsv(element, ctx).catch(exportFailed(ctx));

const actions = {
  setting: (element, ctx) => ctx.setSettings(settingPairs(ctx.state, element.name, element.value)),
  plot: (element, ctx) => ctx.setSettings([['plot', element.dataset.value]]),
  export: exportCsv
};

export default { ...HEAD, load, render, actions };
