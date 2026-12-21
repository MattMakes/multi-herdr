import { esc, fmtSeconds } from './format.js';

const IDLE_S = 3600;
const WIDTH = 1000;
const HEAD = 200;
const X0 = HEAD + 8;
const X1 = WIDTH - 8;
const GAP_PX = 24;
const AXIS_TOP = 46;
const LANE_TOP = 54;
const CHAR_PX = 6.1;
const ROW = 10;
const ROW_GAP = 4;
const LANE_PAD = 6;
const LANE_MIN = 36;
const BOTTOM_PAD = 8;
const NAME_CHARS = 30;
const WORKTREE_CHARS = 27;
const MILESTONE_CHARS = 24;
const LABEL_GAP_PX = 6;
const MILESTONE_ROWS =[{ line: 4, text: 13 }, { line: 18, text: 27 }];
const WAIT_FILLS = { blocked_by: 'rb-fill-dep', own_overlap: 'rb-fill-own', exclusive: 'rb-fill-excl', shared_checkout: 'rb-fill-checkout', no_worker: 'rb-fill-noworker' };
const KIND_FILLS = { work: 'rb-fill-work', land: 'rb-fill-landing-seg' };
const LEGEND = [
  ['blocked-by', 'rb-fill-dep'], ['Own overlap', 'rb-fill-own'], ['exclusive', 'rb-fill-excl'], ['shared checkout', 'rb-fill-checkout'],
  ['no worker', 'rb-fill-noworker'], ['work', 'rb-fill-work'], ['landing (hatched)', 'rb-fill-landing-seg'], ['idle over 1 h', 'rb-idle']
];
const HATCH = '<defs><pattern id="rb-hatch" width="4" height="4" patternUnits="userSpaceOnUse" patternTransform="rotate(45)"><rect width="2" height="4" class="rb-fill-none"></rect></pattern></defs>';
const LANE_MODES = {
  worktree: { title: 'By worktree', lanesOf: data => data.lanes_by_worktree, empty: 'No task of this run has a worktree yet.', note: hiddenWorktrees },
  resource: { title: 'By resource', lanesOf: data => data.lanes, empty: 'No task of this run has a lane yet.', note: () => '' }
};

export function render(part) {
  const data = part.board.verdicts?.triage?.lanes ?? {};
  const chainShown = part.state.chain === true;
  const modeId = part.state.lanes || defaultMode(data);
  return `<section class="rb-picture" id="rb-triage-lanes"><div class="rb-picture-title">Timeline lanes · waits coloured by cause ${modeToggle(modeId)}${chainToggle(chainShown)}</div>`
    + `${legend()}${lanesBody(data, LANE_MODES[modeId], part.board.milestones ?? [], chainIds(data, chainShown))}</section>`;
}

const defaultMode = data => data.default_lanes_mode === 'worktree' ? 'worktree' : 'resource';
const modeButton = current => ([id, mode]) =>
  `<button id="rb-lanes-${id}" data-action="run-lanes" data-lanes="${id}" aria-pressed="${id === current}">${mode.title}</button>`;
const modeToggle = current =>
  `<div class="segmented rb-lane-modes" role="group" aria-label="Lanes">${Object.entries(LANE_MODES).map(modeButton(current)).join('')}</div>`;

function lanesBody(data, mode, milestones, chain) {
  const lanes = mode.lanesOf(data) ?? [];
  return lanes.length ? `${diagram(data, lanes, milestones, chain)}${mode.note(data)}` : `<p class="note">${mode.empty}</p>`;
}

const moreWorktrees = count => count === 1 ? '1 more worktree with 1 task' : `${count} more worktrees with 1 task each`;
function hiddenWorktrees(data) {
  return data.worktree_lanes_hidden > 0 ? `<p class="note">And ${moreWorktrees(data.worktree_lanes_hidden)}.</p>` : '';
}

