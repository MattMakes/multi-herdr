import {
  axisMoney, clock, clockSeconds, colorIndex, knownTime, colorVar, compact, duration, emptyChart, esc, filterAttrs, integer, mark, milliseconds,
  money, percent, project, range, render, shortDate, tipAttrs, title, utcDate
} from './format.js';
import { cellTrack, stateName } from './tables.js';

const DAY = 86400000;
const COLORS = 21;
const LEFT = 62;
const TOP = 14;
const BOTTOM = 32;
const TIMELINE_LEFT = 156;
const TIMELINE_WIDTH = 720;
const WEEKDAYS = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'];
const DAILY_BUCKETS = new Set(['1d', '1w']);
const TEAMMATE_KEYS = new Set(['teammate', 'requested', 'ran_as', 'via']);
const UNRUN_OUTCOMES = new Set(['refused', 'launch_failed']);
const TOKEN_CLASSES = ['input', 'cache_write_5m', 'cache_write_1h', 'cache_read', 'output'];

const num = value => Number.isFinite(value) ? value : 0;
const px = value => Number(num(value).toFixed(2));
const ratio = (a, b) => b ? a / b : 0;
const clamp = (value, low, high) => Math.max(low, Math.min(high, value));
const larger = (max, value) => Math.max(max, num(value));
const peak = values => values.reduce(larger, 0);
const sumOf = values => values.reduce((total, value) => total + num(value), 0);
const addValues = (a, b) => a.map((value, i) => value + b[i]);
const cut = (text, limit) => text.length > limit ? `${text.slice(0, limit - 2)}…` : text;
const short = value => cut(String(value), 14);
const textWidth = text => text.length * 7.4;
const paintOf = index => colorVar(`c${index % COLORS}`);
const pathPoint = ([x, y], i) => `${i ? 'L' : 'M'}${px(x)},${px(y)}`;
const linePath = points => points.map(pathPoint).join(' ');
const interactive = (tip, attrs) => attrs ? mark(tip, `role="button" ${attrs}`) : `role="img" ${tipAttrs(tip)}`;
const filterFor = (key, value) => key ? filterAttrs(key, value) : '';

const attributeText = value => typeof value === 'number' ? px(value) : esc(value);
const attribute = ([name, value]) => value === undefined ? '' : ` ${name}="${attributeText(value)}"`;
const closing = (name, content) => content === undefined ? '/>' : `>${content}</${name}>`;

function el(name, attrs, content, raw = '') {
  const list = Object.entries(attrs).map(attribute).join('');
  return `<${name}${list}${raw && ` ${raw}`}${closing(name, content)}`;
}

const label = (x, y, anchor, text) => el('text', { x, y, 'text-anchor': anchor }, esc(text));
const TILT = -40;
const tiltedLabel = (x, y, text) => el('text', { x, y, 'text-anchor': 'end', transform: `rotate(${TILT} ${px(x)} ${px(y)})` }, esc(text));
const svg = (name, w, h, content, kind = '') =>
  el('svg', { class: `chart${kind}`, viewBox: `0 0 ${w} ${px(h)}`, role: 'group', 'aria-label': name }, content);
const scroll = (content, extra = '') => `<div class="chart-scroll${extra}">${content}</div>`;

const colorFor = (name, position, { key, roster }) => TEAMMATE_KEYS.has(key) ? colorIndex(name, roster) : position % COLORS;
const paintGroup = (group, i, options) => ({ ...group, paint: paintOf(colorFor(group.key, i, options)) });

const dateAndClock = time => `${shortDate(time)} ${clock(time)}`;
const spansDays = buckets => new Set(buckets.map(utcDate)).size > 1;
const timeWriter = buckets => spansDays(buckets) ? dateAndClock : clock;
const bucketLabels = (buckets, size) => buckets.map(DAILY_BUCKETS.has(size) ? shortDate : timeWriter(buckets));

const dense = (values, length) => range(length).map(i => num(values[i]));
const seriesGroup = (entry, i, { length, text }) => ({
  key: entry.key,
  text: text(entry.key),
  unpriced: num(entry.unpriced_events),
  marks: [],
  values: dense(entry.values, length)
});
const seriesMatrix = ({ buckets, bucket, series, metric }, text) => ({
  labels: bucketLabels(buckets, bucket),
  money: metric === 'cost',
  groups: project(series, seriesGroup, { length: buckets.length, text })
});

const cellKey = (row, col) => JSON.stringify([row, col]);
const keyedCell = cell => [cellKey(cell.row, cell.col), cell];
const cellAt = (row, i, { lookup, col }) => lookup.get(cellKey(row, col));
const cellUnpriced = cell => num(cell?.unpriced_events);
const cellAmount = (cell, i, value) => cell ? num(value(cell)) : 0;
const costOrCount = cell => cell.cost_usd ?? cell.count;

function pivotGroup(col, i, { rows, lookup, text, value }) {
  const cells = project(rows, cellAt, { lookup, col });
  const marks = cells.map(cellUnpriced);
  return { key: col, text: text(col), marks, unpriced: sumOf(marks), values: project(cells, cellAmount, value) };
}

const pivotMatrix = ({ row_keys: rows, col_keys, cells }, text, value) => ({
  labels: rows.map(String),
  categories: true,
  money: cells.some(cell => 'cost_usd' in cell),
  groups: project(col_keys, pivotGroup, { rows, lookup: new Map(cells.map(keyedCell)), text, value })
});

function matrixOf(response, { label: text = String, value = costOrCount } = {}) {
  const matrix = response.cells ? pivotMatrix(response, text, value) : seriesMatrix(response, text);
  return { ...matrix, blank: !matrix.labels.length || !matrix.groups.length };
}

const AXIS_WRITERS = new Map([[money, axisMoney], [integer, compact]]);

function formatsOf(matrix, { format, axis }) {
  const write = format ?? (matrix.money ? money : integer);
  return { write, axis: axis ?? AXIS_WRITERS.get(write) ?? write };
}

const totalAt = (_, i, groups) => groups.reduce((total, group) => total + group.values[i], 0);
const totalsOf = ({ labels, groups }) => project(labels, totalAt, groups);
const wholeCeiling = max => Math.max(4, Math.ceil(max / 4) * 4);
const NICE_STEPS = [1, 2, 2.5, 5, 10];

const roundFloat = value => Number(value.toPrecision(12));
const stepFrom = mantissa => NICE_STEPS.find(step => step >= mantissa);

function niceStep(least) {
  const power = 10 ** Math.floor(Math.log10(least));
  return roundFloat(power * stepFrom(roundFloat(least / power)));
}

const niceCeiling = max => max > 0 ? roundFloat(4 * niceStep(max / 4)) : 1;
const CEILINGS = new Map([[integer, wholeCeiling], [money, niceCeiling]]);
const ceilingFor = (max, write) => (CEILINGS.get(write) ?? (top => top || 1))(max);
const levelOf = (share, h, bottom = BOTTOM) => TOP + (h - TOP - bottom) * (1 - share);

const stackNext = ({ layers, floor }, group) => ({
  layers: [...layers, { ...group, base: floor }],
  floor: addValues(floor, group.values)
});
const stackGroups = (groups, floor) => groups.reduce(stackNext, { layers: [], floor }).layers;

