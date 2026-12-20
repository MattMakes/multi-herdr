import { esc, fmtSeconds } from './format.js';

const WIDTH = 960;
const HEIGHTS = { verdict: 300, map: 420 };
const HEADER = 16;
const HEADER_MIN_HEIGHT = 48;
const MIX_HEIGHT = 4;
const QUIET_SHARE = 0.05;
const CHAR_WIDTH = 6.2;
const LABEL_PAD = 4;
const LABEL_MIN_WIDTH = 36;
const LABEL_MIN_HEIGHT = 16;
const MIX_STATES = ['done', 'running', 'landing', 'queued', 'held', 'future', 'cancelled'];
const LIVE_ORDER = ['held', 'running', 'landing', 'queued', 'future', 'done', 'cancelled'];
const WAIT_STEPS = [1, 1800, 7200];
const FRICTION_STEPS = [Number.MIN_VALUE, 0.25, 0.5];
const HEAT_LEGENDS = {
  plan: ['No false wait', 'Under 30 m', '30 m to 2 h', '2 h or more'],
  triage: ['No friction sign', 'Under 25 % of tasks', '25 to 50 %', '50 % or more']
};
const MAP_TITLES = {
  checkin: 'Resource map · live task state',
  triage: 'Resource map · share of tasks with a friction sign',
  plan: 'Resource map · false-wait heat'
};

const total = values => values.reduce((sum, value) => sum + value, 0);
const worst = (row, side) => Math.max(side * side * Math.max(...row) / total(row) ** 2, total(row) ** 2 / (side * side * Math.min(...row)));
const improves = (row, area, side) => !row.length || worst([...row, area], side) <= worst(row, side);

const addToRunningTotal = (sums, value) => [...sums, sums.at(-1) + value];
const starts = values => values.reduce(addToRunningTotal, [0]).slice(0, -1);
const pairWith = (others, value, index) => [value, others[index]];
const zip = (values, others) => values.map(pairWith.bind(null, others));

const columnBox = (rect, width, [area, start]) => ({ x: rect.x, y: rect.y + start / width, w: width, h: area / width });
const rowBox = (rect, height, [area, start]) => ({ x: rect.x + start / height, y: rect.y, w: area / height, h: height });

function stackDown(row, rect) {
  const width = total(row) / rect.h;
  const boxes = zip(row, starts(row)).map(columnBox.bind(null, rect, width));
  return { boxes, rest: { ...rect, x: rect.x + width, w: rect.w - width } };
}

function stackAcross(row, rect) {
  const height = total(row) / rect.w;
  const boxes = zip(row, starts(row)).map(rowBox.bind(null, rect, height));
  return { boxes, rest: { ...rect, y: rect.y + height, h: rect.h - height } };
}

const placeRow = (row, rect) => rect.w >= rect.h ? stackDown(row, rect) : stackAcross(row, rect);
const extendRow = (layout, area) => ({ ...layout, row: [...layout.row, area] });

function closeRow(layout, area) {
  const placed = placeRow(layout.row, layout.space);
  return { boxes: [...layout.boxes, ...placed.boxes], space: placed.rest, row: [area] };
}

const shorterSide = rect => Math.min(rect.w, rect.h);
const addArea = (layout, area) => improves(layout.row, area, shorterSide(layout.space)) ? extendRow(layout, area) : closeRow(layout, area);
const times = (factor, value) => factor * value;

export function squarify(weights, rect) {
  if (!weights.length) return [];
  const areas = weights.map(times.bind(null, rect.w * rect.h / total(weights)));
  const layout = areas.reduce(addArea, { boxes: [], space: rect, row: [] });
  return [...layout.boxes, ...placeRow(layout.row, layout.space).boxes];
}

const groupsOf = part => part.board.verdicts?.plan?.treemap ?? [];
const isHot = box => box.wait_s > 0;
const isQuiet = box => !isHot(box);
const boxWeight = box => box.weight;
const weightOf = boxes => total(boxes.map(boxWeight));

const resourceItem = box => ({ type: 'resource', weight: box.weight, box });
const foldItem = (key, weight, count, label) => ({ type: 'fold', weight, key, count, label });

const quietGroup = (key, quiet) => [foldItem(key, QUIET_SHARE * weightOf(quiet), quiet.length, `${key} · ${quiet.length} quiet`)];
const hotGroup = hot => hot.map(resourceItem);
const mixedGroup = (key, hot, quiet) => [...hotGroup(hot), foldItem(key, Math.min(weightOf(quiet), weightOf(hot)), quiet.length, `fold · ${quiet.length} quiet`)];
const FOLDS = { quiet: (key, hot, quiet) => quietGroup(key, quiet), hot: (key, hot) => hotGroup(hot), mixed: mixedGroup };
const heatOf = (hot, quiet) => !hot.length ? 'quiet' : (quiet.length ? 'mixed' : 'hot');