const chainToggle = shown =>
  `<button class="rb-small" data-action="run-chain" aria-pressed="${shown}">Longest chain: ${shown ? 'shown' : 'show'}</button>`;
const chainIds = (data, shown) => shown ? data.longest_chain ?? [] : [];

export const swatch = fill => `<svg width="10" height="10" aria-hidden="true"><circle cx="5" cy="5" r="5" class="${fill}"></circle></svg>`;
const legendItem = ([label, fill]) => `<span>${swatch(fill)}${esc(label)}</span>`;
const legend = () => `<div class="rb-legend">${LEGEND.map(legendItem).join('')}</div>`;

function diagram(data, lanes, milestones, chain) {
  const gaps = longGaps(data);
  const scale = timeScale(ms(data.window.start), ms(data.window.end), gaps);
  const placed = placeLanes(lanes, scale);
  const backdrop = idleColumns(gaps, placed.height, scale) + milestoneMarks(milestones, placed.height, scale);
  return `<div class="chart-scroll"><svg class="rb-svg" viewBox="0 0 ${WIDTH} ${placed.height}" role="group" aria-label="Timeline lanes">${HATCH}${backdrop}`
    + `${placed.lanes.map(laneMarkup(scale, new Set(chain))).join('')}${chainEdges(chain, placed.rows, scale)}</svg></div>`;
}

const ms = text => Date.parse(text);
const isLong = gap => gap.duration_s > IDLE_S;
const longGaps = data => (data.idle_gaps ?? []).filter(isLong);
const gapMs = gap => ms(gap.end) - ms(gap.start);
const activeMs = (start, end, gaps) => end - start - gaps.reduce((sum, gap) => sum + gapMs(gap), 0);
const pixelsPerMs = (start, end, gaps) => (X1 - X0 - gaps.length * GAP_PX) / Math.max(1, activeMs(start, end, gaps));

const pointAt = (before, t, perMs) => ({ t, x: before.x + (t - before.t) * perMs });
const afterGap = (entry, gap) => ({ t: ms(gap.end), x: entry.x + GAP_PX });
const withGap = perMs => (points, gap) => {
  const entry = pointAt(points.at(-1), ms(gap.start), perMs);
  return [...points, entry, afterGap(entry, gap)];
};
const breakpoints = (start, end, gaps) => [...gaps.reduce(withGap(pixelsPerMs(start, end, gaps)), [{ t: start, x: X0 }]), { t: end, x: X1 }];

const interpolate = (from, to, t) => to.t === from.t ? from.x : from.x + ((t - from.t) / (to.t - from.t)) * (to.x - from.x);
const endsAtOrAfter = t => (point, index) => index > 0 && t <= point.t;
const pieceIndex = (points, t) => Math.min(Math.max(0, points.findIndex(endsAtOrAfter(t)) - 1), points.length - 2);

function positionOn(points, text) {
  const index = pieceIndex(points, ms(text));
  return interpolate(points[index], points[index + 1], ms(text));
}

const timeScale = (start, end, gaps) => positionOn.bind(null, breakpoints(start, end, gaps));

const waitSegment = wait => ({ kind: 'wait', cause: wait.kind, start: wait.start, end: wait.end });
const spanSegments = (kind, span) => span ? [{ kind, start: span.start, end: span.end }] : [];
const bySegmentStart = (a, b) => ms(a.start) - ms(b.start);
const segmentsOf = item =>
  [...(item.waits ?? []).map(waitSegment), ...spanSegments('work', item.work), ...spanSegments('land', item.landing)].sort(bySegmentStart);
const unitOf = item => ({ ...item, segments: segmentsOf(item) });

const later = (a, b) => ms(a) >= ms(b) ? a : b;
const unitStart = unit => unit.segments[0].start;
const unitEnd = unit => unit.segments.map(segment => segment.end).reduce(later);
const hasSegments = unit => Boolean(unit.segments?.length);
const byStart = (a, b) => ms(unitStart(a)) - ms(unitStart(b));
const fitsAfter = x => end => end + 2 <= x;

