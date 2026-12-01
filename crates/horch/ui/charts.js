import {
  axisMoney, clock, colorIndex, colorVar, compact, duration, emptyState, esc, filterAttrs, integer, mark, milliseconds,
  money, percent, shortDate, tipAttrs, title, utcDate
} from './format.js';
import { cellTrack, stateName } from './tables.js';

const DAY = 86400000;
const COLORS = 21;
const CALENDAR_DAYS = 35;
const LEFT = 62;
const TOP = 14;
const BOTTOM = 32;
const CHARACTER = 7.4;
const WEEKDAYS = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];
const TEAMMATE_KEYS = new Set(['teammate', 'requested', 'ran_as', 'via']);
const UNRUN_OUTCOMES = new Set(['refused', 'launch_failed']);
const TOKEN_CLASSES = ['input', 'cache_write_5m', 'cache_write_1h', 'cache_read', 'output'];

const num = value => Number.isFinite(value) ? value : 0;
const px = value => Number(num(value).toFixed(2));
const ratio = (a, b) => b ? a / b : 0;
const clamp = (value, low, high) => Math.max(low, Math.min(high, value));
const peak = values => values.reduce((max, value) => Math.max(max, num(value)), 0);
const short = (value, limit = 14) => {
  const text = String(value);
  return text.length > limit ? `${text.slice(0, limit - 2)}…` : text;
};
const paintOf = index => colorVar(`c${index % COLORS}`);
const linePath = points => points.map(([x, y], i) => `${i ? 'L' : 'M'}${px(x)},${px(y)}`).join(' ');
const interactive = (tip, attrs) => attrs ? mark(tip, `role="button" ${attrs}`) : `role="img" ${tipAttrs(tip)}`;
const filterFor = (key, value) => key ? filterAttrs(key, value) : '';

function svg(label, w, h, content) {
  return `<svg class="chart" viewBox="0 0 ${w} ${px(h)}" role="group" aria-label="${esc(label)}">${content}</svg>`;
}

const scroll = (content, extra = '') => `<div class="chart-scroll${extra}">${content}</div>`;

function colorFor(name, position, { key, roster }) {
  return TEAMMATE_KEYS.has(key) ? colorIndex(name, roster) : position % COLORS;
}

function bucketLabels(buckets, size) {
  if (size === '1d' || size === '1w') return buckets.map(shortDate);
  const sameDay = new Set(buckets.map(utcDate)).size <= 1;
  return buckets.map(time => sameDay ? clock(time) : `${shortDate(time)} ${clock(time)}`);
}

function seriesMatrix({ buckets, bucket, series, metric }, text) {
  return {
    labels: bucketLabels(buckets, bucket),
    money: metric === 'cost',
    groups: series.map(entry => ({
      key: entry.key, text: text(entry.key), unpriced: num(entry.unpriced_events), marks: [],
      values: buckets.map((_, i) => num(entry.values[i]))
    }))
  };
}

const cellKey = (row, col) => JSON.stringify([row, col]);

function pivotGroup(col, rowKeys, cells, value, text) {
  const column = rowKeys.map(row => cells.get(cellKey(row, col)));
  const marks = column.map(cell => num(cell?.unpriced_events));
  return {
    key: col, text: text(col), marks, unpriced: marks.reduce((a, b) => a + b, 0),
    values: column.map(cell => cell ? num(value(cell)) : 0)
  };
}

function pivotMatrix({ row_keys, col_keys, cells }, text, value = cell => cell.cost_usd ?? cell.count) {
  const lookup = new Map(cells.map(cell => [cellKey(cell.row, cell.col), cell]));
  return {
    labels: row_keys.map(String),
    money: cells.some(cell => 'cost_usd' in cell),
    groups: col_keys.map(col => pivotGroup(col, row_keys, lookup, value, text))
  };
}

function matrixOf(response, { label = String, value } = {}) {
  return response.cells ? pivotMatrix(response, label, value) : seriesMatrix(response, label);
}

function formatsOf(matrix, { format, axis }) {
  const write = format ?? (matrix.money ? money : integer);
  return { write, axis: axis ?? (write === money ? axisMoney : write === integer ? compact : write) };
}

const isBlank = ({ labels, groups }) => !labels.length || !groups.length;
const totalsOf = ({ labels, groups }) => labels.map((_, i) => groups.reduce((total, group) => total + group.values[i], 0));
const ceilingFor = (max, write) => write === integer ? Math.max(4, Math.ceil(max / 4) * 4) : max || 1;

function grid(w, h, max, axis, right = w - 12) {
  return Array.from({ length: 5 }, (_, i) => {
    const y = px(TOP + (h - TOP - BOTTOM) * i / 4);
    return `<line class="gridline" x1="${LEFT}" x2="${right}" y1="${y}" y2="${y}"/>` +
      `<text x="${LEFT - 8}" y="${y + 4}" text-anchor="end">${esc(axis(max * (1 - i / 4)))}</text>`;
  }).join('');
}

