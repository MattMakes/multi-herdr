import { esc, fmtSeconds } from './format.js';

const IDLE_S = 3600;
const WIDTH = 1000;
const HEAD = 200;
const X0 = HEAD + 8;
const X1 = WIDTH - 8;
const GAP_PX = 24;
const AXIS_TOP = 40;
const LANE_TOP = 48;
const ROW = 10;
const ROW_GAP = 4;
const LANE_PAD = 6;
const LANE_MIN = 36;
const NAME_CHARS = 30;
const MILESTONE_CHARS = 24;
const WAIT_FILLS = { blocked_by: 'rb-fill-dep', own_overlap: 'rb-fill-own', exclusive: 'rb-fill-excl', shared_checkout: 'rb-fill-checkout', no_worker: 'rb-fill-noworker' };
const KIND_FILLS = { work: 'rb-fill-work', land: 'rb-fill-landing-seg' };
const LEGEND = [
  ['blocked-by', 'rb-fill-dep'], ['Own overlap', 'rb-fill-own'], ['exclusive', 'rb-fill-excl'], ['shared checkout', 'rb-fill-checkout'],
  ['no worker', 'rb-fill-noworker'], ['work', 'rb-fill-work'], ['landing (hatched)', 'rb-fill-landing-seg'], ['idle over 1 h', 'rb-idle']
];
const HATCH = '<defs><pattern id="rb-hatch" width="4" height="4" patternUnits="userSpaceOnUse" patternTransform="rotate(45)"><rect width="2" height="4" class="rb-fill-none"></rect></pattern></defs>';
const NO_LANES = '<p class="note">No task of this run has a lane yet.</p>';

export function render(part) {
  const data = part.board.verdicts?.triage?.lanes;
  const chainShown = part.state.chain === true;
  return `<section class="rb-picture" id="rb-triage-lanes"><div class="rb-picture-title">Timeline lanes · waits coloured by cause ${chainToggle(chainShown)}</div>`
    + `${legend()}${data?.lanes?.length ? diagram(data, part.board.milestones ?? [], chainShown) : NO_LANES}</section>`;
}

const chainToggle = shown =>
  `<button class="rb-small" data-action="run-chain" aria-pressed="${shown}">Longest chain: ${shown ? 'shown' : 'show'}</button>`;

export const swatch = fill => `<svg width="10" height="10" aria-hidden="true"><circle cx="5" cy="5" r="5" class="${fill}"></circle></svg>`;
const legend = () => `<div class="rb-legend">${LEGEND.map(([label, fill]) => `<span>${swatch(fill)}${esc(label)}</span>`).join('')}</div>`;

const ms = text => Date.parse(text);
const longGaps = data => (data.idle_gaps ?? []).filter(gap => gap.duration_s > IDLE_S);
const activeMs = (start, end, gaps) => end - start - gaps.reduce((sum, gap) => sum + ms(gap.end) - ms(gap.start), 0);

function breakpoints(start, end, gaps) {
  const perMs = (X1 - X0 - gaps.length * GAP_PX) / Math.max(1, activeMs(start, end, gaps));
  const points = [{ t: start, x: X0 }];
  for (const gap of gaps) {
    const before = points.at(-1);
    const x = before.x + (ms(gap.start) - before.t) * perMs;
    points.push({ t: ms(gap.start), x }, { t: ms(gap.end), x: x + GAP_PX });
  }
  return [...points, { t: end, x: X1 }];
}

const interpolate = (from, to, t) => to.t === from.t ? from.x : from.x + ((t - from.t) / (to.t - from.t)) * (to.x - from.x);
const pieceIndex = (points, t) => Math.max(0, points.findIndex((point, index) => index > 0 && t <= point.t) - 1);
const clampIndex = (points, index) => Math.min(index, points.length - 2);

function timeScale(start, end, gaps) {
  const points = breakpoints(start, end, gaps);
  return text => {
    const index = clampIndex(points, pieceIndex(points, ms(text)));
    return interpolate(points[index], points[index + 1], ms(text));
  };
}