const gridText = (i, { max, axis }) => axis(max * (1 - i / 4));

function gridLine(i, _, plot) {
  const left = plot.left ?? LEFT;
  const y = levelOf(1 - i / 4, plot.h, plot.bottom);
  return el('line', { class: 'gridline', x1: left, x2: plot.right, y1: y, y2: y }) + label(left - 8, y + 4, 'end', gridText(i, plot));
}

export const MAX_TEXT_SCALE = 1.5;
const MONO_CHAR = 7.7;
const LABEL_GAP = 12;
export const textScale = (viewWidth, shownWidth) => shownWidth > 0 ? viewWidth / shownWidth : 1;
export const minChartWidth = viewWidth => viewWidth / MAX_TEXT_SCALE;

const crowdedNext = ({ hidden, edge }, box, i) => box.left < edge + LABEL_GAP ? { hidden: [...hidden, i], edge } : { hidden, edge: box.right };
export const crowdedIndexes = boxes => boxes.reduce(crowdedNext, { hidden: [], edge: -Infinity }).hidden;

const gutterText = text => text.length * MONO_CHAR * MAX_TEXT_SCALE;
const gridTexts = (max, axis) => range(5).map(i => axis(max * (1 - i / 4)));
const gutterFor = (max, axis) => Math.max(LEFT, peak(gridTexts(max, axis).map(gutterText)) + 16);

const gridLines = plot => render(range(5), gridLine, plot);

function axisLabel(text, i, { plot, stride }) {
  const x = plot.x(i);
  const overflows = x + textWidth(text) / 2 > plot.w;
  return i % stride ? '' : label(overflows ? plot.w : x, plot.labelY, overflows ? 'end' : 'middle', text);
}

function flatLabels(plot) {
  const texts = plot.labels.map(short);
  const widest = peak(texts.map(textWidth)) + 8;
  return render(texts, axisLabel, { plot, stride: Math.max(1, Math.ceil(ratio(widest, plot.slot))) });
}

const TILT_CUT = 22;
const tiltedAxisLabel = (text, i, plot) => tiltedLabel(plot.x(i), plot.labelY, cut(String(text), TILT_CUT));
const tiltedLabels = plot => render(plot.labels, tiltedAxisLabel, plot);
const xLabels = plot => plot.categories ? tiltedLabels(plot) : flatLabels(plot);

const legendText = (text, color) => `<span class="swatch c${color}"></span>${esc(text)}`;
const legendButton = (item, key, content) => el('button', { 'data-filter': key, 'data-value': item.key, 'data-tip': item.tip }, content);

function legendItem(item, i, options) {
  const content = legendText(item.text, colorFor(item.key, item.position ?? i, options));
  return options.key ? legendButton(item, options.key, content) : `<span>${content}</span>`;
}

const legendBox = content => content && `<div class="legend" role="group" aria-label="Chart legend">${content}</div>`;
const keyItem = (key, i, text) => ({ key, text: text(key) });

function totalItem(group, i, write) {
  const total = sumOf(group.values);
  return { key: group.key, text: group.text, position: i, total, tip: `${group.text} · ${write(total, group.unpriced)}` };
}

const LEGEND_SHOWN = 10;
const byTotal = (a, b) => b.total - a.total;
const legendMore = (rest, options) => rest.length ? `<details><summary>+${rest.length} more</summary>${render(rest, legendItem, options)}</details>` : '';

const largestItems = items => new Set(items.toSorted(byTotal).slice(0, LEGEND_SHOWN));
const shownIs = (shown, kept) => item => shown.has(item) === kept;

function foldedLegend(items, options) {
  const shown = largestItems(items);
  const rest = items.filter(shownIs(shown, false));
  return legendBox(render(items.filter(shownIs(shown, true)), legendItem, options) + legendMore(rest, options));
}

const matrixLegend = ({ groups }, write, options) => foldedLegend(project(groups, totalItem, write), options);

export const legend = (keys, options = {}) => legendBox(render(project(keys, keyItem, options.label ?? String), legendItem, options));

const pointTip = (group, i, { labels, write }) =>
  group.tips?.[i] ?? `${labels[i]} · ${group.text} · ${write(group.values[i], group.marks?.[i])}`;
const pointAttrs = (group, i, plot) => interactive(pointTip(group, i, plot), filterFor(plot.key, group.key));

const bandScale = (count, max, { w, h, left, bottom }) => ({
  slot: (w - left - 12) / count,
  x: i => left + (i + .5) * (w - left - 12) / count,
  y: value => levelOf(value / max, h, bottom)
});

const barBox = (value, i, base, { x, y, slot }) => ({
  x: x(i) - slot * .38,
  y: y(base + value),
  width: slot * .76,
  height: y(base) - y(base + value)
});

function barSegment(value, i, { group, plot }) {
  const box = barBox(value, i, group.base[i], plot);
  return value > 0 ? el('rect', { ...box, fill: group.paint }, undefined, pointAttrs(group, i, plot)) : '';
}

const barLayer = (group, i, plot) => render(group.values, barSegment, { group, plot });

const frameOf = (size, matrix, options) => ({ ...size, ...options, ...formatsOf(matrix, options), labels: matrix.labels, categories: matrix.categories });
const CATEGORY_BOTTOM = 110;
const bottomOf = frame => frame.categories ? CATEGORY_BOTTOM : frame.bottom ?? BOTTOM;
const labelYOf = (frame, bottom) => frame.categories ? frame.h - bottom + 16 : frame.h - 8;

function withEdges(frame) {
  const bottom = bottomOf(frame);
  return { ...frame, bottom, right: frame.w - 12, labelY: labelYOf(frame, bottom) };
}

function barPlot(matrix, options) {
  const frame = withEdges(frameOf({ w: 1000, h: 345 }, matrix, options));
  const max = ceilingFor(peak(totalsOf(matrix)), frame.write);
  const left = gutterFor(max, frame.axis);
  return { ...frame, ...bandScale(matrix.labels.length, max, { ...frame, left }), max, left };
}

const paintedStack = (matrix, options, floor) => stackGroups(project(matrix.groups, paintGroup, options), floor);
const zeros = ({ labels }) => labels.map(() => 0);

function barChart(matrix, options) {
  const plot = barPlot(matrix, options);
  const layers = render(paintedStack(matrix, options, zeros(matrix)), barLayer, plot);
  const drawing = svg(options.title ?? 'Stacked bar chart', plot.w, plot.h, gridLines(plot) + layers + xLabels(plot));
  return scroll(drawing) + matrixLegend(matrix, plot.write, options);
}

const barsOrEmpty = (matrix, options) => matrix.blank ? emptyChart() : barChart(matrix, options);

export const stackedBars = (response, options = {}) => barsOrEmpty(matrixOf(response, options), options);

const slopeNext = (slopes, values, i) => ({
  weighted: slopes.weighted + (slopes.lower + (values[i] - values[i - 1]) / 2) * values[i],
  lower: slopes.lower + values[i] - values[i - 1]
});
const slopeAt = (groups, i) => groups.reduce((slopes, group) => slopeNext(slopes, group.values, i), { weighted: 0, lower: 0 }).weighted;
const slopeShare = (total, i, groups) => i ? ratio(slopeAt(groups, i), total) : 0;
const runningDrop = (offsets, share) => [...offsets, (offsets.at(-1) ?? 0) - share];
const streamBaseline = (groups, totals) => project(totals, slopeShare, groups).reduce(runningDrop, []);