function xLabels(labels, x, y, slot) {
  const texts = labels.map(label => short(label));
  const widest = peak(texts.map(text => text.length)) * CHARACTER + 8;
  const stride = Math.max(1, Math.ceil(ratio(widest, slot)));
  return texts.map((text, i) => i % stride ? '' : `<text x="${px(x(i))}" y="${y}" text-anchor="middle">${esc(text)}</text>`).join('');
}

function legendItem({ key, text, tip }, position, options) {
  const swatch = `<span class="swatch c${colorFor(key, position, options)}"></span>${esc(text)}`;
  if (!options.key) return `<span>${swatch}</span>`;
  return `<button ${filterAttrs(options.key, key)}${tip ? ` data-tip="${esc(tip)}"` : ''}>${swatch}</button>`;
}

function legendOf(items, options) {
  if (!items.length) return '';
  return `<div class="legend" role="group" aria-label="Chart legend">${items.map((item, i) => legendItem(item, i, options)).join('')}</div>`;
}

export function legend(keys, options = {}) {
  const text = options.label ?? String;
  return legendOf(keys.map(key => ({ key, text: text(key) })), options);
}

function matrixLegend({ groups }, write, options) {
  const items = groups.map(group => {
    const total = group.values.reduce((a, b) => a + b, 0);
    return { ...group, tip: `${group.text} · ${write(total, group.unpriced)}` };
  });
  return legendOf(items, options);
}

function barSegment(group, i, base, scale, matrix, write, paint, key) {
  const value = group.values[i];
  if (value <= 0) return '';
  const { x, y, width } = scale;
  const tip = group.tips?.[i] ?? `${matrix.labels[i]} · ${group.text} · ${write(value, group.marks[i])}`;
  return `<rect x="${px(x(i) - width * .38)}" y="${px(y(base + value))}" width="${px(width * .76)}" height="${px(y(base) - y(base + value))}"` +
    ` fill="${paint}" ${interactive(tip, filterFor(key, group.key))}/>`;
}

function barScale(labels, max, w, h) {
  const width = (w - LEFT - 12) / labels.length;
  return { width, x: i => LEFT + (i + .5) * width, y: value => TOP + (h - TOP - BOTTOM) * (1 - value / max) };
}

function drawBars(matrix, options) {
  const { w = 1000, h = 345, key, title: label = 'Stacked bar chart' } = options;
  if (isBlank(matrix)) return emptyState();
  const { write, axis } = formatsOf(matrix, options);
  const max = ceilingFor(peak(totalsOf(matrix)), write);
  const scale = barScale(matrix.labels, max, w, h);
  let base = matrix.labels.map(() => 0);
  const layers = matrix.groups.map((group, position) => {
    const paint = paintOf(colorFor(group.key, position, options));
    const layer = group.values.map((_, i) => barSegment(group, i, base[i], scale, matrix, write, paint, key)).join('');
    base = base.map((value, i) => value + group.values[i]);
    return layer;
  });
  return scroll(svg(label, w, h, grid(w, h, max, axis) + layers.join('') + xLabels(matrix.labels, scale.x, h - 8, scale.width))) +
    matrixLegend(matrix, write, options);
}

export const stackedBars = (response, options = {}) => drawBars(matrixOf(response, options), options);

function streamSlope(series, i) {
  let lowerSlope = 0;
  let weightedSlope = 0;
  for (const values of series) {
    const slope = values[i] - values[i - 1];
    weightedSlope += (lowerSlope + slope / 2) * values[i];
    lowerSlope += slope;
  }
  return weightedSlope;
}

function streamBaseline(series, totals) {
  let offset = 0;
  return totals.map((total, i) => {
    if (i) offset -= ratio(streamSlope(series, i), total);
    return offset;
  });
}

function streamScale(totals, base, w, h) {
  const floor = base.reduce((low, value) => Math.min(low, value), base[0]);
  const ceiling = totals.reduce((high, total, i) => Math.max(high, total + base[i]), base[0]);
  const width = (w - 24) / totals.length;
  return { width, x: i => 12 + (i + .5) * width, y: value => TOP + (h - TOP - BOTTOM) * (1 - ratio(value - floor, ceiling - floor)) };
}

function smoothEdge(points) {
  return points.map(([x, y], i) => {
    if (!i) return `${px(x)},${px(y)}`;
    const [previousX, previousY] = points[i - 1];
    const middle = px((x + previousX) / 2);
    return `C${middle},${px(previousY)} ${middle},${px(y)} ${px(x)},${px(y)}`;
  }).join(' ');
}

function streamEdge(values, { width, x, y }) {
  const points = values.map((value, i) => [x(i), y(value)]);
  return [[x(0) - width / 2, points[0][1]], ...points, [x(points.length - 1) + width / 2, points.at(-1)[1]]];
}