function diagram(data, milestones, chainShown) {
  const gaps = longGaps(data);
  const scale = timeScale(ms(data.start), ms(data.end), gaps);
  const placed = placeLanes(data.lanes, scale);
  const height = placed.bottom + 8;
  const chain = new Set(chainShown ? data.chain ?? [] : []);
  const body = placed.lanes.map(lane => laneMarkup(lane, scale, chain)).join('');
  return `<svg class="rb-svg" viewBox="0 0 ${WIDTH} ${height}" role="group" aria-label="Timeline lanes">${HATCH}`
    + `${gaps.map(gap => idleColumn(gap, height, scale)).join('')}${milestones.map(milestoneMark(scale, height)).join('')}`
    + `${body}${chainShown ? chainEdges(data.chain ?? [], placed.rows, scale) : ''}</svg>`;
}

const unitStart = unit => unit.segments[0]?.start;
const unitEnd = unit => unit.segments.at(-1)?.end;
const byStart = (a, b) => ms(unitStart(a)) - ms(unitStart(b));
const freeRow = (ends, x) => ends.findIndex(end => end + 2 <= x);

function packRows(units, scale) {
  const ends = [];
  const rows = units.filter(unit => unit.segments?.length).sort(byStart).map(unit => {
    const found = freeRow(ends, scale(unitStart(unit)));
    const row = found < 0 ? ends.push(0) - 1 : found;
    ends[row] = Math.max(scale(unitEnd(unit)), scale(unitStart(unit)) + 3);
    return { unit, row };
  });
  return { rows, count: ends.length };
}

const laneHeight = rowCount => Math.max(LANE_MIN, rowCount * (ROW + ROW_GAP) + 2 * LANE_PAD);

function placeLanes(lanes, scale) {
  const rows = new Map();
  let top = LANE_TOP;
  const placed = lanes.map(lane => {
    const pack = packRows(lane.units ?? [], scale);
    const units = pack.rows.map(({ unit, row }) => ({ unit, y: top + LANE_PAD + row * (ROW + ROW_GAP) }));
    units.forEach(({ unit, y }) => rows.set(unit.id, { unit, y }));
    const result = { lane, top, height: laneHeight(pack.count), units };
    top += result.height;
    return result;
  });
  return { lanes: placed, rows, bottom: top };
}

const shortName = name => name.length > NAME_CHARS ? `…${name.slice(-(NAME_CHARS - 1))}` : name;
const headText = (lane, top) =>
  `<text x="16" y="${top + 15}" class="rb-label-ink">${esc(shortName(lane.resource ?? lane.label ?? ''))}</text>`
  + `<text x="16" y="${top + 28}">${lane.resource ? `${esc(fmtSeconds(lane.wait_s ?? 0))} wait` : `${(lane.units ?? []).length} units`}</text>`;
const headBox = (top, height) => `<rect class="rb-hit rb-fill-future" x="8" y="${top + 2}" width="${HEAD - 12}" height="${height - 4}" rx="6"></rect>`;
const resourceHead = ({ lane, top, height }) =>
  `<g data-action="run-dive" data-dive="${esc(`file:${lane.resource}`)}" tabindex="0" role="button" aria-label="${esc(`Open ${lane.resource}`)}" data-tip="${esc(`${lane.resource}\n${fmtSeconds(lane.wait_s ?? 0)} wait on it. Click for its deep dive.`)}">${headBox(top, height)}${headText(lane, top)}</g>`;
const plainHead = ({ lane, top, height }) => `<g>${headBox(top, height)}${headText(lane, top)}</g>`;
const laneHead = placed => placed.lane.resource ? resourceHead(placed) : plainHead(placed);
const laneRule = ({ top, height }) => `<line class="rb-lane-rule" x1="8" x2="${X1}" y1="${top + height}" y2="${top + height}"></line>`;