function streamScale(totals, base, frame) {
  const floor = Math.min(...base);
  const height = Math.max(...addValues(totals, base)) - floor;
  const slot = (frame.w - 24) / totals.length;
  return { slot, x: i => 12 + (i + .5) * slot, y: value => levelOf(ratio(value - floor, height), frame.h, frame.bottom) };
}

const curve = (middle, from, to) => `C${px(middle)},${px(from[1])} ${px(middle)},${px(to[1])} ${px(to[0])},${px(to[1])}`;
const curveTo = (point, from) => curve((from[0] + point[0]) / 2, from, point);
const edgePart = (point, i, points) => i ? curveTo(point, points[i - 1]) : `${px(point[0])},${px(point[1])}`;
const smoothEdge = points => points.map(edgePart).join(' ');
const streamPoint = (value, i, { x, y }) => [x(i), y(value)];

function streamEdge(values, plot) {
  const points = project(values, streamPoint, plot);
  const [first, last] = [points[0], points.at(-1)];
  return [[first[0] - plot.slot / 2, first[1]], ...points, [last[0] + plot.slot / 2, last[1]]];
}

const streamTip = (value, i, { group, plot }) => pointTip(group, i, plot);
const lastPositive = values => values.findLastIndex(value => value > 0);

function streamGradient(id, paint) {
  const stops = el('stop', { 'stop-color': paint, 'stop-opacity': .93 }) + el('stop', { offset: 1, 'stop-color': paint, 'stop-opacity': .42 });
  return el('defs', {}, el('linearGradient', { id, x2: '0%', y2: '100%' }, stops));
}

function streamShape(group, plot) {
  const top = streamEdge(addValues(group.base, group.values), plot);
  const floor = streamEdge(group.base, plot).reverse();
  return `M${smoothEdge(top)}L${smoothEdge(floor)}Z`;
}

function streamLayer(group, i, plot) {
  const id = `${plot.id}-${i}`;
  const tips = project(group.values, streamTip, { group, plot });
  const attrs = { class: 'stream-layer', d: streamShape(group, plot), fill: `url(#${id})`, 'data-stream-tips': JSON.stringify(tips) };
  const action = interactive(tips.at(lastPositive(group.values)), filterFor(plot.key, group.key));
  return streamGradient(id, group.paint) + el('path', attrs, undefined, action);
}

function streamPlot(matrix, base, options) {
  const frame = withEdges(frameOf({ w: 1000, h: 345, id: 'stream' }, matrix, options));
  return { ...frame, ...streamScale(totalsOf(matrix), base, frame) };
}

function streamChart(matrix, options) {
  const base = streamBaseline(matrix.groups, totalsOf(matrix));
  const plot = streamPlot(matrix, base, options);
  const layers = render(paintedStack(matrix, options, base), streamLayer, plot);
  const drawing = svg(options.title ?? 'Spend stream graph', plot.w, plot.h, layers + xLabels(plot));
  return scroll(drawing) + matrixLegend(matrix, plot.write, options);
}

const streamOrEmpty = (matrix, options) => matrix.blank ? emptyChart() : streamChart(matrix, options);

export const streamGraph = (response, options = {}) => streamOrEmpty(matrixOf(response, options), options);

const isLevel = guide => guide.axis === 'y';
const valueOf = item => item.value;
const valuesOf = entry => entry.values;

function linesCeiling({ series, guides, write }) {
  const levels = guides.filter(isLevel).map(valueOf);
  return ceilingFor(peak([...series.flatMap(valuesOf), ...levels]), write);
}

const pointScale = (count, max, { left, right, h, bottom }) => ({
  slot: (right - left) / Math.max(1, count - 1),
  x: i => left + (right - left) * i / Math.max(1, count - 1),
  y: value => levelOf(clamp(value / max, 0, 1), h, bottom)
});

const lineRight = ({ w, endLabels: ends }) => w - (ends ? 166 : 12);

function linePlot(spec, options) {
  const frame = withEdges({ w: 800, h: 220, max: linesCeiling(spec), ...options, ...spec });
  const edges = { left: gutterFor(frame.max, frame.axis), right: lineRight(frame), h: frame.h, bottom: frame.bottom };
  return { ...frame, ...edges, ...pointScale(spec.labels.length, frame.max, edges) };
}

const isDrawn = point => Number.isFinite(point.value);
const linePoint = (value, i, { x, y }) => ({ value, i, x: x(i), y: y(value) });
const xy = point => [point.x, point.y];
const DENSE_POINTS = 20;
const dotRadius = ({ labels }) => labels.length > DENSE_POINTS ? 3 : 5;
const lineDot = (point, _, { entry, plot }) =>
  el('circle', { cx: point.x, cy: point.y, r: dotRadius(plot), fill: entry.paint }, undefined, pointAttrs(entry, point.i, plot));
const positivePoints = points => points.filter(point => point.value > 0);
const strokePath = (points, stroke, extra) => el('path', { ...extra, d: linePath(points), stroke, 'stroke-width': 2.5, fill: 'none' });
const strokeOrNone = (points, paint) => points.length ? strokePath(points, paint) : '';

const isOver = max => point => point.value > max;
const overAnchor = (x, plot) => x < (plot.left + plot.right) / 2 ? 'start' : 'end';
const OVER_SHIFT = { start: 8, end: -8 };

function overLabel(point, _, plot) {
  const anchor = overAnchor(point.x, plot);
  return el('text', { x: point.x + OVER_SHIFT[anchor], y: TOP + 16, 'text-anchor': anchor, class: 'over' }, esc(plot.write(point.value)));
}
const higherPoint = (top, point) => !top || point.value > top.value ? point : top;
const highestOver = (points, max) => points.filter(isOver(max)).reduce(higherPoint, null);
const overLabels = (points, plot) => render([highestOver(points, plot.max)].filter(Boolean), overLabel, plot);
const newestAndHighest = points => [...new Set([points.at(-1), points.reduce(higherPoint, null)])].filter(Boolean);

function lineSeries(entry, i, plot) {
  const points = project(entry.values, linePoint, plot).filter(isDrawn);
  const dots = (entry.dots ?? positivePoints)(points);
  return strokeOrNone(points.map(xy), entry.paint) + render(dots, lineDot, { entry, plot }) + overLabels(points, plot);
}

const GUIDE_ENDS = {
  x: (value, { x, h, bottom }) => ({ x1: x(value), x2: x(value), y1: TOP, y2: h - bottom }),
  y: (value, { y, left, right }) => ({ x1: left, x2: right, y1: y(value), y2: y(value) })
};

const DASHED = { 'stroke-dasharray': '5 5' };

function guideLine(guide, i, plot) {
  const ends = GUIDE_ENDS[guide.axis](guide.value, plot);
  const attrs = { 'data-line': guide.name, ...ends, stroke: guide.paint, 'stroke-width': 2, ...DASHED };
  return el('line', attrs, undefined, interactive(guide.text));
}

const lastValue = ({ text, paint, values }) => ({ text, paint, value: values.findLast(Number.isFinite) });
const withLevel = (end, i, y) => ({ ...end, y: y(end.value) });
const byLevel = (a, b) => a.y - b.y;
const spreadNext = (ends, end) => [...ends, { ...end, labelY: Math.max((ends.at(-1)?.labelY ?? TOP - 16) + 16, end.y) }];

