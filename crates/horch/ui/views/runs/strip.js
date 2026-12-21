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
const WAVE_LANDED = /^wave (\d+) landed$/;

const render = part => part.board.tasks?.length ? picture(part.board, replayTime(part), isReplay(part)) : '';

const picture = (board, asOf, replaying) => {
  const columns = columnsOf(board);
  const layout = { columnWidth: (WIDTH - 2 * LEFT) / columns.length, tallest: Math.max(...columns.map(taskCount)) };
  const place = placement(board.milestones ?? [], columns, layout);
  return `<div class="rb-picture rb-strip"><p class="rb-picture-title">Flow strip <span class="meta">queue batches, then wave or blocked-by depth</span></p>`
    + `<svg class="rb-svg" viewBox="0 0 ${WIDTH} ${HEIGHT}" role="group" aria-label="Flow strip of the run">`
    + `${columns.map(drawColumn(layout)).join('')}${batchRules(columns, layout)}${timeMarks(board, place, asOf, replaying)}</svg></div>`;
};

const timeMarks = (board, place, asOf, replaying) =>
  `${milestones(board.milestones ?? [], place, asOf)}${asOfMarker(asOf, markerX(asOf, place, replaying))}`;

const isReplay = part => Boolean(part.board.as_of || part.state.as_of);
const replayTime = part => part.board.as_of || part.state.as_of || part.board.verdicts?.checkin?.flow_strip?.as_of || part.board.generated_at || '';
const taskCount = column => column.tasks.length;
const timeOf = text => Date.parse(text);

const batchesOf = board => board.batches?.length ? board.batches : [{ index: 0, label: '', tasks: board.tasks.map(task => task.id) }];

const taskEntry = task => [task.id, task];
const titleEntry = group => [group.id, group.title_pattern];

function columnsOf(board) {
  const tasks = new Map(board.tasks.map(taskEntry));
  const titles = new Map((board.groups ?? []).map(titleEntry));
  const columns = placedTasks(board, tasks).reduce(addToColumn, new Map());
  return [...columns.values()].map(withItems(titles));
}

const placeIn = (batch, tasks) => id => ({ batch, task: tasks.get(id) });
const isPlaced = placed => Boolean(placed.task);
const placedTasks = (board, tasks) => batchesOf(board).flatMap(batch => batch.tasks.map(placeIn(batch, tasks))).filter(isPlaced);

const withTask = (holder, task) => ({ ...holder, tasks: [...holder.tasks, task] });
const columnKey = placed => `${placed.batch.index}|${placed.task.column}`;
const newColumn = placed => ({ batch: placed.batch.index, batchLabel: placed.batch.label, label: placed.task.column ?? '', tasks: [] });
const addToColumn = (columns, placed) => columns.set(columnKey(placed), withTask(columns.get(columnKey(placed)) ?? newColumn(placed), placed.task));
const withItems = titles => column => ({ ...column, items: flowItems(column.tasks, titles) });

const itemKey = task => task.group ?? task.id;
const newItem = (task, titles) => task.group
  ? { id: task.group, label: task.group, kind: 'group', title: titles.get(task.group) ?? '', tasks: [] }
  : { id: task.id, label: task.label ?? task.id, kind: 'task', title: task.title, tasks: [] };
const addToItem = titles => (items, task) => items.set(itemKey(task), withTask(items.get(itemKey(task)) ?? newItem(task, titles), task));
const flowItems = (tasks, titles) => [...tasks.reduce(addToItem(titles), new Map()).values()].map(withState).sort(byState);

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

const columnTip = column => [column.batchLabel, `column ${column.label}: ${plural(column.tasks.length, 'task')}`].filter(Boolean).join(' · ');

const tasksBefore = (items, index) => items.slice(0, index).reduce((sum, item) => sum + item.tasks.length, 0);
const share = (count, column, box) => box.height * count / column.tasks.length;
const markBox = (column, box) => (item, index, items) =>
  ({ ...box, y: BAR_FLOOR - box.height + share(tasksBefore(items, index), column, box), height: share(item.tasks.length, column, box) });
const stackedMarks = (column, box) => column.items.map((item, index, items) => flowMark(item, markBox(column, box)(item, index, items))).join('');

const plural = (count, noun) => `${count} ${noun}${count === 1 ? '' : 's'}`;
const itemName = item => item.kind === 'group' ? `${item.label} ${item.title} · ${plural(item.tasks.length, 'task')}` : `${item.label} ${item.title}`;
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

const waveColumn = (columns, label) => columns.findIndex(column => column.label === `W${WAVE_LANDED.exec(label)?.[1]}`);
const waveX = (columns, layout) => milestone => {
  const index = waveColumn(columns, milestone.label);
  return index < 0 ? null : rounded(columnX(layout, index + 1));
};
const anchorOf = xOf => milestone => ({ at: timeOf(milestone.at), x: xOf(milestone) });
const hasX = anchor => anchor.x !== null;
const furthestBefore = at => (x, anchor) => anchor.at <= at ? Math.max(x, anchor.x) : x;
const xAtTime = anchors => at => anchors.reduce(furthestBefore(at), LEFT);

const milestoneX = (xOf, atTime) => milestone => xOf(milestone) ?? atTime(timeOf(milestone.at));

function placement(list, columns, layout) {
  const xOf = waveX(columns, layout);
  const atTime = xAtTime(list.map(anchorOf(xOf)).filter(hasX));
  return { atTime, ofMilestone: milestoneX(xOf, atTime) };
}

const groupByX = place => (byX, milestone) => {
  const x = place.ofMilestone(milestone);
  return byX.set(x, [...(byX.get(x) ?? []), milestone]);
};

const milestones = (list, place, asOf) =>
  [...list.reduce(groupByX(place), new Map())].map(([x, group]) => milestoneMark(x, group, asOf)).join('');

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

const markerX = (asOf, place, replaying) => replaying ? place.atTime(timeOf(asOf)) : WIDTH - LEFT;
const asOfMarker = (asOf, x) => asOf ? markerAt(x, asOf) : '';
const labelPlace = x => x + 4 > WIDTH - 72 ? `x="${x - 4}" text-anchor="end"` : `x="${x + 4}"`;
const markerAt = (x, asOf) =>
  `<line class="rb-asof-line" x1="${x}" x2="${x}" y1="${TOP - 14}" y2="${BAR_FLOOR + 14}"/><text ${labelPlace(x)} y="${HEIGHT - 2}">as of ${clockOf(asOf)}</text>`;

export default { render, actions: {} };