function streamLayer(group, gradientId, paint, base, scale, labels, write, key) {
  const top = base.map((value, i) => value + group.values[i]);
  const shape = `M${smoothEdge(streamEdge(top, scale))}L${smoothEdge(streamEdge(base, scale).reverse())}Z`;
  const tips = labels.map((label, i) => `${label} · ${group.text} · ${write(group.values[i])}`);
  const recent = group.values.findLastIndex(value => value > 0);
  const tip = tips.at(recent);
  const gradient = `<linearGradient id="${gradientId}" x2="0%" y2="100%"><stop stop-color="${paint}" stop-opacity=".93"/><stop offset="1" stop-color="${paint}" stop-opacity=".42"/></linearGradient>`;
  return {
    top,
    markup: `<defs>${gradient}</defs><path class="stream-layer" d="${shape}" fill="url(#${gradientId})" ${interactive(tip, filterFor(key, group.key))} data-stream-tips="${esc(JSON.stringify(tips))}"/>`
  };
}

export function streamGraph(response, options = {}) {
  const { w = 1000, h = 345, key, id = 'stream', title: label = 'Spend stream graph' } = options;
  const matrix = matrixOf(response, options);
  if (isBlank(matrix)) return emptyState();
  const { write } = formatsOf(matrix, options);
  const totals = totalsOf(matrix);
  let base = streamBaseline(matrix.groups.map(group => group.values), totals);
  const scale = streamScale(totals, base, w, h);
  const layers = matrix.groups.map((group, position) => {
    const paint = paintOf(colorFor(group.key, position, options));
    const layer = streamLayer(group, `${esc(id)}-${position}`, paint, base, scale, matrix.labels, write, key);
    base = layer.top;
    return layer.markup;
  });
  return scroll(svg(label, w, h, layers.join('') + xLabels(matrix.labels, scale.x, h - 8, scale.width))) + matrixLegend(matrix, write, options);
}

function lineScale(labels, max, w, h, right) {
  return {
    slot: (right - LEFT) / Math.max(1, labels.length - 1),
    x: i => LEFT + (right - LEFT) * i / Math.max(1, labels.length - 1),
    y: value => TOP + (h - TOP - BOTTOM) * (1 - clamp(value / max, 0, 1))
  };
}

function lineSeries(entry, { x, y }, labels, write, key) {
  const points = entry.values.flatMap((value, i) => Number.isFinite(value) ? [[x(i), y(value), i]] : []);
  if (!points.length) return '';
  const path = `<path d="${linePath(points)}" stroke="${entry.paint}" stroke-width="2.5" fill="none"/>`;
  return path + points.map(([cx, cy, i]) => {
    const tip = entry.tips?.[i] ?? `${entry.text} · ${labels[i]} · ${write(entry.values[i], entry.marks?.[i])}`;
    return `<circle cx="${px(cx)}" cy="${px(cy)}" r="5" fill="${entry.paint}" ${interactive(tip, filterFor(key, entry.key))}/>`;
  }).join('');
}

function guideLine({ axis, value, text, paint, name }, { x, y }, h, right) {
  const ends = axis === 'x'
    ? `x1="${px(x(value))}" x2="${px(x(value))}" y1="${TOP}" y2="${h - BOTTOM}"`
    : `x1="${LEFT}" x2="${right}" y1="${px(y(value))}" y2="${px(y(value))}"`;
  return `<line data-line="${name}" ${ends} stroke="${paint}" stroke-width="2" stroke-dasharray="5 5" role="img" ${tipAttrs(text)}/>`;
}

function lineEnds(series, guides, { y }) {
  const lasts = series.map(entry => ({ text: entry.text, paint: entry.paint, value: entry.values.findLast(Number.isFinite) }));
  const levels = guides.filter(guide => guide.axis === 'y');
  return [...lasts, ...levels].filter(end => Number.isFinite(end.value)).map(end => ({ ...end, y: y(end.value) })).sort((a, b) => a.y - b.y);
}

function endLabels(series, guides, scale, right) {
  let minimum = TOP;
  return lineEnds(series, guides, scale).map(end => {
    const labelY = Math.max(minimum, end.y);
    minimum = labelY + 16;
    return `<path d="M${right},${px(end.y)} L${right + 12},${px(labelY)}" stroke="${end.paint}"/>` +
      `<text x="${right + 16}" y="${px(labelY + 4)}">${esc(short(end.text, 20))}</text>`;
  }).join('');
}

function linesCeiling(series, guides, write, max) {
  const levels = guides.filter(guide => guide.axis === 'y').map(guide => guide.value);
  return max ?? ceilingFor(peak([...series.flatMap(entry => entry.values), ...levels]), write);
}

