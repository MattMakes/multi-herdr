import { esc } from './format.js';

const WIDTH = 960;
const HEIGHT = 100;
const LEFT = 16;
const TOP = 30;
const BAR_FLOOR = TOP + 44;
const MIN_BAR = 8;
const BAR_RANGE = 34;
const LABEL_MIN_WIDTH = 14;
const STATE_ORDER = ['held', 'running', 'landing', 'queued', 'future', 'done', 'cancelled'];

const render = part => part.board.tasks?.length ? picture(part.board, replayTime(part)) : '';

const picture = (board, asOf) => {
  const columns = columnsOf(board);
  const layout = { columnWidth: (WIDTH - 2 * LEFT) / columns.length, tallest: Math.max(...columns.map(taskCount)) };
  return `<div class="rb-picture"><p class="rb-picture-title">Flow strip <span class="meta">queue batches, then wave or blocked-by depth</span></p>`
    + `<svg class="rb-svg" viewBox="0 0 ${WIDTH} ${HEIGHT}" role="group" aria-label="Flow strip of the run">`
    + `${columns.map(drawColumn(layout)).join('')}${batchRules(columns, layout)}${milestones(board.milestones ?? [], columns, layout, asOf)}${asOfMarker(asOf, columns, layout)}</svg></div>`;
};

const replayTime = part => part.board.as_of || part.state.as_of || '';
const taskCount = column => column.tasks.length;
const timeOf = text => Date.parse(text);

const batchesOf = board => board.batches?.length ? board.batches : [{ index: 0, label: '', tasks: board.tasks.map(task => task.id) }];

function columnsOf(board) {
  const tasks = new Map(board.tasks.map(task => [task.id, task]));
  const titles = new Map((board.groups ?? []).map(group => [group.id, group.title_pattern]));
  const columns = new Map();
  for (const batch of batchesOf(board)) addBatch(columns, batch, tasks);
  return [...columns.values()].map(column => ({ ...column, items: flowItems(column.tasks, titles) }));
}

function addBatch(columns, batch, tasks) {
  for (const task of batch.tasks.map(id => tasks.get(id)).filter(Boolean)) columnFor(columns, batch, task).tasks.push(task);
}

function columnFor(columns, batch, task) {
  const key = `${batch.index}|${task.column}`;
  if (!columns.has(key)) columns.set(key, { batch: batch.index, batchLabel: batch.label, label: task.column ?? '', tasks: [] });
  return columns.get(key);
}

const columnStart = column => Math.min(...column.tasks.map(task => timeOf(task.created_at)).filter(Number.isFinite));

function flowItems(tasks, titles) {
  const items = new Map();
  for (const task of tasks) itemFor(items, task, titles).tasks.push(task);
  return [...items.values()].map(withState).sort(byState);
}

function itemFor(items, task, titles) {
  const id = task.group ?? task.id;
  if (!items.has(id)) items.set(id, task.group ? { id, kind: 'group', title: titles.get(id) ?? '', tasks: [] } : { id, kind: 'task', title: task.title, tasks: [] });
  return items.get(id);
}

const stateRank = state => STATE_ORDER.indexOf(state) < 0 ? STATE_ORDER.length : STATE_ORDER.indexOf(state);
const leadingState = tasks => tasks.map(task => task.state).sort((a, b) => stateRank(a) - stateRank(b))[0];
const withState = item => ({ ...item, state: leadingState(item.tasks) });
const byState = (a, b) => stateRank(a.state) - stateRank(b.state);

const barHeight = (count, tallest) => MIN_BAR + (Math.log(count + 1) / Math.log(tallest + 1)) * BAR_RANGE;
const columnX = (layout, index) => LEFT + index * layout.columnWidth;

const drawColumn = layout => (column, index) => {
  const height = barHeight(column.tasks.length, layout.tallest);
  const marks = stackedMarks(column, { x: columnX(layout, index) + 1, width: Math.max(layout.columnWidth - 2, 1), height });
  return `<g class="rb-strip-col"><title>${esc(columnTip(column))}</title>${marks}${columnLabel(column, layout, index)}</g>`;
};

const columnTip = column => [column.batchLabel, `column ${column.label}: ${column.tasks.length} tasks`].filter(Boolean).join(' · ');

const tasksBefore = (items, index) => items.slice(0, index).reduce((sum, item) => sum + item.tasks.length, 0);
const share = (count, column, box) => box.height * count / column.tasks.length;
const markBox = (column, box) => (item, index, items) =>
  ({ ...box, y: BAR_FLOOR - box.height + share(tasksBefore(items, index), column, box), height: share(item.tasks.length, column, box) });