function foldGroup(group) {
  const hot = group.boxes.filter(isHot);
  const quiet = group.boxes.filter(isQuiet);
  return { key: group.key, items: FOLDS[heatOf(hot, quiet)](group.key, hot, quiet) };
}

const openGroup = group => ({ key: group.key, items: group.boxes.map(resourceItem) });
const verdictGroup = (unfold, group) => unfold.includes(group.key) ? openGroup(group) : foldGroup(group);

const byWeight = (left, right) => right.weight - left.weight;
const sorted = items => [...items].sort(byWeight);
const areaWeight = item => Math.sqrt(item.weight);
const groupWeight = group => total(group.items.map(areaWeight));
const byGroupWeight = (left, right) => groupWeight(right) - groupWeight(left);
const hasHeader = (group, rect) => rect.h >= HEADER_MIN_HEIGHT;
const bodyOf = (group, rect) => hasHeader(group, rect) ? { ...rect, y: rect.y + HEADER, h: rect.h - HEADER } : rect;
const placedItem = ([item, rect]) => ({ item, rect });

function placeGroup([group, rect]) {
  const items = sorted(group.items);
  const boxes = squarify(items.map(areaWeight), bodyOf(group, rect));
  return { group, rect, header: hasHeader(group, rect), items: zip(items, boxes).map(placedItem) };
}

function placeGroups(groups, view) {
  const ordered = [...groups].sort(byGroupWeight);
  return zip(ordered, squarify(ordered.map(groupWeight), view)).map(placeGroup);
}

const at = value => Math.round(value * 10) / 10;
const rectAttributes = rect => `x="${at(rect.x)}" y="${at(rect.y)}" width="${at(rect.w)}" height="${at(rect.h)}"`;
const step = (value, steps) => steps.filter(limit => value >= limit).length;
const heatClass = (value, steps) => `rb-fill-heat${step(value ?? 0, steps)}`;
const liveState = box => LIVE_ORDER.find(state => (box.mix?.[state] ?? 0) > 0);
const liveClass = box => liveState(box) ? `rb-fill-${liveState(box)}` : 'rb-fill-heat0';

const FILLS = {
  checkin: liveClass,
  triage: box => heatClass(box.friction_share, FRICTION_STEPS),
  plan: box => heatClass(box.wait_s, WAIT_STEPS)
};

const fits = rect => rect.w >= LABEL_MIN_WIDTH && rect.h >= LABEL_MIN_HEIGHT;
const clipped = (text, width) => text.length * CHAR_WIDTH <= width ? text : `${text.slice(0, Math.max(1, Math.floor(width / CHAR_WIDTH) - 1))}…`;
const label = (text, rect) => fits(rect) ? `<text class="rb-label-ink" x="${at(rect.x + LABEL_PAD)}" y="${at(rect.y + 12)}">${esc(clipped(text, rect.w - 2 * LABEL_PAD))}</text>` : '';

const mixEntry = (box, state) => [state, box.mix?.[state] ?? 0];
const hasTasks = ([, count]) => count > 0;
const countOf = ([, count]) => count;
const mixCounts = box => MIX_STATES.map(mixEntry.bind(null, box)).filter(hasTasks);

const mixSegment = (rect, sum, [[state, count], start]) =>
  `<rect class="rb-mix-bar rb-fill-${state}" x="${at(rect.x + rect.w * start / sum)}" y="${at(rect.y + rect.h - MIX_HEIGHT)}" width="${at(rect.w * count / sum)}" height="${MIX_HEIGHT}"/>`;

function mixBar(box, rect) {
  const counts = mixCounts(box);
  const sizes = counts.map(countOf);
  return zip(counts, starts(sizes)).map(mixSegment.bind(null, rect, total(sizes))).join('');
}

const godNote = box => box.break_down_first ? ' · break down first' : '';
const boxText = box => `${box.path}: ${fmtSeconds(box.wait_s)} false wait${godNote(box)}`;
const godClass = box => box.break_down_first ? ' rb-box-god' : '';
const quietClass = (box, look) => look.dimQuiet && !isHot(box) ? ' rb-box-folded' : '';
const boxClass = (box, look) => `rb-box rb-hit ${look.fill(box)}${godClass(box)}${quietClass(box, look)}`;
const mixOf = (box, rect, look) => look.mix ? mixBar(box, rect) : '';

const resourceBox = (box, rect, look) =>
  `<g data-action="run-dive" data-dive="file:${esc(box.path)}" tabindex="0" role="link" aria-label="${esc(boxText(box))}">`
  + `<rect class="${boxClass(box, look)}" ${rectAttributes(rect)}/><title>${esc(boxText(box))}</title>${label(box.label ?? box.path, rect)}${mixOf(box, rect, look)}</g>`;