function drawLines({ label, labels, series, guides = [], write, axis }, { w = 800, h = 220, max, key, endLabels: ends = false }) {
  if (!labels.length || !series.length) return emptyState();
  const ceiling = linesCeiling(series, guides, write, max);
  const right = w - (ends ? 166 : 12);
  const scale = lineScale(labels, ceiling, w, h, right);
  const plots = series.map(entry => lineSeries(entry, scale, labels, write, key)).join('');
  const content = grid(w, h, ceiling, axis, right) + guides.map(guide => guideLine(guide, scale, h, right)).join('') + plots +
    (ends ? endLabels(series, guides, scale, right) : '') + xLabels(labels, scale.x, h - 8, scale.slot);
  return scroll(svg(label, w, h, content), ends ? ' drawer-chart' : '');
}

export function lineChart(response, options = {}) {
  const matrix = matrixOf(response, options);
  if (isBlank(matrix)) return emptyState();
  const { write, axis } = formatsOf(matrix, options);
  const series = matrix.groups.map((group, position) => ({ ...group, paint: paintOf(colorFor(group.key, position, options)) }));
  return drawLines({ label: options.title ?? 'Line chart', labels: matrix.labels, series, guides: options.guides, write, axis }, options) +
    (options.endLabels ? '' : matrixLegend(matrix, write, options));
}

const turnLabel = turn => `Turn ${turn.index}${turn.subagent ? ' (subagent)' : ''}`;

function turnTip(turn, name) {
  const reasoning = name === 'output' && turn.tokens.reasoning ? ` · reasoning ${integer(turn.tokens.reasoning)}` : '';
  return `${turnLabel(turn)} · ${title(name)} · ${integer(num(turn.tokens[name]))}${reasoning}`;
}

export function turnTokens(turns) {
  const groups = TOKEN_CLASSES.map(name => ({
    key: name, text: title(name), unpriced: 0, marks: [],
    values: turns.map(turn => num(turn.tokens[name])), tips: turns.map(turn => turnTip(turn, name))
  }));
  return drawBars({ labels: turns.map(turn => `Turn ${turn.index}`), money: false, groups }, { w: 640, h: 220, title: 'Tokens per turn' });
}

function cumulativeTips(turns) {
  let unpriced = 0;
  return turns.map(turn => {
    if (!Number.isFinite(turn.cost_usd)) unpriced += 1;
    return `${turnLabel(turn)} · Total USD · ${money(turn.cumulative_cost_usd, unpriced)}`;
  });
}

export function cumulativeCost(turns) {
  const series = [{ text: 'Total USD', paint: paintOf(0), values: turns.map(turn => turn.cumulative_cost_usd), tips: cumulativeTips(turns) }];
  return drawLines({ label: 'Cumulative cost by turn', labels: turns.map(turn => `Turn ${turn.index}`), series, write: money, axis: axisMoney },
    { w: 640, endLabels: true });
}

function compactionGuide({ at, pre_tokens, post_tokens }, turns) {
  const after = turns.findIndex(turn => Date.parse(turn.ts) >= Date.parse(at));
  const value = after < 0 ? turns.length - 1 : Math.max(0, after - .5);
  return { axis: 'x', name: 'compaction', value, paint: 'var(--cooling)', text: `Compaction · ${clock(at)} UTC · ${integer(pre_tokens)} → ${integer(post_tokens)} tokens` };
}

function thresholdGuides(context) {
  const value = context?.threshold;
  if (!Number.isFinite(value)) return [];
  return [{ axis: 'y', name: 'threshold', value, paint: 'var(--tight)', text: 'Compaction threshold' }];
}

export function contextSize(turns, context) {
  const series = [{ text: 'Context', paint: paintOf(0), values: turns.map(turn => turn.subagent ? null : turn.context_tokens) }];
  const guides = [...thresholdGuides(context), ...(context?.compactions ?? []).map(entry => compactionGuide(entry, turns))];
  return drawLines({ label: 'Context size and compaction threshold', labels: turns.map(turn => `Turn ${turn.index}`), series, guides, write: integer, axis: compact },
    { w: 640, endLabels: true });
}

function tickTip({ ts, total_ms, phases }) {
  const parts = Object.entries(phases ?? {}).map(([name, value]) => `${name} ${milliseconds(value)}`);
  return [`${clock(ts)} UTC`, milliseconds(total_ms), ...parts].join(' · ');
}

export function tickTiming(samples) {
  const series = [{ text: 'Tick time', paint: paintOf(0), values: samples.map(sample => sample.total_ms), tips: samples.map(tickTip) }];
  return drawLines({ label: 'Collector tick time in milliseconds', labels: samples.map(sample => clock(sample.ts)), series, write: milliseconds, axis: milliseconds },
    { w: 1000, h: 260 });
}

function gaugeArc(used, state) {
  if (!used) return '';
  return `<circle cx="34" cy="34" r="26" fill="none" stroke="${colorVar(state)}" stroke-width="5" pathLength="100" stroke-dasharray="${px(used)} 100" stroke-linecap="round" transform="rotate(-90 34 34)"/>`;
}