function rowFor(ends, x) {
  const found = ends.findIndex(fitsAfter(x));
  return found < 0 ? ends.length : found;
}

function placeUnit(ends, scale, unit) {
  const row = rowFor(ends, scale(unitStart(unit)));
  ends[row] = Math.max(scale(unitEnd(unit)), scale(unitStart(unit)) + 3);
  return { unit, row };
}

function packRows(units, scale) {
  const ends = [];
  const rows = units.filter(hasSegments).sort(byStart).map(placeUnit.bind(null, ends, scale));
  return { rows, count: ends.length };
}

const laneHeight = rowCount => Math.max(LANE_MIN, rowCount * (ROW + ROW_GAP) + 2 * LANE_PAD);
const unitRow = top => ({ unit, row }) => ({ unit, y: top + LANE_PAD + row * (ROW + ROW_GAP) });

function placeLane(scale, placed, lane) {
  const pack = packRows((lane.items ?? []).map(unitOf), scale);
  const entry = { lane, top: placed.bottom, height: laneHeight(pack.count), units: pack.rows.map(unitRow(placed.bottom)) };
  return { lanes: [...placed.lanes, entry], bottom: placed.bottom + entry.height };
}

const unitEntries = lanes => lanes.flatMap(lane => lane.units).map(entry => [entry.unit.id, entry]);

function placeLanes(lanes, scale) {
  const placed = lanes.reduce(placeLane.bind(null, scale), { lanes: [], bottom: LANE_TOP });
  return { lanes: placed.lanes, rows: new Map(unitEntries(placed.lanes)), height: placed.bottom + BOTTOM_PAD };
}

const clipEnd = (text, chars) => text.length > chars ? `${text.slice(0, chars - 1)}…` : text;
const shortName = name => name.length > NAME_CHARS ? `…${name.slice(-(NAME_CHARS - 1))}` : name;
const NO_CONTENTION = 'no contended file';
const itemCount = lane => (lane.items ?? []).length;
const itemsText = lane => `${itemCount(lane)} ${itemCount(lane) === 1 ? 'item' : 'items'}`;
const headDetail = lane => lane.resource ? `${esc(fmtSeconds(lane.wait_s ?? 0))} wait · ${itemsText(lane)}` : itemsText(lane);
const headLines = (top, name, detail) => `<text x="16" y="${top + 15}" class="rb-label-ink">${name}</text><text x="16" y="${top + 28}">${detail}</text>`;
const headText = (lane, top) => headLines(top, esc(shortName(lane.resource ?? NO_CONTENTION)), headDetail(lane));
const headBox = (top, height) => `<rect class="rb-hit rb-fill-future" x="8" y="${top + 2}" width="${HEAD - 12}" height="${height - 4}" rx="6"></rect>`;
const resourceTip = lane => `${lane.resource}\n${fmtSeconds(lane.wait_s ?? 0)} wait on it. Click for its deep dive.`;
const resourceHead = ({ lane, top, height }) =>
  `<g data-action="run-dive" data-dive="${esc(`file:${lane.resource}`)}" tabindex="0" role="button" aria-label="${esc(`Open ${lane.resource}`)}" data-tip="${esc(resourceTip(lane))}">`
  + `${headBox(top, height)}${headText(lane, top)}</g>`;