const foldText = item => `Unfold ${item.key}: ${item.count} paths with no false wait`;
const foldBox = (item, rect) =>
  `<g data-action="run-unfold" data-key="${esc(item.key)}" tabindex="0" role="button" aria-label="${esc(foldText(item))}">`
  + `<rect class="rb-box-folded rb-unrecorded rb-hit rb-fill-heat0" ${rectAttributes(rect)} stroke-dasharray="4 3"/><title>${esc(foldText(item))}</title>${label(item.label, rect)}</g>`;

const itemMarkup = look => ({ item, rect }) => item.type === 'fold' ? foldBox(item, rect) : resourceBox(item.box, rect, look);
const headerMarkup = placed => placed.header ? label(placed.group.key, { ...placed.rect, h: HEADER }) : '';
const groupFrame = rect => `<rect class="rb-lane-rule" fill="none" ${rectAttributes(rect)}/>`;
const groupMarkup = look => placed => `${groupFrame(placed.rect)}${headerMarkup(placed)}${placed.items.map(itemMarkup(look)).join('')}`;

const svg = (groups, height, look, name) =>
  `<svg class="rb-svg" viewBox="0 0 ${WIDTH} ${height}" role="group" aria-label="${esc(name)}">${placeGroups(groups, { x: 0, y: 0, w: WIDTH, h: height }).map(groupMarkup(look)).join('')}</svg>`;

const swatch = (fillClass, text) => `<span><svg width="10" height="10" aria-hidden="true"><rect width="10" height="10" class="${fillClass}"/></svg>${esc(text)}</span>`;
const heatLegend = texts => texts.map((text, index) => swatch(`rb-fill-heat${index}`, text)).join('');
const liveLegend = () => LIVE_ORDER.map(state => swatch(`rb-fill-${state}`, state)).join('');
const legendOf = mode => `<div class="rb-legend">${mode === 'checkin' ? liveLegend() : heatLegend(HEAT_LEGENDS[mode] ?? HEAT_LEGENDS.plan)}${swatch('rb-box rb-fill-heat0 rb-box-god', 'break down first')}</div>`;

const picture = (title, mode, body) =>
  `<section class="rb-picture" aria-label="Resource map"><div class="rb-picture-title"><span>${esc(title)}</span>${legendOf(mode)}</div>${body}</section>`;
const noResources = () => '<p class="note">No task names an Own path in this run.</p>';
const withGroups = (groups, draw) => groups.length ? draw() : noResources();

const refoldButton = key => `<button class="rb-small" data-action="run-refold" data-key="${esc(key)}">fold ${esc(key)}</button>`;
const refoldBar = unfold => unfold.length ? `<div class="rb-actions">${unfold.map(refoldButton).join('')}</div>` : '';
const shownUnfold = (part, groups) => (part.state.unfold ?? []).filter(key => groups.some(group => group.key === key));

const VERDICT_LOOK = { fill: FILLS.plan, mix: false, dimQuiet: true };
const mapLook = mode => ({ fill: FILLS[mode] ?? FILLS.plan, mix: true, dimQuiet: false });

export function foldedMap(part) {
  const groups = groupsOf(part);
  const unfold = shownUnfold(part, groups);
  const draw = () => `${refoldBar(unfold)}${svg(groups.map(verdictGroup.bind(null, unfold)), HEIGHTS.verdict, VERDICT_LOOK, 'Resource map, quiet folders folded')}`;
  return picture('Resource map · false-wait heat, quiet folders folded', 'plan', withGroups(groups, draw));
}

const fullGroupsOf = part => part.mapData?.treemap ?? groupsOf(part);

function render(part) {
  const groups = fullGroupsOf(part);
  const mode = part.state.mode;
  const draw = () => svg(groups.map(openGroup), HEIGHTS.map, mapLook(mode), MAP_TITLES[mode] ?? MAP_TITLES.plan);
  return picture(MAP_TITLES[mode] ?? MAP_TITLES.plan, mode, withGroups(groups, draw));
}

const showsMap = part => part.state.board === 'map' && !part.state.dive.length;
const mapParams = state => ({ scope: state.scope, as_of: state.as_of });
const noMap = () => null;
const load = (part, ctx, signal) => showsMap(part) ? ctx.api.runMap(part.state.run, mapParams(part.state), signal).catch(noMap) : Promise.resolve(null);

const unfoldKeys = ctx => ctx.state.runs.unfold ?? [];
const unfold = (element, ctx) => ctx.setRuns({ unfold: [...new Set([...unfoldKeys(ctx), element.dataset.key])] }, { push: true });
const refold = (element, ctx) => ctx.setRuns({ unfold: unfoldKeys(ctx).filter(key => key !== element.dataset.key) }, { push: true });

export default { render, load, actions: { 'run-unfold': unfold, 'run-refold': refold } };