const segmentFill = segment => segment.kind === 'wait' ? WAIT_FILLS[segment.cause] ?? 'rb-fill-unrec' : KIND_FILLS[segment.kind] ?? 'rb-fill-unrec';
const segmentBox = (segment, y, scale) => {
  const x = scale(segment.start);
  return `x="${x.toFixed(2)}" y="${y}" width="${Math.max(1.5, scale(segment.end) - x).toFixed(2)}" height="${ROW}"`;
};
const hatchOver = (segment, y, scale) => segment.kind === 'land' ? `<rect ${segmentBox(segment, y, scale)} fill="url(#rb-hatch)"></rect>` : '';
const segmentMarkup = (y, scale) => segment => `<rect class="${segmentFill(segment)}" ${segmentBox(segment, y, scale)}></rect>${hatchOver(segment, y, scale)}`;

const diveOf = unit => `${unit.kind === 'group' ? 'group' : 'task'}:${unit.id}`;
const dimmed = (unit, chain) => chain.size && !chain.has(unit.id) ? ' class="rb-dim"' : '';
const unitTip = unit => `${unit.id} ${unit.label ?? ''}\n${unit.segments.map(segment => `${segment.cause ?? segment.kind}`).join(' → ')}\nClick for its deep dive.`;
const unitMarkup = (scale, chain) => ({ unit, y }) =>
  `<g${dimmed(unit, chain)} data-action="run-dive" data-dive="${esc(diveOf(unit))}" tabindex="0" role="button" aria-label="${esc(`${unit.id} ${unit.label ?? ''}`)}" data-tip="${esc(unitTip(unit))}">`
  + `${unit.segments.map(segmentMarkup(y, scale)).join('')}</g>`;

const laneMarkup = (placed, scale, chain) => `${laneRule(placed)}${laneHead(placed)}${placed.units.map(unitMarkup(scale, chain)).join('')}`;

const idleColumn = (gap, height, scale) => {
  const x = scale(gap.start).toFixed(2);
  const tip = `Run idle ${fmtSeconds(gap.duration_s)}: no worker held a claim.\n${gap.start} to ${gap.end}. The cause is not recorded yet.`;
  const box = `x="${x}" y="${AXIS_TOP}" width="${GAP_PX}" height="${height - AXIS_TOP - 4}"`;
  return `<g tabindex="0" data-tip="${esc(tip)}" aria-label="${esc(tip)}"><rect class="rb-idle" ${box}></rect><rect ${box} fill="url(#rb-hatch)"></rect>`
    + `<text x="${x}" y="${AXIS_TOP - 2}">${esc(fmtSeconds(gap.duration_s))}</text></g>`;
};

const shortMilestone = label => label.length > MILESTONE_CHARS ? `${label.slice(0, MILESTONE_CHARS - 1)}…` : label;
const milestoneMark = (scale, height) => (milestone, index) => {
  const x = scale(milestone.at).toFixed(2);
  const tip = `${milestone.label}\n${milestone.at}`;
  return `<g tabindex="0" data-tip="${esc(tip)}" aria-label="${esc(tip)}"><line class="rb-ms-line" x1="${x}" x2="${x}" y1="${index % 2 ? 20 : 6}" y2="${height - 4}"></line>`
    + `<text x="${x}" y="${index % 2 ? 30 : 16}" class="rb-label-ink">${esc(shortMilestone(milestone.label))}</text></g>`;
};

const edge = (rows, scale) => (id, index, ids) => {
  const from = rows.get(ids[index - 1]);
  const to = rows.get(id);
  if (!from || !to) return '';
  const [x1, y1, x2, y2] = [scale(unitEnd(from.unit)), from.y + ROW / 2, scale(unitStart(to.unit)), to.y + ROW / 2];
  return `<path class="rb-edge rb-edge-chain" d="M${x1.toFixed(2)},${y1} C${(x1 + 30).toFixed(2)},${y1} ${(x2 - 30).toFixed(2)},${y2} ${x2.toFixed(2)},${y2}"></path>`;
};
const chainEdges = (ids, rows, scale) => `<g role="img" aria-label="Longest blocked-by chain">${ids.map(edge(rows, scale)).slice(1).join('')}</g>`;

const toggleChain = (element, ctx) => ctx.setRuns({ chain: !ctx.state.runs.chain }, { push: true });

export default { render, actions: { 'run-chain': toggleChain } };