export function gauge(pool, reading) {
  const known = Number.isFinite(reading?.used);
  const used = known ? clamp(100 * reading.used, 0, 100) : 0;
  const label = known ? `${Math.round(used)}%` : '—';
  return `<svg viewBox="0 0 68 68" width="64" height="64" class="gauge" role="img" ${tipAttrs(`${pool} · ${known ? `${label} used` : 'No quota signal'}`)}>` +
    `<circle cx="34" cy="34" r="26" fill="none" stroke="var(--rule)" stroke-width="5"/>${gaugeArc(used, stateName(reading?.state))}` +
    `<text x="34" y="39" text-anchor="middle" fill="var(--ink)" font-size="15" font-weight="700">${label}</text></svg>`;
}

export function sparkline(values, name, { roster, stretch = false, format = integer } = {}) {
  const numbers = values.length ? values.map(num) : [0];
  const max = peak(numbers) || 1;
  const points = numbers.map((value, i) => [2 + i * 84 / Math.max(1, numbers.length - 1), 22 - 20 * value / max]);
  if (points.length === 1) points.push([86, points[0][1]]);
  return `<svg width="${stretch ? '100%' : 88}" height="${stretch ? 36 : 24}" viewBox="0 0 88 24"${stretch ? ' preserveAspectRatio="none"' : ''} role="img" ${tipAttrs(`${name} · ${numbers.map(value => format(value)).join(' / ')}`)}>` +
    `<path d="${linePath(points)}" stroke="${paintOf(colorIndex(name, roster))}" stroke-width="2" fill="none" vector-effect="non-scaling-stroke"/></svg>`;
}

export function trendCard(name, values, count, { roster } = {}) {
  return `<button class="trend-card" data-teammate-drawer="${esc(name)}" ${tipAttrs(`Open teammate ${name} · ${integer(count)} invocations`)}>` +
    `<strong><span class="swatch c${colorIndex(name, roster)}"></span>${esc(name)}</strong>` +
    `${sparkline(values, name, { roster, stretch: true })}<span class="trend-total">${integer(count)} invocations</span></button>`;
}

function heatCell(cell, max, x, y, width) {
  return `<rect x="${px(x)}" y="${y}" width="${px(Math.max(1, width - 3))}" height="23" rx="4" fill="var(--accent)" opacity="${px(.08 + .92 * cell.value / max)}" ${interactive(cell.tip, cell.attrs)}/>`;
}

function drawHeat(label, rows, columns) {
  if (!rows.length || !columns.length) return emptyState();
  const w = 800;
  const width = (w - 130) / columns.length;
  const max = peak(rows.flatMap(row => row.cells.map(cell => cell.value))) || 1;
  const content = rows.map((row, i) => {
    const y = 21 + i * 27;
    return `<text x="116" y="${y + 17}" text-anchor="end">${esc(short(row.text, 16))}</text>` +
      row.cells.map((cell, j) => heatCell(cell, max, 123 + j * width, y, width)).join('');
  }).join('');
  return scroll(svg(label, w, 30 + rows.length * 27, content + xLabels(columns, j => 123 + (j + .5) * width, 13, width)));
}

function pivotHeatRows(matrix, response, write, { key, rowLabel = String }) {
  return matrix.labels.map((rowText, i) => ({
    text: rowLabel(rowText),
    cells: matrix.groups.map(group => ({
      value: group.values[i], attrs: filterFor(key, response.row_keys[i]),
      tip: `${rowLabel(rowText)} · ${group.text} · ${write(group.values[i], group.marks[i])}`
    }))
  }));
}

function seriesHeatRows(matrix, write, { key }) {
  return matrix.groups.map(group => ({
    text: group.text,
    cells: group.values.map((value, i) => ({ value, attrs: filterFor(key, group.key), tip: `${group.text} · ${matrix.labels[i]} · ${write(value)}` }))
  }));
}

export function heatMap(response, options = {}) {
  const matrix = matrixOf(response, options);
  const { write } = formatsOf(matrix, options);
  const name = options.title ?? 'Heat map';
  if (response.cells) return drawHeat(name, pivotHeatRows(matrix, response, write, options), matrix.groups.map(group => group.text));
  return drawHeat(name, seriesHeatRows(matrix, write, options), matrix.labels);
}

export function rhythmHeat({ weekdays, hours, counts }) {
  const rows = weekdays.map((weekday, day) => ({
    text: weekday,
    cells: hours.map((hour, i) => {
      const value = num(counts[day]?.[i]);
      return { value, tip: `${weekday} · ${hour}:00 UTC · ${integer(value)}`, attrs: `${filterAttrs('hour', Number(hour))} data-weekday="${day}"` };
    })
  }));
  return drawHeat('Invocations by weekday and hour', rows, hours);
}