function lineEnds({ series, guides, y }) {
  const ends = [...series.map(lastValue), ...guides.filter(isLevel)].filter(isDrawn);
  return project(ends, withLevel, y).sort(byLevel).reduce(spreadNext, []);
}

const endLabel = (end, i, right) =>
  el('path', { d: linePath([[right, end.y], [right + 12, end.labelY]]), stroke: end.paint }) +
  label(right + 16, end.labelY + 4, 'start', cut(end.text, 20));

const endLabels = plot => render(lineEnds(plot), endLabel, plot.right);

function drawLines(spec, options) {
  const plot = linePlot(spec, options);
  const marks = render(spec.guides, guideLine, plot) + render(spec.series, lineSeries, plot);
  const drawing = gridLines(plot) + marks + (options.endLabels ? endLabels(plot) : '') + xLabels(plot);
  return scroll(svg(spec.name, plot.w, plot.h, drawing), options.endLabels ? ' drawer-chart' : '');
}

const linesOrEmpty = (spec, options) => spec.labels.length ? drawLines(spec, options) : emptyChart();

const lineSpec = (matrix, options) => ({
  ...formatsOf(matrix, options),
  name: options.title ?? 'Line chart',
  labels: matrix.labels,
  categories: matrix.categories,
  guides: options.guides ?? [],
  series: project(matrix.groups, paintGroup, options)
});

function matrixLines(matrix, options) {
  const spec = lineSpec(matrix, options);
  return drawLines(spec, options) + (options.endLabels ? '' : matrixLegend(matrix, spec.write, options));
}

const matrixLinesOrEmpty = (matrix, options) => matrix.blank ? emptyChart() : matrixLines(matrix, options);

export const lineChart = (response, options = {}) => matrixLinesOrEmpty(matrixOf(response, options), options);

const DRAWER_LINES = { w: 640, endLabels: true };
const turnName = turn => `Turn ${turn.index}`;
const turnLabel = turn => turnName(turn) + (turn.subagent ? ' (subagent)' : '');
const reasoningNote = (name, tokens) => name === 'output' && tokens.reasoning > 0 ? ` · reasoning ${integer(tokens.reasoning)}` : '';
const turnTokenTip = (turn, i, name) =>
  `${turnLabel(turn)} · ${title(name)} · ${integer(num(turn.tokens[name]))}${reasoningNote(name, turn.tokens)}`;
const turnTokenCount = (turn, i, name) => num(turn.tokens[name]);
const tokenGroup = (name, i, turns) => ({
  key: name,
  text: title(name),
  unpriced: 0,
  values: project(turns, turnTokenCount, name),
  tips: project(turns, turnTokenTip, name)
});
const turnMatrix = turns => ({ labels: turns.map(turnName), blank: !turns.length, money: false, groups: project(TOKEN_CLASSES, tokenGroup, turns) });

export const turnTokens = turns => barsOrEmpty(turnMatrix(turns), { w: 640, h: 220, title: 'Tokens per turn' });

const isUnpriced = turn => !Number.isFinite(turn.cost_usd);
const unpricedThrough = (turns, i) => turns.slice(0, i + 1).filter(isUnpriced).length;
const cumulativeOf = turn => turn.cumulative_cost_usd;
const cumulativeTip = (turn, i, turns) => `${turnLabel(turn)} · Total USD · ${money(turn.cumulative_cost_usd, unpricedThrough(turns, i))}`;
const cumulativeSeries = turns => ({ text: 'Total USD', paint: paintOf(0), values: turns.map(cumulativeOf), tips: project(turns, cumulativeTip, turns) });
const cumulativeSpec = turns => ({
  name: 'Cumulative cost by turn',
  labels: turns.map(turnName),
  series: [cumulativeSeries(turns)],
  guides: [],
  write: money,
  axis: axisMoney
});

export const cumulativeCost = turns => linesOrEmpty(cumulativeSpec(turns), DRAWER_LINES);

const firstTurnAfter = (turns, at) => turns.findIndex(turn => Date.parse(turn.ts) >= Date.parse(at));
const compactionPosition = (after, count) => after < 0 ? count - 1 : Math.max(0, after - .5);
const compactionGuide = ({ at, pre_tokens, post_tokens }, i, turns) => ({
  axis: 'x',
  name: 'compaction',
  paint: 'var(--cooling)',
  value: compactionPosition(firstTurnAfter(turns, at), turns.length),
  text: `Compaction · ${clock(at)} UTC · ${integer(pre_tokens)} → ${integer(post_tokens)} tokens`
});
const thresholdGuide = value => ({ axis: 'y', name: 'threshold', value, paint: 'var(--tight)', text: 'Compaction threshold' });
const contextGuides = (turns, context) => [
  ...[context?.threshold].filter(Number.isFinite).map(thresholdGuide),
  ...project(context?.compactions ?? [], compactionGuide, turns)
];
const contextOf = turn => turn.subagent ? null : turn.context_tokens;
const contextSpec = (turns, context) => ({
  name: 'Context size and compaction threshold',
  labels: turns.map(turnName),
  series: [{ text: 'Context', paint: paintOf(0), values: turns.map(contextOf) }],
  guides: contextGuides(turns, context),
  write: integer,
  axis: compact
});

export const contextSize = (turns, context) => linesOrEmpty(contextSpec(turns, context), DRAWER_LINES);

const phaseText = ([name, value]) => `${name} ${milliseconds(value)}`;
const phaseTexts = phases => Object.entries(phases ?? {}).map(phaseText);
const tickTip = ({ ts, total_ms, phases }) => [`${clock(ts)} UTC`, milliseconds(total_ms), ...phaseTexts(phases)].join(' · ');
const tickTime = sample => sample.total_ms;
const tickClock = sample => clockSeconds(sample.ts);
const byNumber = (a, b) => a - b;
const percentile = (sorted, share) => sorted[Math.floor(share * (sorted.length - 1))];
const usualCeiling = sorted => percentile(sorted, 0.95) * 1.25;
const capAt = (top, ceiling) => ceiling > 0 && top > ceiling ? ceiling : top || 1;
const tickCeiling = samples => {
  const sorted = samples.map(tickTime).filter(Number.isFinite).sort(byNumber);
  return niceCeiling(capAt(sorted.at(-1) ?? 0, usualCeiling(sorted)));
};
const TICK_SERIES = { text: 'Tick time', paint: 'var(--accent)', dots: newestAndHighest };
const tickSpec = samples => ({
  name: 'Collector tick time in milliseconds',
  labels: samples.map(tickClock),
  series: [{ ...TICK_SERIES, values: samples.map(tickTime), tips: samples.map(tickTip) }],
  guides: [],
  write: milliseconds,
  axis: milliseconds
});

export const tickTiming = samples => linesOrEmpty(tickSpec(samples), { w: 1000, h: 260, max: tickCeiling(samples), bottom: BOTTOM + 8 });