const plainHead = ({ lane, top, height }) => `<g>${headBox(top, height)}${headText(lane, top)}</g>`;
const worktreeHead = ({ lane, top, height }) => {
  const [name, tasks] = lane.label.replace(/\)$/, '').split(/ \((?=[^(]*$)/);
  return `<g role="img" aria-label="${esc(lane.label)}" data-tip="${esc(lane.label)}">${headBox(top, height)}${headLines(top, esc(clipEnd(name, WORKTREE_CHARS)), esc(tasks ?? ''))}</g>`;
};
const contentionHead = placed => placed.lane.resource ? resourceHead(placed) : plainHead(placed);
const laneHead = placed => placed.lane.label ? worktreeHead(placed) : contentionHead(placed);
const laneRule = ({ top, height }) => `<line class="rb-lane-rule" x1="8" x2="${X1}" y1="${top + height}" y2="${top + height}"></line>`;

const waitFill = segment => WAIT_FILLS[segment.cause] ?? 'rb-fill-unrec';
const segmentFill = segment => segment.kind === 'wait' ? waitFill(segment) : KIND_FILLS[segment.kind] ?? 'rb-fill-unrec';
const segmentWidth = (segment, scale) => Math.max(1.5, scale(segment.end) - scale(segment.start));
const segmentBox = (segment, y, scale) =>
  `x="${scale(segment.start).toFixed(2)}" y="${y}" width="${segmentWidth(segment, scale).toFixed(2)}" height="${ROW}"`;
const hatchOver = (segment, y, scale) => segment.kind === 'land' ? `<rect ${segmentBox(segment, y, scale)} fill="url(#rb-hatch)"></rect>` : '';
const segmentMarkup = (y, scale) => segment => `<rect class="${segmentFill(segment)}" ${segmentBox(segment, y, scale)}></rect>${hatchOver(segment, y, scale)}`;

const diveOf = unit => unit.link;
const dimmed = (unit, chain) => chain.size && !chain.has(unit.id) ? ' class="rb-dim"' : '';
const segmentName = segment => segment.cause ?? segment.kind;
const isFanOut = unit => unit.link.startsWith('group:');
const sharedBy = unit => isFanOut(unit) ? `${unit.count} tasks folded; the fan-out dive lists each one` : `once for ${unit.count} tasks`;
const unitName = unit => unit.count > 1 ? `${unit.label} · ${sharedBy(unit)}` : unit.label;
const unitTip = unit => `${unitName(unit)}\n${unit.segments.map(segmentName).join(' → ')}\nClick for its deep dive.`;
const unitMarkup = (scale, chain) => ({ unit, y }) =>
  `<g${dimmed(unit, chain)} data-action="run-dive" data-dive="${esc(diveOf(unit))}" tabindex="0" role="button" aria-label="${esc(unitName(unit))}" data-tip="${esc(unitTip(unit))}">`
  + `${unit.segments.map(segmentMarkup(y, scale)).join('')}</g>`;

const laneMarkup = (scale, chain) => placed => `${laneRule(placed)}${laneHead(placed)}${placed.units.map(unitMarkup(scale, chain)).join('')}`;

const idleCause = cause => cause?.recorded ? `Cause: ${cause.value}.` : 'The cause is not recorded yet.';
const idleTip = gap => `Run idle ${fmtSeconds(gap.duration_s)}: no worker held a claim.\n${gap.start} to ${gap.end}. ${idleCause(gap.cause)}`;
const textWidth = text => text.length * CHAR_PX;
const fitsRight = (x, label) => x + 3 + textWidth(label) <= WIDTH;
const labelSpan = (x, label) => fitsRight(x, label) ? [x + 3, x + 3 + textWidth(label)] : [x - 3 - textWidth(label), x - 3];
const freeRow = (ends, start) => ends.findIndex(end => end + LABEL_GAP_PX <= start);

const endsAfter = (ends, row, end) => row < 0 ? ends : ends.with(row, end);
const placeLabel = (placed, [start, end]) => {
  const row = freeRow(placed.ends, start);
  return { ends: endsAfter(placed.ends, row, end), rows: [...placed.rows, row] };
};
const labelRows = (labels, rowCount) => labels.reduce(placeLabel, { ends: Array(rowCount).fill(-Infinity), rows: [] }).rows;

const idleBox = (x, height) => `x="${x}" y="${AXIS_TOP}" width="${GAP_PX}" height="${height - AXIS_TOP - 4}"`;
const idleLabel = (x, gap, row) => row < 0 ? '' : `<text x="${x}" y="${AXIS_TOP - 2}">${esc(fmtSeconds(gap.duration_s))}</text>`;
const idleColumn = (height, scale, rows) => (gap, index) => {
  const x = scale(gap.start).toFixed(2);
  return `<g tabindex="0" data-tip="${esc(idleTip(gap))}" aria-label="${esc(idleTip(gap))}"><rect class="rb-idle" ${idleBox(x, height)}></rect>`
    + `<rect ${idleBox(x, height)} fill="url(#rb-hatch)"></rect>${idleLabel(x, gap, rows[index])}</g>`;
};
const idleLabelSpan = scale => gap => [scale(gap.start), scale(gap.start) + textWidth(fmtSeconds(gap.duration_s))];
const idleColumns = (gaps, height, scale) => gaps.map(idleColumn(height, scale, labelRows(gaps.map(idleLabelSpan(scale)), 1))).join('');

const shortMilestone = label => clipEnd(label, MILESTONE_CHARS);
const labelPlace = (x, label) => fitsRight(x, label) ? `x="${x + 3}"` : `x="${x - 3}" text-anchor="end"`;
const milestoneTip = milestone => `${milestone.label}\n${milestone.at}`;
const milestoneText = (x, label, row) => row ? `<text ${labelPlace(x, label)} y="${row.text}" class="rb-label-ink">${esc(label)}</text>` : '';
const milestoneMark = (scale, height, rows) => (milestone, index) => {
  const [x, row] = [scale(milestone.at).toFixed(2), MILESTONE_ROWS[rows[index]]];
  return `<g tabindex="0" data-tip="${esc(milestoneTip(milestone))}" aria-label="${esc(milestoneTip(milestone))}">`
    + `<line class="rb-ms-line" x1="${x}" x2="${x}" y1="${(row ?? MILESTONE_ROWS[0]).line}" y2="${height - 4}"></line>`
    + `${milestoneText(Number(x), shortMilestone(milestone.label), row)}</g>`;
};
const milestoneSpan = scale => milestone => labelSpan(Number(scale(milestone.at).toFixed(2)), shortMilestone(milestone.label));
const byAt = (a, b) => ms(a.at) - ms(b.at);
const markAll = (sorted, height, scale) =>
  sorted.map(milestoneMark(scale, height, labelRows(sorted.map(milestoneSpan(scale)), MILESTONE_ROWS.length))).join('');
const milestoneMarks = (milestones, height, scale) => markAll([...milestones].sort(byAt), height, scale);

const curve = (x1, y1, x2, y2) => `M${x1.toFixed(2)},${y1} C${(x1 + 30).toFixed(2)},${y1} ${(x2 - 30).toFixed(2)},${y2} ${x2.toFixed(2)},${y2}`;
const edgePath = scale => ([from, to]) =>
  `<path class="rb-edge rb-edge-chain" d="${curve(scale(unitEnd(from.unit)), from.y + ROW / 2, scale(unitStart(to.unit)), to.y + ROW / 2)}"></path>`;
const linkOf = rows => (id, index, ids) => [rows.get(ids[index - 1]), rows.get(id)];
const isDrawn = ([from, to]) => Boolean(from && to);
const chainLinks = (ids, rows) => ids.map(linkOf(rows)).slice(1).filter(isDrawn);
const chainEdges = (ids, rows, scale) =>
  ids.length ? `<g role="img" aria-label="Longest blocked-by chain">${chainLinks(ids, rows).map(edgePath(scale)).join('')}</g>` : '';

const toggleChain = (element, ctx) => ctx.setRuns({ chain: !ctx.state.runs.chain }, { push: true });
const pickLanes = (element, ctx) => ctx.setRuns({ lanes: element.dataset.lanes }, { push: true });

export default { render, actions: { 'run-chain': toggleChain, 'run-lanes': pickLanes } };