function dailyTotals({ buckets, series }) {
  return new Map(buckets.map((time, i) => [utcDate(time), series.reduce((total, entry) => total + num(entry.values[i]), 0)]));
}

function calendarCell(time, index, cost, max) {
  const day = utcDate(time);
  return `<rect x="${62 + index % 7 * 84}" y="${25 + Math.floor(index / 7) * 27}" width="74" height="23" rx="4" fill="var(--accent)" opacity="${px(.08 + .92 * cost / max)}" ${interactive(`${day} · ${money(cost)}`, filterAttrs('date', day))}/>`;
}

export function spendCalendar(response) {
  if (!response.buckets.length) return emptyState();
  const totals = dailyTotals(response);
  const last = Date.parse(utcDate(response.buckets.at(-1)));
  const days = Array.from({ length: CALENDAR_DAYS }, (_, i) => last - (CALENDAR_DAYS - 1 - i) * DAY);
  const costs = days.map(time => totals.get(utcDate(time)) ?? 0);
  const max = peak(costs) || 1;
  const heads = days.slice(0, 7).map((time, i) => `<text x="${99 + i * 84}" y="13" text-anchor="middle">${WEEKDAYS[new Date(time).getUTCDay()]}</text>`);
  const weeks = days.filter((_, i) => i % 7 === 0).map((time, i) => `<text x="49" y="${42 + i * 27}" text-anchor="end">${shortDate(time)}</text>`);
  const cells = days.map((time, i) => calendarCell(time, i, costs[i], max));
  return scroll(svg('35-day spend calendar', 650, 163, [...heads, ...weeks, ...cells].join('')));
}

const targetKind = link => UNRUN_OUTCOMES.has(link.outcome) ? 'outcome' : 'ran_as';

function sumNodes(links, nodeOf) {
  const nodes = new Map();
  for (const link of links) {
    const { kind, name } = nodeOf(link);
    const key = `${kind}|${name}`;
    const node = nodes.get(key) ?? { kind, name, count: 0 };
    node.count += num(link.count);
    nodes.set(key, node);
  }
  return new Map([...nodes].sort(([, a], [, b]) => b.count - a.count));
}

const sourceOf = link => ({ kind: 'requested', name: link.requested });
const targetOf = link => ({ kind: targetKind(link), name: link.target });

function placeNodes(nodes, scale) {
  let position = 33;
  for (const node of nodes.values()) {
    node.height = node.count * scale;
    node.y = position;
    node.used = 0;
    position += Math.max(16, node.height + 6);
  }
  return position;
}

function flowNode(node, left, roster) {
  const x = left ? 174 : 620;
  const paint = node.kind === 'outcome' ? 'var(--muted)' : paintOf(colorIndex(node.name, roster));
  return `<g ${interactive(`${node.name} · ${integer(node.count)}`, filterAttrs(node.kind, node.name))}>` +
    `<rect x="${x}" y="${px(node.y)}" width="9" height="${px(node.height)}" fill="${paint}"/>` +
    `<text x="${left ? x - 6 : x + 15}" y="${px(node.y + node.height / 2 + 4)}" text-anchor="${left ? 'end' : 'start'}">${esc(short(node.name, 23))}</text></g>`;
}

function claim(node, width) {
  const center = node.y + node.used + width / 2;
  node.used += width;
  return px(center);
}

function flowLink(link, source, target, scale, roster) {
  const width = num(link.count) * scale;
  const left = claim(source, width);
  const right = claim(target, width);
  const tip = `${link.requested} → ${link.target} · ${link.outcome} · ${integer(num(link.count))} invocations`;
  return `<path d="M183 ${left} C370 ${left},430 ${right},620 ${right}" stroke="${paintOf(colorIndex(link.requested, roster))}" stroke-width="${px(Math.max(.8, width))}"` +
    ` opacity="${link.requested === link.target ? .6 : .38}" fill="none" ${interactive(tip, filterAttrs('requested', link.requested))}/>`;
}

export function flowChart({ links }, { roster } = {}) {
  if (!links.length) return emptyState();
  const left = sumNodes(links, sourceOf);
  const right = sumNodes(links, targetOf);
  const scale = ratio(280, links.reduce((total, link) => total + num(link.count), 0));
  const height = Math.max(placeNodes(left, scale), placeNodes(right, scale)) + 13;
  const ribbons = links.map(link => {
    const target = targetOf(link);
    return flowLink(link, left.get(`requested|${link.requested}`), right.get(`${target.kind}|${target.name}`), scale, roster);
  });
  const nodes = [...left.values()].map(node => flowNode(node, true, roster)).concat([...right.values()].map(node => flowNode(node, false, roster)));
  return scroll(svg('Requested to ran-as invocation flow', 800, height,
    `<text x="174" y="15" text-anchor="end">REQUESTED</text><text x="635" y="15">RAN AS / OUTCOME</text>${ribbons.join('')}${nodes.join('')}`));
}