const RING = { cx: 34, cy: 34, r: 26, fill: 'none' };
const ARC = { pathLength: 100, 'stroke-linecap': 'round', transform: 'rotate(-90 34 34)' };
const gaugeArc = (used, state) => el('circle', { ...RING, ...ARC, stroke: colorVar(state), 'stroke-width': 5, 'stroke-dasharray': `${px(used)} 100` });
const gaugeLabel = used => Number.isFinite(used) ? `${Math.round(100 * clamp(used, 0, 1))}%` : '—';
const gaugeTip = (pool, used) => `${pool} · ${Number.isFinite(used) ? `${gaugeLabel(used)} used` : 'No quota signal'}`;
const gaugeText = used => el('text', { x: 34, y: 39, 'text-anchor': 'middle', fill: 'var(--ink)', 'font-size': 15, 'font-weight': 700 }, gaugeLabel(used));
const GAUGE_BOX = { viewBox: '0 0 68 68', width: 64, height: 64, class: 'gauge', role: 'img' };

export function gauge(pool, reading) {
  const used = reading?.used;
  const ring = el('circle', { ...RING, stroke: 'var(--rule)', 'stroke-width': 5 });
  const arc = used > 0 ? gaugeArc(100 * clamp(used, 0, 1), stateName(reading.state)) : '';
  return el('svg', GAUGE_BOX, ring + arc + gaugeText(used), tipAttrs(gaugeTip(pool, used)));
}

const SPARK_BOX = { viewBox: '0 0 88 24', width: 88, height: 24, role: 'img' };
const STRETCHED_BOX = { ...SPARK_BOX, width: '100%', height: 36, preserveAspectRatio: 'none' };
const sparkPath = (points, stroke) =>
  el('path', { d: linePath(points), stroke, 'stroke-width': 2, fill: 'none', 'vector-effect': 'non-scaling-stroke' });
const sparkPoint = (value, i, { step, max }) => [2 + i * step, 22 - 20 * value / max];
const sparkScale = values => ({ step: 84 / Math.max(1, values.length - 1), max: peak(values) || 1 });
const sparkPoints = values => project(values, sparkPoint, sparkScale(values));
const doubled = values => values.length > 1 ? values : [num(values[0]), num(values[0])];
const sparkTip = (name, values, format) => [name, values.map(value => format(num(value))).join(' / ')].filter(Boolean).join(' · ');

export function sparkline(values, name, options = {}) {
  const points = sparkPoints(doubled(values.map(num)));
  const line = sparkPath(points, paintOf(colorIndex(name, options.roster)));
  const tip = tipAttrs(sparkTip(name, values, options.format ?? integer));
  return el('svg', options.stretch ? STRETCHED_BOX : SPARK_BOX, line, tip);
}

const trendHeading = (name, roster) => `<strong>${legendText(name, colorIndex(name, roster))}</strong>`;
const trendTotal = text => `<span class="trend-total">${text}</span>`;

export function trendCard(name, values, count, { roster } = {}) {
  const total = `${integer(count)} invocations`;
  const content = trendHeading(name, roster) + sparkline(values, name, { roster, stretch: true }) + trendTotal(total);
  return el('button', { class: 'trend-card', 'data-teammate-drawer': name }, content, tipAttrs(`Open teammate ${name} · ${total}`));
}

const heatOpacity = share => .12 + .88 * Math.sqrt(share);
const heatFill = share => share > 0 ? { fill: 'var(--accent)', opacity: px(heatOpacity(share)) } : { fill: 'none', stroke: 'var(--rule)' };
const heatBox = (x, y, width, share) => ({ x, y, width, height: 23, rx: 4, ...heatFill(share) });
const heatRect = (cell, box) => el('rect', box, undefined, interactive(cell.tip, cell.attrs));

const HEAT_LEFT = 190;
const HEAT_RIGHT = 793;
const HEAT_ROW_CUT = 26;

function heatCell(cell, j, { y, plot }) {
  const width = Math.max(1, plot.slot - 3);
  return heatRect(cell, heatBox(HEAT_LEFT + j * plot.slot, y, width, ratio(cell.value, plot.max)));
}

function heatRow(row, i, plot) {
  const y = 21 + i * 27;
  return label(HEAT_LEFT - 7, y + 17, 'end', cut(row.text, HEAT_ROW_CUT)) + render(row.cells, heatCell, { y, plot });
}

const rowValues = row => row.cells.map(valueOf);

const heatScale = slot => ({ slot, x: j => HEAT_LEFT + (j + .5) * slot });
const heatBottom = rows => 21 + rows.length * 27;
const heatLabelY = (rows, categories) => categories ? heatBottom(rows) + 12 : 13;
const heatHeight = (rows, categories) => heatBottom(rows) + (categories ? CATEGORY_BOTTOM : 9);

function heatPlot(rows, labels, categories) {
  const max = peak(rows.flatMap(rowValues)) || 1;
  return { ...heatScale((HEAT_RIGHT - HEAT_LEFT) / labels.length), labels, max, categories, w: 800, labelY: heatLabelY(rows, categories) };
}

function heatChart(name, rows, labels, categories) {
  const plot = heatPlot(rows, labels, categories);
  return scroll(svg(name, plot.w, heatHeight(rows, categories), render(rows, heatRow, plot) + xLabels(plot)));
}

const heatOrEmpty = (name, rows, labels, categories = false) =>
  rows.length && labels.length ? heatChart(name, rows, labels, categories) : emptyChart();

const pivotCell = (group, _, { row, i, plot }) => ({
  value: group.values[i],
  attrs: filterFor(plot.key, row),
  tip: `${plot.rowLabel(row)} · ${group.text} · ${plot.write(group.values[i], group.marks[i])}`
});
const pivotRow = (row, i, plot) => ({ text: plot.rowLabel(row), cells: project(plot.groups, pivotCell, { row, i, plot }) });
const seriesCell = (value, i, { group, plot }) => ({
  value,
  attrs: filterFor(plot.key, group.key),
  tip: `${group.text} · ${plot.labels[i]} · ${plot.write(value)}`
});
const seriesRow = (group, i, plot) => ({ text: group.text, cells: project(group.values, seriesCell, { group, plot }) });
const groupText = group => group.text;
const pivotHeat = (rows, plot) => heatOrEmpty(plot.title, project(rows, pivotRow, plot), plot.groups.map(groupText), true);
const seriesHeat = plot => heatOrEmpty(plot.title, project(plot.groups, seriesRow, plot), plot.labels);

export function heatMap(response, options = {}) {
  const matrix = matrixOf(response, options);
  const plot = { title: 'Heat map', rowLabel: String, ...options, ...matrix, ...formatsOf(matrix, options) };
  return response.cells ? pivotHeat(response.row_keys, plot) : seriesHeat(plot);
}

const rhythmCell = (hour, i, { weekday, day, counts }) => ({
  value: num(counts?.[i]),
  attrs: `${filterAttrs('hour', Number(hour))} data-weekday="${day}"`,
  tip: `${weekday} · ${hour}:00 UTC · ${integer(num(counts?.[i]))}`
});
const rhythmRow = (weekday, day, { hours, counts }) => ({
  text: weekday,
  cells: project(hours, rhythmCell, { weekday, day, counts: counts[day] })
});

export const rhythmHeat = rhythm =>
  heatOrEmpty('Invocations by weekday and hour', project(rhythm.weekdays, rhythmRow, rhythm), rhythm.hours);