const stackedMarks = (column, box) => column.items.map((item, index, items) => flowMark(item, markBox(column, box)(item, index, items))).join('');

const plural = (count, noun) => `${count} ${noun}${count === 1 ? '' : 's'}`;
const itemName = item => item.kind === 'group' ? `${item.id} ${item.title} · ${plural(item.tasks.length, 'task')}` : `${item.id} ${item.title}`;
const itemLabel = item => `${itemName(item)} · ${item.state}`;
const rounded = value => Math.round(value * 10) / 10;

const flowMark = (item, box) =>
  `<g data-action="run-dive" data-dive="${esc(`${item.kind}:${item.id}`)}" tabindex="0" role="button" aria-label="${esc(itemLabel(item))}"><title>${esc(itemLabel(item))}</title>`
  + `<rect class="rb-hit rb-fill-${esc(item.state)}" x="${rounded(box.x)}" y="${rounded(box.y)}" width="${rounded(box.width)}" height="${rounded(box.height)}"/></g>`;

const columnLabel = (column, layout, index) => layout.columnWidth < LABEL_MIN_WIDTH ? ''
  : `<text x="${rounded(columnX(layout, index) + layout.columnWidth / 2)}" y="${BAR_FLOOR + 12}" text-anchor="middle">${esc(column.label)}</text>`;

const startsBatch = (column, index, columns) => index > 0 && columns[index - 1].batch !== column.batch;
const batchRule = layout => index => `<line class="rb-lane-rule" x1="${rounded(columnX(layout, index))}" x2="${rounded(columnX(layout, index))}" y1="${TOP - 4}" y2="${BAR_FLOOR + 14}"/>`;
const batchRules = (columns, layout) => columns.map((column, index) => startsBatch(column, index, columns) ? index : -1).filter(index => index >= 0).map(batchRule(layout)).join('');

const reachedColumn = at => column => columnStart(column) >= at;
const indexOrEnd = (index, columns) => index < 0 ? columns.length : index;
const xAt = (columns, layout, at) => rounded(columnX(layout, indexOrEnd(columns.findIndex(reachedColumn(at)), columns)));

const groupByX = (columns, layout) => (byX, milestone) => {
  const x = xAt(columns, layout, timeOf(milestone.at));
  return byX.set(x, [...(byX.get(x) ?? []), milestone]);
};

const milestones = (list, columns, layout, asOf) =>
  [...list.reduce(groupByX(columns, layout), new Map())].map(([x, group]) => milestoneMark(x, group, asOf)).join('');

const stampOf = milestone => `${milestone.at.slice(5, 16).replace('T', ' ')} ${milestone.label}`;
const isReached = (group, asOf) => !asOf || timeOf(group[0].at) <= timeOf(asOf);
const gateClass = group => /gate red/.test(group[0].label) ? ' rb-gate-red' : (/gate green/.test(group[0].label) ? ' rb-gate-green' : '');
const dimClass = (group, asOf) => isReached(group, asOf) ? '' : ' rb-dim';

const milestoneMark = (x, group, asOf) =>
  `<g class="rb-ms-chip${dimClass(group, asOf)}${gateClass(group)}" tabindex="0" role="img" aria-label="${esc(group.map(item => item.label).join(', '))}">`
  + `<title>${esc(group.map(stampOf).join('\n'))}</title>`
  + `<line class="rb-ms-line${gateClass(group)}" x1="${x}" x2="${x}" y1="${TOP - 6}" y2="${BAR_FLOOR + 14}"/>`
  + `<rect x="${x - 6}" y="${TOP - 18}" width="12" height="12" rx="6"/><text x="${x}" y="${TOP - 9}" text-anchor="middle">${group.length}</text></g>`;

const clockOf = iso => new Date(iso).toISOString().slice(11, 16);

const asOfMarker = (asOf, columns, layout) => asOf ? markerAt(xAt(columns, layout, timeOf(asOf)), asOf) : '';
const markerAt = (x, asOf) =>
  `<line class="rb-asof-line" x1="${x}" x2="${x}" y1="${TOP - 14}" y2="${BAR_FLOOR + 14}"/><text x="${Math.min(x + 4, WIDTH - 72)}" y="${HEIGHT - 2}">as of ${clockOf(asOf)}</text>`;

export default { render, actions: {} };