export function flowList(links, { roster } = {}) {
  const nodes = [...sumNodes(links, targetOf).values()];
  if (!nodes.length) return emptyState();
  const items = nodes.map(node => {
    const color = node.kind === 'outcome' ? 'muted' : `c${colorIndex(node.name, roster)}`;
    const swatch = node.kind === 'outcome' ? '' : `<span class="swatch ${color}"></span>`;
    return `<li><span>${swatch}${esc(node.name)}</span><span class="meta">${integer(node.count)}</span>${cellTrack(node.count, nodes[0].count, color)}</li>`;
  });
  return `<ul class="flow-list">${items.join('')}</ul>`;
}

function burnFrame({ minutes, resets_at }, now) {
  if (!(minutes > 0)) return null;
  const reset = Date.parse(resets_at ?? '');
  const hasReset = Number.isFinite(reset);
  const end = hasReset ? reset : now;
  const start = end - minutes * 60000;
  const at = clamp(now, start, end);
  const x = time => LEFT + 566 * (clamp(time, start, end) - start) / (end - start);
  const y = share => TOP + 150 * (1 - clamp(num(share), 0, 1));
  return { start, end, at, hasReset, upcoming: hasReset && reset > now, x, y };
}

const sameScope = (a, b) => (a ?? '').toLowerCase() === (b ?? '').toLowerCase();

function burnPoints({ pool, window, entries }, { start, at }) {
  return entries
    .filter(entry => entry.pool === pool && entry.window === window.name && sameScope(entry.scope_model, window.scope_model))
    .map(entry => ({ time: Date.parse(entry.ts), used: entry.used, manual: entry.source === 'manual' }))
    .filter(point => point.time >= start && point.time <= at && Number.isFinite(point.used))
    .sort((a, b) => a.time - b.time);
}

function burnLine(name, points, { x, y }, paint, dash) {
  return `<path data-line="${name}" d="${linePath(points.map(([time, used]) => [x(time), y(used)]))}" stroke="${paint}" stroke-width="2.5" fill="none"${dash ? ' stroke-dasharray="5 5"' : ''}/>`;
}

function forecastPoints({ used }, { start, end, at, upcoming }) {
  const rate = ratio(used, at - start);
  if (!upcoming || !Number.isFinite(used) || !(rate > 0)) return [];
  const full = at + (1 - used) / rate;
  if (full >= end) return [[at, used], [end, used + rate * (end - at)]];
  return [[at, used], [Math.max(at, full), 1], [end, 1]];
}

function burnForecast(window, frame) {
  const points = forecastPoints(window, frame);
  return points.length ? burnLine('forecast', points, frame, 'var(--tight)', true) : '';
}

function burnStep(point, before, { x, y }) {
  const right = x(point.time);
  return `<path data-line="override" d="M${px(Math.max(LEFT, right - 20))} ${px(y(before))}H${px(right)}V${px(y(point.used))}" stroke="var(--ok)" stroke-width="3" fill="none" role="img" ${mark(`Manual override · ${percent(before)} → ${percent(point.used)}`)}/>`;
}

function burnSteps(points, window, frame) {
  return points.map((point, i) => point.manual ? burnStep(point, points[i - 1]?.used ?? window.probe_used ?? point.used, frame) : '').join('');
}

function burnDots(points, { x, y }) {
  return points.map(({ time, used }) =>
    `<circle cx="${px(x(time))}" cy="${px(y(used))}" r="5" fill="var(--accent)" role="img" ${tipAttrs(`Actual · ${shortDate(time)} ${clock(time)} UTC · ${percent(used)}`)}/>`).join('');
}

function burnReset({ x, end, hasReset }) {
  if (!hasReset) return '';
  const at = px(x(end));
  return `<line data-line="reset" x1="${at}" x2="${at}" y1="${TOP}" y2="164" stroke="var(--cooling)" stroke-dasharray="3 5"/>`;
}

function burnAxis({ x, start, end, at, hasReset, upcoming }) {
  const ticks = [0, .25, .5, .75].map(part => [start + (end - start) * part, duration((end - start) * part / 60000)]);
  const labels = [...ticks, [end, hasReset ? 'Reset' : 'Now']].map(([time, text]) => `<text x="${px(x(time))}" y="188" text-anchor="middle">${text}</text>`);
  return labels.join('') + (upcoming ? `<text x="${px(x(at))}" y="10" text-anchor="middle">Now</text>` : '');
}