const bucketTotal = (series, i) => sumOf(series.map(entry => entry.values[i]));
const dayTotal = (time, i, series) => [utcDate(time), bucketTotal(series, i)];
const dailyTotals = ({ buckets, series }) => new Map(project(buckets, dayTotal, series));

const CALENDAR_DAYS = 35;
const CALENDAR_LEFT = 80;
const CALENDAR_WIDTH = CALENDAR_LEFT + 588;
const SCALE_SHARES = [0, .25, .5, .75, 1];
const SCALE_PITCH = 34;
const mondayIndex = time => (new Date(time).getUTCDay() + 6) % 7;
const rowY = row => 25 + row * 27;

const calendarDay = (k, i, { first, lead, totals }) => {
  const time = first + k * DAY;
  return { time, position: lead + k, day: utcDate(time), cost: totals.get(utcDate(time)) ?? 0 };
};
const costOf = entry => entry.cost;
const calendarBox = (position, share) => heatBox(CALENDAR_LEFT + position % 7 * 84, rowY(Math.floor(position / 7)), 74, share);
const calendarCell = ({ day, cost, position }, i, max) =>
  el('rect', calendarBox(position, ratio(cost, max)), undefined, interactive(`${day} · ${money(cost)}`, filterAttrs('date', day)));
const weekdayHead = (name, i) => label(CALENDAR_LEFT + 37 + i * 84, 13, 'middle', name);
const weekHead = (row, i, monday) => label(CALENDAR_LEFT - 8, rowY(row) + 17, 'end', shortDate(monday + row * 7 * DAY));

function calendarDays(response) {
  const first = Date.parse(utcDate(response.buckets.at(-1))) - (CALENDAR_DAYS - 1) * DAY;
  const lead = mondayIndex(first);
  return { first, lead, days: project(range(CALENDAR_DAYS), calendarDay, { first, lead, totals: dailyTotals(response) }) };
}

const scaleCell = (share, i, y) => el('rect', { ...heatBox(CALENDAR_LEFT + i * SCALE_PITCH, y, SCALE_PITCH - 4, share), 'data-scale': i });

function calendarScale(y, max) {
  const ends = label(CALENDAR_LEFT - 8, y + 16, 'end', 'Less') + label(CALENDAR_LEFT + 5 * SCALE_PITCH + 4, y + 16, 'start', 'More');
  return ends + render(SCALE_SHARES, scaleCell, y) + label(CALENDAR_WIDTH, y + 16, 'end', `Highest day ${money(max)}`);
}

function calendarChart({ first, lead, days }) {
  const rows = Math.ceil((lead + days.length) / 7);
  const max = peak(days.map(costOf));
  const heads = render(WEEKDAYS, weekdayHead) + render(range(rows), weekHead, first - lead * DAY);
  const cells = render(days, calendarCell, max || 1) + calendarScale(rowY(rows) + 8, max);
  return scroll(svg('35-day spend calendar', CALENDAR_WIDTH, rowY(rows) + 39, heads + cells, ' calendar'));
}

export const spendCalendar = response => response.buckets.length ? calendarChart(calendarDays(response)) : emptyChart();

const sourceOf = link => ({ kind: 'requested', name: link.requested });
const targetKind = outcome => UNRUN_OUTCOMES.has(outcome) ? 'outcome' : 'ran_as';
const targetOf = link => ({ kind: targetKind(link.outcome), name: link.target });
const nodeKey = ({ kind, name }) => `${kind}|${name}`;

function addToNode(nodes, { node, count }) {
  const key = nodeKey(node);
  const total = (nodes.get(key)?.count ?? 0) + count;
  return nodes.set(key, { ...node, key, count: total });
}

const nodeCount = (link, i, nodeOf) => ({ node: nodeOf(link), count: num(link.count) });
const byCount = (a, b) => b.count - a.count;
const flowNodes = (links, nodeOf) => [...project(links, nodeCount, nodeOf).reduce(addToNode, new Map()).values()].sort(byCount);

const nodePitch = height => Math.max(height + 6, height / 2 + 16);
const placeNext = (scale, placed, node) => {
  const height = node.count * scale;
  const y = placed.at(-1)?.next ?? 33;
  return [...placed, { ...node, height, y, next: y + nodePitch(height) }];
};
const placeNodes = (nodes, scale) => nodes.reduce(placeNext.bind(undefined, scale), []);

const NODE_SIDES = {
  left: { x: 174, textX: 168, anchor: 'end' },
  right: { x: 620, textX: 635, anchor: 'start' }
};
const nodePaint = (node, roster) => node.kind === 'outcome' ? 'var(--muted)' : paintOf(colorIndex(node.name, roster));
const nodeAttrs = node => interactive(`${node.name} · ${integer(node.count)}`, filterAttrs(node.kind, node.name));

const FLOW_LABEL = 14;

function flowNode(node, i, { side, roster }) {
  const bar = el('rect', { x: side.x, y: node.y, width: 9, height: node.height, fill: nodePaint(node, roster) });
  const text = label(side.textX, node.y + node.height / 2 + 4, side.anchor, cut(node.name, FLOW_LABEL));
  return el('g', {}, bar + text, nodeAttrs(node));
}

const startOf = node => [node.key, node.y];
const portsOf = nodes => new Map(nodes.map(startOf));

function claimPort(ports, key, width) {
  const top = ports.get(key);
  ports.set(key, top + width);
  return px(top + width / 2);
}

const ribbonTip = link => `${link.requested} → ${link.target} · ${link.outcome} · ${integer(num(link.count))} invocations`;
const ribbonAttrs = link => interactive(ribbonTip(link), filterAttrs('requested', link.requested));
const ribbonLook = (link, roster) => ({
  stroke: paintOf(colorIndex(link.requested, roster)),
  opacity: link.requested === link.target ? .6 : .38,
  fill: 'none'
});

function flowRibbon(link, i, { left, right, scale, roster }) {
  const width = num(link.count) * scale;
  const from = claimPort(left, nodeKey(sourceOf(link)), width);
  const to = claimPort(right, nodeKey(targetOf(link)), width);
  const attrs = { d: `M183 ${from} C370 ${from},430 ${to},620 ${to}`, 'stroke-width': Math.max(.8, width), ...ribbonLook(link, roster) };
  return el('path', attrs, undefined, ribbonAttrs(link));
}

const linkCount = link => link.count;

function flowLayout(links) {
  const scale = ratio(280, sumOf(links.map(linkCount)));
  const left = placeNodes(flowNodes(links, sourceOf), scale);
  const right = placeNodes(flowNodes(links, targetOf), scale);
  return { scale, left, right, height: Math.max(left.at(-1).next, right.at(-1).next) + 13 };
}

const flowNodeMarks = ({ left, right }, roster) =>
  render(left, flowNode, { side: NODE_SIDES.left, roster }) + render(right, flowNode, { side: NODE_SIDES.right, roster });
const FLOW_HEADS = label(174, 15, 'end', 'REQUESTED') + label(800, 15, 'end', 'RAN AS / OUTCOME');

function drawFlow(links, roster) {
  const layout = flowLayout(links);
  const ports = { left: portsOf(layout.left), right: portsOf(layout.right) };
  const ribbons = render(links, flowRibbon, { ...ports, scale: layout.scale, roster });
  return scroll(svg('Requested to ran-as invocation flow', 800, layout.height, FLOW_HEADS + ribbons + flowNodeMarks(layout, roster)));
}

export const flowChart = ({ links }, { roster } = {}) => links.length ? drawFlow(links, roster) : emptyChart();

const flowItemName = (node, roster) => node.kind === 'outcome' ? esc(node.name) : legendText(node.name, colorIndex(node.name, roster));
const flowItemColor = (node, roster) => node.kind === 'outcome' ? 'muted' : `c${colorIndex(node.name, roster)}`;

function flowItem(node, i, { ceiling, roster }) {
  const track = cellTrack(node.count, ceiling, flowItemColor(node, roster));
  return `<li><span>${flowItemName(node, roster)}</span><span class="meta">${integer(node.count)}</span>${track}</li>`;
}

const flowItems = (nodes, roster) => `<ul class="flow-list">${render(nodes, flowItem, { ceiling: nodes[0].count, roster })}</ul>`;

export const flowList = (links, { roster } = {}) => links.length ? flowItems(flowNodes(links, targetOf), roster) : emptyChart();

const BURN_LEFT = 80;
const BURN_WIDTH = 548;
const burnX = (time, { start, end }) => BURN_LEFT + BURN_WIDTH * ratio(clamp(time, start, end) - start, end - start);
const burnY = used => levelOf(clamp(num(used), 0, 1), 196);
const burnPoint = ([time, used], i, frame) => [burnX(time, frame), burnY(used)];
const dateValue = text => knownTime(text);

function burnFrame({ minutes, resets_at }, now) {
  const reset = dateValue(resets_at);
  const hasReset = Number.isFinite(reset);
  const end = hasReset ? reset : now;
  const start = end - minutes * 60000;
  return { start, end, hasReset, at: clamp(now, start, end), upcoming: hasReset && reset > now };
}

const lower = text => (text ?? '').toLowerCase();
const sameWindow = (entry, { pool, window }) =>
  entry.pool === pool && entry.window === window.name && lower(entry.scope_model) === lower(window.scope_model);
const historyPoint = entry => ({ time: Date.parse(entry.ts), used: entry.used, manual: entry.source === 'manual' });
const isInside = (point, { start, at }) => point.time >= start && point.time <= at && Number.isFinite(point.used);
const byTime = (a, b) => a.time - b.time;

const usedBefore = (points, i, window) => points[i - 1]?.used ?? window.probe_used ?? points[i].used;
const withBefore = (point, i, { points, window }) => ({ ...point, before: usedBefore(points, i, window) });
const windowPoints = burn => burn.entries.filter(entry => sameWindow(entry, burn)).map(historyPoint);
const pointsInside = (points, frame) => points.filter(point => isInside(point, frame)).sort(byTime);

function burnHistory(burn, frame) {
  const points = pointsInside(windowPoints(burn), frame);
  return project(points, withBefore, { points, window: burn.window });
}

const timeAndUsed = point => [point.time, point.used];
const readingOf = window => window.manual ? window.probe_used : window.used;
const currentPoints = (window, frame) => Number.isFinite(readingOf(window)) ? [{ time: frame.at, used: readingOf(window) }] : [];

const burnPath = (points, paint, frame, extra) => strokePath(project(points, burnPoint, frame), paint, extra);
const idealLine = frame => frame.hasReset ? burnPath([[frame.start, 0], [frame.end, 1]], 'var(--muted)', frame, { 'data-line': 'ideal', ...DASHED }) : '';
const actualLine = (points, frame) =>
  points.length ? burnPath(points.map(timeAndUsed), 'var(--accent)', frame, { 'data-line': 'actual' }) : '';

const growth = (used, { start, at }) => ratio(num(used), at - start);
const limitPoints = (full, { at, end }) => full < end ? [[Math.max(at, full), 1], [end, 1]] : [];

function forecastPoints(used, frame) {
  const rate = growth(used, frame);
  const atLimit = limitPoints(frame.at + ratio(1 - used, rate), frame);
  const atReset = [[frame.end, used + rate * (frame.end - frame.at)]];
  return [[frame.at, used], ...(atLimit.length ? atLimit : atReset)];
}

const forecastPath = (used, frame) => burnPath(forecastPoints(used, frame), 'var(--tight)', frame, { ...DASHED, 'data-line': 'forecast' });
const FORECAST_FROM = .05;
const elapsedShare = ({ start, end, at }) => ratio(at - start, end - start);
const canForecast = (used, frame) => frame.upcoming && elapsedShare(frame) >= FORECAST_FROM && growth(used, frame) > 0;
const forecastLine = (used, frame) => canForecast(used, frame) ? forecastPath(used, frame) : '';

const isManual = point => point.manual;
const stepPath = (right, before, used) => `M${px(Math.max(BURN_LEFT, right - 20))} ${px(burnY(before))}H${px(right)}V${px(burnY(used))}`;

function burnStep({ time, used, before }, i, frame) {
  const path = { 'data-line': 'override', d: stepPath(burnX(time, frame), before, used), stroke: 'var(--ok)', 'stroke-width': 3, fill: 'none' };
  return el('path', path, undefined, mark(`Manual override · ${percent(before)} → ${percent(used)}`, 'role="img"'));
}

const burnTip = ({ time, used }) => `Actual · ${dateAndClock(time)} UTC · ${percent(used)}`;
const burnDot = (point, i, frame) =>
  el('circle', { cx: burnX(point.time, frame), cy: burnY(point.used), r: 5, fill: 'var(--accent)' }, undefined, `role="img" ${tipAttrs(burnTip(point))}`);
const RESET_LINE = { y1: TOP, y2: 164, stroke: 'var(--cooling)', 'stroke-dasharray': '3 5' };
const resetLine = frame => frame.hasReset ? el('line', { 'data-line': 'reset', x1: BURN_LEFT + BURN_WIDTH, x2: BURN_LEFT + BURN_WIDTH, ...RESET_LINE }) : '';
const elapsedText = (part, { start, end }) => part ? duration((end - start) * part / 60000) : 'Start';
const BURN_HEIGHT = 220;
const BURN_AXIS_Y = 212;
const elapsedLabel = (part, i, frame) => label(BURN_LEFT + BURN_WIDTH * part, BURN_AXIS_Y, 'middle', elapsedText(part, frame));
const NOW_LINE = { y1: TOP, y2: 164, stroke: 'var(--muted)', 'stroke-width': 1, 'stroke-dasharray': '2 4' };
const NOW_LEFT = BURN_LEFT + 16;

function nowGuide(frame) {
  const x = burnX(frame.at, frame);
  const textX = Math.max(NOW_LEFT, x);
  const guide = el('line', { 'data-line': 'now', x1: x, x2: x, ...NOW_LINE });
  return guide + label(textX, 10, x < NOW_LEFT + 16 ? 'start' : 'middle', 'Now');
}

const burnAxis = frame =>
  render([0, .25, .5, .75], elapsedLabel, frame) + label(640, BURN_AXIS_Y, 'end', frame.hasReset ? 'Reset' : 'Now') +
  (frame.upcoming ? nowGuide(frame) : '');
const wholePercent = value => `${Math.round(100 * value)}%`;
const burnGrid = frame => gridLines({ right: 628, h: 196, max: 1, axis: wholePercent, left: BURN_LEFT }) + resetLine(frame) + burnAxis(frame);