export function burnChart({ pool, window, entries, now }) {
  const frame = burnFrame(window, now);
  if (!frame) return emptyState();
  const history = burnPoints({ pool, window, entries }, frame);
  const current = Number.isFinite(window.used) ? [{ time: frame.at, used: window.used }] : [];
  const actual = [...history, ...current];
  const ideal = frame.hasReset ? burnLine('ideal', [[frame.start, 0], [frame.end, 1]], frame, 'var(--muted)', true) : '';
  const line = actual.length ? burnLine('actual', actual.map(({ time, used }) => [time, used]), frame, 'var(--accent)', false) : '';
  return scroll(svg(`${pool} ${window.name} quota burn-down`, 640, 196,
    grid(640, 196, 1, percent) + burnReset(frame) + ideal + burnForecast(window, frame) + line + burnDots(actual, frame) +
    burnSteps(history, window, frame) + burnAxis(frame)));
}

function laneSpan(row, midnight) {
  const start = Date.parse(row.started_at);
  const end = start + num(row.minutes) * 60000;
  return { row, start, end, visible: start < midnight + DAY && (end > midnight || start >= midnight) };
}

function timelineLane({ row, start, end }, index, midnight, max, roster) {
  const x = 156 + 720 * Math.max(0, start - midnight) / DAY;
  const right = Math.min(876, Math.max(x + 9, 156 + 720 * (end - midnight) / DAY));
  const y = 28 + index * 19;
  const paint = paintOf(colorIndex(row.teammate, roster));
  const tip = `${row.role} · ${row.teammate} · ${clock(row.started_at)} UTC · ${integer(num(row.minutes))} min · ${money(row.cost_usd, row.unpriced_events)}`;
  return `<text x="146" y="${y + 4}" text-anchor="end">${esc(short(row.role, 20))}</text>` +
    `<g ${interactive(tip, `data-session="${esc(row.record_id)}"`)}><rect x="${px(x)}" y="${y - 8}" width="${px(Math.max(10, right - x))}" height="16" fill="transparent"/>` +
    `<line x1="${px(x)}" x2="${px(right)}" y1="${y}" y2="${y}" stroke="${paint}" stroke-width="2" opacity=".65"/>` +
    `<circle cx="${px(Math.min(876, x + 5))}" cy="${y}" r="${px(3 + 5 * Math.sqrt(Math.max(0, num(row.cost_usd)) / max))}" fill="${paint}"/></g>`;
}

export function timeline(rows, day, { roster } = {}) {
  const midnight = Date.parse(`${day}T00:00:00Z`);
  const spans = rows.map(row => laneSpan(row, midnight)).filter(span => span.visible).sort((a, b) => a.start - b.start);
  if (!spans.length) return emptyState();
  const h = 38 + spans.length * 19;
  const guides = Array.from({ length: 9 }, (_, i) => {
    const x = 156 + i * 90;
    return `<line class="gridline" x1="${x}" x2="${x}" y1="20" y2="${h - 5}"/><text x="${x}" y="14" text-anchor="middle">${String(i * 3).padStart(2, '0')}:00</text>`;
  }).join('');
  const max = peak(spans.map(({ row }) => row.cost_usd)) || 1;
  const lanes = spans.map((span, i) => timelineLane(span, i, midnight, max, roster)).join('');
  return `<div class="chart-scroll timeline" tabindex="0" role="region" aria-label="Scrollable session timeline">${svg('Session bubble timeline', 910, h, guides + lanes)}</div>`;
}

function brushSelection(selection, x) {
  if (!selection) return '';
  const [left, right] = selection.map(x);
  return `<rect class="brush-selection" x="${px(left)}" width="${px(Math.max(2, right - left))}" y="1" height="42" rx="5" fill="var(--accent)" fill-opacity=".2" stroke="var(--accent)"/>` +
    `<path d="M${px(left + 4)} 14v16M${px(right - 4)} 14v16" stroke="var(--accent)" stroke-width="2"/>`;
}

function brushLine(days, x) {
  if (!days.length) return '';
  const max = peak(days.map(day => day.cost)) || 1;
  const heights = days.map(day => [x(day.time), 42 - 37 * day.cost / max]);
  const points = heights.length === 1 ? [[0, heights[0][1]], [1000, heights[0][1]]] : heights;
  const contour = linePath(points);
  return `<path d="${contour}L${px(points.at(-1)[0])} 43H${px(points[0][0])}Z" fill="var(--c0)" fill-opacity=".22"/><path d="${contour}" fill="none" stroke="var(--c0)" stroke-width="1.4"/>`;
}

export function brushContour(response, { from, to, selection }) {
  const x = time => clamp(1000 * ratio(time - from, to - from), 0, 1000);
  const days = [...dailyTotals(response)].map(([day, cost]) => ({ time: Date.parse(day), cost }));
  const targets = days.map(({ time, cost }) =>
    `<rect x="${px(x(time))}" y="0" width="${px(x(time + DAY) - x(time))}" height="44" fill="transparent" ${tipAttrs(`${shortDate(time)} · ${money(cost)}`)}/>`);
  return `<svg viewBox="0 0 1000 44" preserveAspectRatio="none" aria-hidden="true">${brushLine(days, x)}${brushSelection(selection, x)}${targets.join('')}</svg>`;
}