const isPinned = (window, history) => Boolean(window.manual) && Number.isFinite(window.used) && !history.at(-1)?.manual;
const pinnedBefore = (window, history) => window.probe_used ?? history.at(-1)?.used ?? window.used;
const pinnedStep = (window, history, frame) => isPinned(window, history) ? [{ time: frame.at, used: window.used, before: pinnedBefore(window, history) }] : [];

const endPoints = points => points.length > 1 ? [points[0], points.at(-1)] : points;

function burnMarks(burn, frame) {
  const history = burnHistory(burn, frame);
  const actual = [...history, ...currentPoints(burn.window, frame)];
  const steps = render([...history.filter(isManual), ...pinnedStep(burn.window, history, frame)], burnStep, frame);
  return forecastLine(burn.window.used, frame) + actualLine(actual, frame) + render(endPoints(actual), burnDot, frame) + steps;
}

function drawBurn(burn) {
  const frame = burnFrame(burn.window, burn.now);
  const drawing = burnGrid(frame) + idealLine(frame) + burnMarks(burn, frame);
  return scroll(svg(`${burn.pool} ${burn.label ?? burn.window.name} quota burn-down`, 640, BURN_HEIGHT, drawing), ' fit');
}

export const burnChart = burn => burn.window.minutes > 0 ? drawBurn(burn) : emptyChart();

function laneSpan(row, i, midnight) {
  const start = Date.parse(row.started_at);
  const end = start + num(row.minutes) * 60000;
  return { row, start, end, onDay: start < midnight + DAY && (end > midnight || start >= midnight) };
}

const isOnDay = span => span.onDay;
const byStart = (a, b) => a.start - b.start;
const dayX = (time, midnight) => TIMELINE_LEFT + TIMELINE_WIDTH * clamp((time - midnight) / DAY, 0, 1);
const laneTip = row => [row.role, row.teammate, `${clock(row.started_at)} UTC`, `${integer(num(row.minutes))} min`, money(row.cost_usd, row.unpriced_events)].join(' · ');
const laneAttrs = row => interactive(laneTip(row), `data-session="${esc(row.record_id)}"`);
const bubbleRadius = (cost, max) => 3 + 5 * Math.sqrt(Math.max(0, num(cost)) / max);

const laneEnds = (x, end) => ({ x, right: Math.min(876, Math.max(x + 9, end)) });
const laneLook = (row, { max, roster }) => ({ paint: paintOf(colorIndex(row.teammate, roster)), r: bubbleRadius(row.cost_usd, max) });
const laneBox = ({ row, start, end }, i, day) => ({
  ...laneEnds(dayX(start, day.midnight), dayX(end, day.midnight)),
  ...laneLook(row, day),
  y: 28 + i * 19
});

const laneTarget = ({ x, right, y }) => el('rect', { x, y: y - 8, width: Math.max(10, right - x), height: 16, fill: 'transparent' });
const laneBar = ({ x, right, y, paint }) => el('line', { x1: x, x2: right, y1: y, y2: y, stroke: paint, 'stroke-width': 2, opacity: .65 });
const laneBubble = ({ x, y, paint, r }) => el('circle', { cx: Math.min(876, x + 5), cy: y, r, fill: paint });

function timelineLane(span, i, day) {
  const box = laneBox(span, i, day);
  const marks = laneTarget(box) + laneBar(box) + laneBubble(box);
  return label(146, box.y + 4, 'end', cut(String(span.row.role), 20)) + el('g', {}, marks, laneAttrs(span.row));
}

function hourGuide(i, _, h) {
  const x = TIMELINE_LEFT + i * 90;
  return el('line', { class: 'gridline', x1: x, x2: x, y1: 20, y2: h - 5 }) + label(x, 14, 'middle', `${String(i * 3).padStart(2, '0')}:00`);
}

const rowCost = span => span.row.cost_usd;
const TIMELINE_BOX = { class: 'chart-scroll timeline', tabindex: 0, role: 'region', 'aria-label': 'Scrollable session timeline' };

function drawTimeline(spans, midnight, roster) {
  const h = 38 + spans.length * 19;
  const lanes = render(spans, timelineLane, { midnight, max: peak(spans.map(rowCost)) || 1, roster });
  return el('div', TIMELINE_BOX, svg('Session bubble timeline', 910, h, render(range(9), hourGuide, h) + lanes));
}

const daySpans = (rows, midnight) => project(rows, laneSpan, midnight).filter(isOnDay).sort(byStart);

export function timeline(rows, day, { roster } = {}) {
  const midnight = Date.parse(`${day}T00:00:00Z`);
  const spans = daySpans(rows, midnight);
  return spans.length ? drawTimeline(spans, midnight, roster) : emptyChart();
}

const brushX = (time, { from, to }) => clamp(1000 * ratio(time - from, to - from), 0, 1000);
const BRUSH_FRAME = { y: 1, height: 42, rx: 5, fill: 'var(--accent)', 'fill-opacity': .2, stroke: 'var(--accent)' };
const brushGrips = (left, right) => el('path', { d: `M${px(left + 4)} 14v16M${px(right - 4)} 14v16`, stroke: 'var(--accent)', 'stroke-width': 2 });

const brushEdge = (time, i, domain) => brushX(time, domain);

function brushWindow(domain) {
  const [left, right] = project(domain.selection, brushEdge, domain);
  const frame = el('rect', { class: 'brush-selection', x: left, width: Math.max(2, right - left), ...BRUSH_FRAME });
  return frame + brushGrips(left, right);
}

const brushSelection = domain => domain.selection ? brushWindow(domain) : '';
const brushDay = ([day, cost]) => ({ time: Date.parse(day), cost });
const brushPoint = ({ time, cost }, i, { domain, max }) => [brushX(time, domain), 42 - 37 * cost / max];
const acrossBrush = ([point]) => [[0, point[1]], [1000, point[1]]];
const spreadPoints = points => points.length === 1 ? acrossBrush(points) : points;
const closeArea = points => `${linePath(points)}L${px(points.at(-1)[0])} 43H${px(points[0][0])}Z`;
const BRUSH_LINE = { fill: 'none', stroke: 'var(--accent)', 'stroke-width': 1.4 };

function drawContour(days, domain) {
  const points = spreadPoints(project(days, brushPoint, { domain, max: peak(days.map(costOf)) || 1 }));
  return el('path', { d: closeArea(points), fill: 'var(--accent)', 'fill-opacity': .22 }) + el('path', { d: linePath(points), ...BRUSH_LINE });
}

const contourOrNone = (days, domain) => days.length ? drawContour(days, domain) : '';

function brushTarget({ time, cost }, i, domain) {
  const x = brushX(time, domain);
  const box = { x, y: 0, width: brushX(time + DAY, domain) - x, height: 44, fill: 'transparent' };
  return el('rect', box, undefined, tipAttrs(`${shortDate(time)} · ${money(cost)}`));
}

const BRUSH_BOX = { viewBox: '0 0 1000 44', preserveAspectRatio: 'none', 'aria-hidden': 'true' };

export function brushContour(response, domain) {
  const days = [...dailyTotals(response)].map(brushDay);
  return el('svg', BRUSH_BOX, contourOrNone(days, domain) + brushSelection(domain) + render(days, brushTarget, domain));
}
