import { emptyState, esc, integer, percent, title } from '../format.js';
import { iso, timeWindow } from '../state.js';
import { shownRows, table } from '../tables.js';
import { openUse, usesMarkup, workflowUses } from '../workflow-uses.js';

const HEAD = { title: 'Skill Graph', intro: 'Which skills each teammate links, how often each link loads, and where the graph has gaps.' };
const MODES = [['teammate', 'Teammate'], ['skill', 'Skill'], ['gaps', 'Gaps']];
const NOT_FOUND = 404;
const NODE_H = 28;
const ROW = 40;
const LABEL_CHARS = 28;
const NODE_CAP = 12;
const LABEL_ROOM = 130;
const GAP_LIMIT = 100;
const LINK_LIMIT = 20;
const GROUPS = [['strong', 'gating'], ['strong', 'informational'], ['weak', 'gating'], ['weak', 'informational'], ['none', 'gating'], ['none', 'informational']];
const STRENGTH_LABEL = { strong: 'Strong', weak: 'Weak', none: 'Blocks' };
const STRENGTH_RANK = { strong: 0, weak: 1, none: 2 };
const SEVERITIES = ['high', 'medium', 'low'];

const rangeOf = state => {
  const [from, to] = timeWindow(state, Date.now());
  return { from: iso(from), to: iso(to) };
};

const DETAILS = {
  teammate: { list: 'teammate_names', fetch: (api, name, range, signal) => api.graphTeammate(name, range, signal) },
  skill: { list: 'skill_ids', fetch: (api, id, range, signal) => api.graphSkill(id, range, signal) }
};

const missingOn404 = name => error => error?.status === NOT_FOUND ? { missing: name } : Promise.reject(error);
const targetOf = (state, summary) => state[state.mode] || summary[DETAILS[state.mode].list][0] || '';
const fetchNamed = (ctx, name, range, signal) => DETAILS[ctx.state.mode].fetch(ctx.api, name, range, signal).catch(missingOn404(name));
const namedDetail = (ctx, name, range, signal) => name ? fetchNamed(ctx, name, range, signal) : null;
const detailOf = (ctx, summary, range, signal) =>
  ctx.state.mode === 'gaps' ? ctx.api.graphGaps(range, signal) : namedDetail(ctx, targetOf(ctx.state, summary), range, signal);

const usesOf = (ctx, summary, signal) =>
  ctx.state.mode === 'skill' ? workflowUses(ctx.api, 'skills', targetOf(ctx.state, summary), signal) : null;

async function load(ctx, signal) {
  const range = rangeOf(ctx.state);
  const summary = await ctx.api.graphSummary(range, signal);
  const [detail, uses] = await Promise.all([detailOf(ctx, summary, range, signal), usesOf(ctx, summary, signal)]);
  return { mode: ctx.state.mode, summary, detail, uses };
}

const clip = text => text.length > LABEL_CHARS ? `${text.slice(0, LABEL_CHARS - 1)}…` : text;
const words = text => String(text).replaceAll('_', ' ');
const sourceText = source => source.section ? `${source.file}#${source.section}` : source.file;
const plural = (count, one, many) => `${integer(count)} ${count === 1 ? one : many}`;
const rateText = row => Number.isFinite(row.load_rate) ? `${percent(row.load_rate)} (${row.load_count}/${row.eligible_sessions})` : 'no data';
const predicateText = item => typeof item === 'string' ? item : Object.entries(item).map(([key, value]) => `${key}: ${value}`).join(', ');
const whenText = when => when.map(predicateText).join(' · ');

const pivotData = (mode, target) => `data-action="pivot" data-mode="${mode}" data-target="${esc(target)}"`;
const rowPivot = (mode, target) => `data-row="pivot" ${pivotData(mode, target)} tabindex="0" aria-label="Open ${mode} ${esc(target)}"`;
const nodePivot = (mode, target) => `${pivotData(mode, target)} tabindex="0" role="link" aria-label="Open ${mode} ${esc(target)}"`;

const box = (x, y, w, label) =>
  `<rect x="${x}" y="${y}" width="${w}" height="${NODE_H}" rx="6"/><text x="${x + 10}" y="${y + 18}">${esc(clip(label))}</text>`;
const pivotNode = (mode, target, at, extra) =>
  `<g class="graph-node ${extra.cls}" ${nodePivot(mode, target)} data-tip="${esc(extra.tip)}">${box(at.x, at.y, at.w, target)}</g>`;
const curve = (x1, y1, x2, y2) => `M${x1} ${y1} C${(x1 + x2) / 2} ${y1}, ${(x1 + x2) / 2} ${y2}, ${x2} ${y2}`;
const edgePath = (cls, d) => `<path class="graph-edge ${cls}" d="${d}"/>`;
const edgeLabel = (text, x, y, anchor) => `<text class="edge-label${text === 'no data' ? ' no-data' : ''}" x="${x}" y="${y}" text-anchor="${anchor}">${esc(text)}</text>`;
const svg = (label, width, height, body) =>
  `<div class="graph-scroll"><svg class="graph" viewBox="0 0 ${width} ${height}" width="${width}" height="${height}" role="group" aria-label="${esc(label)}">${body}</svg></div>`;

const section = (name, content, note = '', aside = '') =>
  `<section class="card"><div class="section-head"><div><h2>${esc(name)}</h2>${note ? `<p>${esc(note)}</p>` : ''}</div>${aside}</div>${content}</section>`;
const stat = ([label, value]) => `<div class="stat"><small>${esc(label)}</small><strong>${esc(value)}</strong></div>`;
const stats = pairs => `<div class="stats graph-stats">${pairs.map(stat).join('')}</div>`;
const digestBadge = digest => `<span class="digest digest-${esc(digest)}">${esc(digest)}</span>`;
const severityBadge = severity => `<span class="severity severity-${esc(severity)}">${esc(severity)}</span>`;

const option = name => `<option value="${esc(name)}"></option>`;
function picker(spec, summary, value) {
  const input = `<input type="search" name="target" list="${spec.list}" value="${esc(value)}" autocomplete="off" placeholder="${spec.hint}">`;
  const list = `<datalist id="${spec.list}">${summary[spec.names].map(option).join('')}</datalist>`;
  return `<form data-action="pick" data-mode="${spec.mode}" class="graph-picker" role="search"><label>${spec.label}${input}</label><button type="submit">Open</button>${list}</form>`;
}

const modeButton = current => ([id, label]) => `<button data-action="mode" data-mode="${id}" aria-pressed="${id === current}">${label}</button>`;
const modeBar = mode => `<div class="segmented graph-modes" role="group" aria-label="Skill graph mode">${MODES.map(modeButton(mode)).join('')}</div>`;

const countsText = s => `${plural(s.teammates, 'teammate', 'teammates')} · ${plural(s.skills, 'skill', 'skills')} · ${plural(s.links, 'link', 'links')} · ${plural(s.sessions, 'session', 'sessions')}`;
const heading = data =>
  `<div class="page-heading"><div><h1>${esc(HEAD.title)}</h1><p>${esc(HEAD.intro)}</p></div><span class="meta graph-counts">${esc(countsText(data.summary))}</span></div>`;

const sameGroup = ([strength, linkClass]) => row => row.strength === strength && row.class === linkClass;
const groupOf = links => ([strength, linkClass]) => ({ label: `${STRENGTH_LABEL[strength]} · ${linkClass}`, rows: links.filter(sameGroup([strength, linkClass])) });
const hasRows = group => group.rows.length > 0;
const groupedLinks = links => GROUPS.map(groupOf(links)).filter(hasRows);

const placeRow = top => (row, i) => ({ row, y: top + 24 + i * ROW });
const placeGroup = (acc, group) => ({
  y: acc.y + 24 + group.rows.length * ROW + 12,
  items: [...acc.items, { label: group.label, labelY: acc.y + 14, rows: group.rows.map(placeRow(acc.y)) }]
});

const TEAMMATE_X = { center: 10, skills: 320, width: 220 };
const skillTip = (row, skills) => `${row.skill} · ${words(row.link_type)} · ${skills.get(row.skill)?.digest ?? 'missing'} · load rate ${rateText(row)}`;

function linkedSkill(placed, centerY, skills) {
  const { row, y } = placed;
  const d = curve(TEAMMATE_X.center + TEAMMATE_X.width, centerY + NODE_H / 2, TEAMMATE_X.skills, y + NODE_H / 2);
  const node = pivotNode('skill', row.skill, { x: TEAMMATE_X.skills, y, w: TEAMMATE_X.width }, { cls: `skill-node digest-${skills.get(row.skill)?.digest ?? 'missing'}`, tip: skillTip(row, skills) });
  return edgePath(`edge-${row.strength} edge-${row.class}`, d) + edgeLabel(rateText(row), TEAMMATE_X.skills + TEAMMATE_X.width + 10, y + 18, 'start') + node;
}

const groupLabel = item => `<text class="group-label" x="${TEAMMATE_X.skills}" y="${item.labelY}">${esc(item.label)}</text>`;
const groupMarkup = (centerY, skills) => item => groupLabel(item) + item.rows.map(placed => linkedSkill(placed, centerY, skills)).join('');
const centerNode = (name, y) => `<g class="graph-node graph-center">${box(TEAMMATE_X.center, y, TEAMMATE_X.width, name)}</g>`;

function teammateGraph(view) {
  const placed = groupedLinks(view.links).reduce(placeGroup, { y: 8, items: [] });
  const centerY = Math.round(placed.y / 2 - NODE_H / 2);
  const skills = new Map(view.skills.map(skill => [skill.id, skill]));
  const body = placed.items.map(groupMarkup(centerY, skills)).join('') + centerNode(view.name, centerY);
  return svg(`Skills linked to ${view.name}`, TEAMMATE_X.skills + TEAMMATE_X.width + LABEL_ROOM, placed.y, body);
}

const linkColumns = name => [
  { label: name.label, value: name.value },
  { label: 'Link type', value: row => words(row.link_type) },
  { label: 'Strength', value: row => row.strength },
  { label: 'Class', value: row => row.class },
  { label: 'When', value: row => whenText(row.when) },
  { label: 'Load rate', value: row => row.load_rate, format: (value, row) => rateText(row) },
  { label: 'Loads', value: row => row.load_count, format: integer }
];

const SKILL_NAME = { label: 'Skill', value: row => row.skill };
const TEAMMATE_NAME = { label: 'Teammate', value: row => row.teammate };
const linkTable = (id, rows, ctx, [mode, name]) =>
  table(id, linkColumns(name), rows, { sort: ctx.state.sorts?.[id], rowAttrs: row => rowPivot(mode, name.value(row)), ...shownRows(ctx.state, id, LINK_LIMIT) });

const findingItem = (code, severity, detail) => `<li>${severityBadge(severity)} <span class="finding-code">${esc(words(code))}</span> ${esc(detail)}</li>`;
const findingList = (rows, item) => rows.length ? `<ul class="finding-list">${rows.map(item).join('')}</ul>` : emptyState('No findings.');
const gapFinding = row => findingItem(row.kind, row.severity, row.detail);
const skillFinding = row => findingItem(row.code, row.severity, row.target ? `${row.detail} (${row.target})` : row.detail);

const loadedCount = links => links.filter(row => row.load_count > 0).length;
const teammateStats = view => stats([
  ['Links', integer(view.links.length)],
  ['Strong', integer(view.links.filter(row => row.strength === 'strong').length)],
  ['Weak', integer(view.links.filter(row => row.strength === 'weak').length)],
  ['Sessions', integer(view.sessions)],
  ['Skills loaded', integer(loadedCount(view.links))],
  ['Findings', integer(view.findings.length)]
]);

const teammateLinks = (view, ctx) => [
  section('Linked skills', teammateGraph(view), 'Edge labels give the load rate: sessions that loaded the skill out of eligible sessions. Select a skill to open it.'),
  section('Links', linkTable('skill-graph-links', view.links, ctx, ['skill', SKILL_NAME]))
];

const noLinks = view => [section('Linked skills', emptyState(`${view.name} links no skills.`))];

const categoriesNote = categories => categories.length ? `Categories: ${categories.join(', ')}` : '';

const drawerButton = name => `<button data-teammate-drawer="${esc(name)}">Launches and cost</button>`;

const teammateBody = (view, ctx) => [
  section(view.name, teammateStats(view), categoriesNote(view.categories ?? []), drawerButton(view.name)),
  ...(view.links.length ? teammateLinks(view, ctx) : noLinks(view)),
  section('Findings', findingList(view.findings, gapFinding))
];

const PICKERS = {
  teammate: { mode: 'teammate', noun: 'teammate', label: 'Teammate', list: 'skill-graph-teammates', names: 'teammate_names', hint: 'Teammate name', empty: 'The roster has no teammates.', body: teammateBody },
  skill: { mode: 'skill', noun: 'skill', label: 'Skill', list: 'skill-graph-skills', names: 'skill_ids', hint: 'Skill id', empty: 'The catalog has no skills.', body: skillBody }
};

const emptyBody = spec => section(spec.label, emptyState(spec.empty));
const missingBody = (spec, detail) => section(spec.label, emptyState(`No ${spec.noun} named ${detail.missing}. Pick a ${spec.noun} from the list.`));
const foundBody = (spec, detail, ctx, uses) => spec.body(detail, ctx, uses).join('');
const bodyFor = detail => detail.missing ? missingBody : foundBody;
const namedBody = (spec, { detail, uses }, ctx) => detail ? bodyFor(detail)(spec, detail, ctx, uses) : emptyBody(spec);

const pickerValue = data => data.detail?.missing ?? data.detail?.name ?? data.detail?.id ?? '';
const namedMode = (data, ctx) =>
  `<div class="graph-toolbar">${picker(PICKERS[data.mode], data.summary, pickerValue(data))}</div>${namedBody(PICKERS[data.mode], data, ctx)}`;

const triggerItem = trigger =>
  `<li class="trigger${trigger.depth >= 1 ? ' deep' : ''}"><strong>${esc(trigger.phrase)}</strong> <span>${esc(trigger.when)}</span> <span class="meta">depth ${integer(trigger.depth)} · ${esc(sourceText(trigger.source))}</span></li>`;
const triggerList = triggers => triggers.length ? `<ol class="trigger-list">${triggers.map(triggerItem).join('')}</ol>` : emptyState('No entry triggers.');

const NEIGHBOR_X = { left: LABEL_ROOM, center: LABEL_ROOM + 310, right: LABEL_ROOM + 620, width: 220 };
const byStrength = (a, b) => STRENGTH_RANK[a.strength] - STRENGTH_RANK[b.strength];
const neighborList = view => [...view.outgoing.map(edge => ({ edge, target: edge.to, text: `${words(edge.type)} →` })), ...view.incoming.map(edge => ({ edge, target: edge.from, text: `← ${words(edge.type)}` }))];
const rowY = i => 8 + i * ROW;
const moreText = (hidden, noun, x, count) => hidden > 0 ? `<text class="group-label" x="${x}" y="${rowY(count) + 18}">+${integer(hidden)} more ${noun}</text>` : '';

function teammateNeighbor(row, i, centerY) {
  const y = rowY(i);
  const d = curve(NEIGHBOR_X.left + NEIGHBOR_X.width, y + NODE_H / 2, NEIGHBOR_X.center, centerY + NODE_H / 2);
  const tip = `${row.teammate} · ${words(row.link_type)} · load rate ${rateText(row)}`;
  const node = pivotNode('teammate', row.teammate, { x: NEIGHBOR_X.left, y, w: NEIGHBOR_X.width }, { cls: 'teammate-node', tip });
  return edgePath(`edge-${row.strength} edge-${row.class}`, d) + edgeLabel(rateText(row), NEIGHBOR_X.left - 10, y + 18, 'end') + node;
}

function skillNeighbor(item, i, centerY) {
  const y = rowY(i);
  const d = curve(NEIGHBOR_X.center + NEIGHBOR_X.width, centerY + NODE_H / 2, NEIGHBOR_X.right, y + NODE_H / 2);
  const node = pivotNode('skill', item.target, { x: NEIGHBOR_X.right, y, w: NEIGHBOR_X.width }, { cls: 'skill-node', tip: `${item.target} · ${item.text} · ${item.edge.reason}` });
  return edgePath(`skill-edge edge-${item.edge.class}`, d) + edgeLabel(item.text, NEIGHBOR_X.right + NEIGHBOR_X.width + 10, y + 18, 'start') + node;
}

const drawColumn = (items, draw, centerY) => items.slice(0, NODE_CAP).map((item, i) => draw(item, i, centerY)).join('');
const column = (items, draw, centerY, [noun, x]) => drawColumn(items, draw, centerY) + moreText(items.length - NODE_CAP, noun, x, NODE_CAP);
const rowCount = (left, right) => Math.min(NODE_CAP, Math.max(left.length, right.length)) + 1;
const centerSkill = (id, centerY) => `<g class="graph-node graph-center">${box(NEIGHBOR_X.center, centerY, NEIGHBOR_X.width, id)}</g>`;

function neighborGraph(view) {
  const mates = view.teammates.toSorted(byStrength);
  const skills = neighborList(view);
  const height = rowY(rowCount(mates, skills));
  const centerY = Math.round(height / 2 - NODE_H / 2);
  const body = column(mates, teammateNeighbor, centerY, ['teammates', NEIGHBOR_X.left]) + column(skills, skillNeighbor, centerY, ['skills', NEIGHBOR_X.right]) + centerSkill(view.id, centerY);
  return svg(`Teammates and skills around ${view.id}`, NEIGHBOR_X.right + NEIGHBOR_X.width + LABEL_ROOM, height + 8, body);
}

const FLOW = { column: 240, width: 200, top: 60, row: 64, height: 44 };
const reportShare = (reports, name) => reports[name] > 0 ? [`${name} ${percent(reports[`${name}_rate`])}`] : [];
const reportParts = reports => [`done ${percent(reports.done_rate)}`, ...['skipped', 'blocked', 'unreported'].flatMap(name => reportShare(reports, name))];
const reportText = reports => reports.tasks > 0 ? `${reportParts(reports).join(' · ')} of ${plural(reports.tasks, 'task', 'tasks')}` : 'no reports';
const shortReport = reports => reports.tasks > 0 ? `done ${percent(reports.done_rate)}` : 'no reports';

const placeStep = (column, index) => ({ x: 20 + column * FLOW.column, y: FLOW.top + index * FLOW.row });
const sceneSteps = (scene, column) => scene.steps.map((stepRow, index) => [stepRow.id, { step: stepRow, ...placeStep(column, index) }]);
const stepPlaces = scenes => new Map(scenes.flatMap(sceneSteps));

const sceneHead = (scene, column) =>
  `<text class="group-label" x="${20 + column * FLOW.column}" y="20">${esc(scene.type)}</text><text class="scene-goal" x="${20 + column * FLOW.column}" y="38">${esc(clip(scene.goal))}</text>`;

const stepNode = place =>
  `<g class="graph-node step-node" data-action="step" data-step="${esc(place.step.id)}" tabindex="0" role="button" aria-label="Show step ${esc(place.step.id)}" data-tip="${esc(place.step.do)}"><rect x="${place.x}" y="${place.y}" width="${FLOW.width}" height="${FLOW.height}" rx="6"/><text x="${place.x + 10}" y="${place.y + 18}">${esc(clip(place.step.id))}</text><text class="step-rate" x="${place.x + 10}" y="${place.y + 34}">${esc(shortReport(place.step.reports))}</text></g>`;

const forward = (from, to) => curve(from.x + FLOW.width, from.y + FLOW.height / 2, to.x, to.y + FLOW.height / 2);
const backward = (from, to) => `M${from.x} ${from.y + FLOW.height / 2} C${from.x - 16} ${from.y + FLOW.height / 2}, ${to.x - 16} ${to.y + FLOW.height / 2}, ${to.x} ${to.y + FLOW.height / 2}`;
const needsPath = (from, to) => to.x > from.x ? forward(from, to) : backward(from, to);
const needsEdge = (places, place) => need => places.has(need) ? edgePath('needs-edge', needsPath(places.get(need), place)) : '';
const needsEdges = places => place => place.step.needs.map(needsEdge(places, place)).join('');

function flowchart(view) {
  const places = stepPlaces(view.scenes);
  const tallest = Math.max(1, ...view.scenes.map(scene => scene.steps.length));
  const edges = [...places.values()].map(needsEdges(places)).join('');
  const body = view.scenes.map(sceneHead).join('') + edges + [...places.values()].map(stepNode).join('');
  return svg(`Steps of ${view.id}`, 20 + view.scenes.length * FLOW.column, FLOW.top + tallest * FLOW.row, body);
}

const stepRows = scenes => scenes.flatMap(scene => scene.steps.map(stepRow => ({ ...stepRow, scene: scene.type })));
const STEP_COLUMNS = [
  { label: 'Step', value: row => row.id },
  { label: 'Scene', value: row => row.scene },
  { label: 'When', value: row => row.when },
  { label: 'Do', value: row => row.do },
  { label: 'Check', value: row => row.check },
  { label: 'Needs', value: row => row.needs.join(', ') },
  { label: 'Source', value: row => sourceText(row.source) },
  { label: 'Reports', value: row => row.reports.done_rate, format: (value, row) => reportText(row.reports) }
];

const stepRowAttrs = row => `id="skill-graph-step-${esc(row.id)}" tabindex="-1"`;
const stepTable = (view, ctx) =>
  `<div class="step-table">${table('skill-graph-steps', STEP_COLUMNS, stepRows(view.scenes), { sort: ctx.state.sorts?.['skill-graph-steps'], rowAttrs: stepRowAttrs })}</div>`;

const topicItem = topic =>
  `<li><h3>${esc(topic.title)}</h3><p>${esc(topic.summary)}</p><p class="meta">${esc(topic.triggers.join(' · '))}</p><p class="meta">${esc(sourceText(topic.source))}</p></li>`;
const topicList = topics => `<ul class="topic-list">${topics.map(topicItem).join('')}</ul>`;

const stepSections = (view, ctx) => view.scenes.length
  ? [section('Steps', flowchart(view), 'Arrows follow needs. Select a step to show its row.'), section('Step detail', stepTable(view, ctx))]
  : [];
const topicSections = view => view.topics.length ? [section('Topics', topicList(view.topics))] : [];
const noLogic = view => view.scenes.length || view.topics.length ? [] : [section('Steps', emptyState(`${view.id} has no logic graph yet.`))];

const stepCount = scenes => scenes.reduce((total, scene) => total + scene.steps.length, 0);
const skillStats = view => stats([
  ['Teammates', integer(view.teammates.length)],
  ['Skill links', integer(view.outgoing.length + view.incoming.length)],
  ['Steps', integer(stepCount(view.scenes))],
  ['Loads', integer(view.loads)],
  ['Tasks', integer(view.tasks)],
  ['Findings', integer(view.findings.length)]
]);

const categoryBadge = category => category ? `<span class="badge category">${esc(category)}</span>` : '';

const startButton = view => `<button class="primary" data-action="start-workflow" data-id="${esc(view.id)}">Start a workflow with this skill</button>`;
const skillIntro = view =>
  `<div class="skill-head"><h2>${esc(view.id)}</h2>${digestBadge(view.digest)}${view.kind ? `<span class="badge">${esc(view.kind)}</span>` : ''}${categoryBadge(view.category)}${startButton(view)}</div>${view.intent ? `<p class="skill-intent">${esc(view.intent)}</p>` : ''}${skillStats(view)}`;

const usesSection = uses => section('Your workflows', usesMarkup(uses), 'The named workflows that use this skill.');
const logicSections = (view, ctx) => [...stepSections(view, ctx), ...topicSections(view), ...noLogic(view)];

function skillBody(view, ctx, uses) {
  return [
    `<section class="card">${skillIntro(view)}</section>`,
    section('Entry triggers', triggerList(view.triggers), 'A deep branch (depth 1 or more) is a trigger that the description does not name.'),
    section('Neighbors', neighborGraph(view), 'Teammates that link this skill on the left, typed skill links on the right. Select a node to open it.'),
    section('Teammate links', linkTable('skill-graph-teammates', view.teammates, ctx, ['teammate', TEAMMATE_NAME])),
    usesSection(uses),
    ...logicSections(view, ctx),
    section('Findings', findingList(view.findings, skillFinding))
  ];
}

const countBy = (rows, key) => rows.reduce((counts, row) => counts.set(row[key], (counts.get(row[key]) ?? 0) + 1), new Map());
const chip = (key, current) => ([value, label, count]) =>
  `<button class="chip" data-action="gap-filter" data-key="${key}" data-value="${esc(value)}" aria-pressed="${value === current}">${esc(label)} ${integer(count)}</button>`;
const chipGroup = (name, key, current, items) =>
  `<div class="chip-group" role="group" aria-label="${name}"><span class="meta">${name}</span>${items.map(chip(key, current)).join('')}</div>`;

const severityItems = (rows, counts) => [['', 'All', rows.length], ...SEVERITIES.map(severity => [severity, title(severity), counts.get(severity) ?? 0])];
const kindItems = (rows, counts) => [['', 'All', rows.length], ...[...counts].sort((a, b) => b[1] - a[1]).map(([kind, count]) => [kind, title(kind), count])];

const searchForm = q =>
  `<form data-action="gap-search" class="graph-picker" role="search"><label>Search gaps<input type="search" name="q" value="${esc(q)}" placeholder="Skill, teammate or text"></label><button type="submit">Search</button></form>`;

const haystack = row => [row.node, row.detail, row.kind, row.teammate ?? '', row.skill ?? ''].join(' ').toLowerCase();
const matchesGap = state => row =>
  (!state.severity || row.severity === state.severity) && (!state.gap || row.kind === state.gap) && haystack(row).includes(state.q.toLowerCase());

const NODE_MODES = { skill: 'skill', teammate: 'teammate' };
const nodeParts = node => [node.slice(0, node.indexOf(':')), node.slice(node.indexOf(':') + 1)];
const gapPivot = row => {
  const [kind, name] = nodeParts(row.node);
  return NODE_MODES[kind] ? rowPivot(NODE_MODES[kind], name) : '';
};

const GAP_COLUMNS = [
  { label: 'Severity', value: row => SEVERITIES.indexOf(row.severity), html: (value, row) => severityBadge(row.severity) },
  { label: 'Category', value: row => title(row.kind) },
  { label: 'Node', value: row => row.node },
  { label: 'Impact', value: row => row.impact, format: integer },
  { label: 'Detail', value: row => row.detail }
];

const gapTable = (rows, ctx) =>
  table('skill-graph-gaps', GAP_COLUMNS, rows, { sort: ctx.state.sorts?.['skill-graph-gaps'], rowAttrs: gapPivot, empty: 'No gaps match these filters.', ...shownRows(ctx.state, 'skill-graph-gaps', GAP_LIMIT) });

function gapsBody(data, ctx) {
  const rows = data.detail.gaps;
  const shown = rows.filter(matchesGap(ctx.state));
  const filters = chipGroup('Severity', 'severity', ctx.state.severity, severityItems(rows, countBy(rows, 'severity'))) + chipGroup('Category', 'gap', ctx.state.gap, kindItems(rows, countBy(rows, 'kind')));
  const note = `Showing ${integer(shown.length)} of ${plural(rows.length, 'gap', 'gaps')}, ranked by severity and impact. Select a row to open its skill or teammate.`;
  const content = rows.length ? `<p class="note" role="status">${esc(note)}</p>${gapTable(shown, ctx)}` : emptyState('The graph has no gaps.');
  return `<div class="graph-toolbar">${searchForm(ctx.state.q)}</div><section class="card"><div class="gap-filters">${filters}</div>${content}</section>`;
}

const BODIES = { teammate: namedMode, skill: namedMode, gaps: gapsBody };
const render = (data, ctx) => `${heading(data)}${modeBar(data.mode)}<div class="stack">${BODIES[data.mode](data, ctx)}</div>`;

const pivot = (element, ctx) => ctx.navigate([['mode', element.dataset.mode], [element.dataset.mode, element.dataset.target]]);
const mode = (element, ctx) => ctx.navigate([['mode', element.dataset.mode]]);
const pick = (form, ctx) => ctx.navigate([['mode', form.dataset.mode], [form.dataset.mode, form.elements.target.value.trim()]]);
const gapFilter = (element, ctx) => ctx.navigate([[element.dataset.key, element.dataset.value]]);
const gapSearch = (form, ctx) => ctx.navigate([['q', form.elements.q.value.trim()]]);

function showStep(row) {
  row.scrollIntoView({ block: 'center' });
  row.focus({ preventScroll: true });
}

const step = element => {
  const row = element.ownerDocument.getElementById(`skill-graph-step-${element.dataset.step}`);
  return row && showStep(row);
};

const startWorkflow = (element, ctx) => ctx.openWorkflow({ skill: element.dataset.id });

const actions = { workflow: openUse, 'start-workflow': startWorkflow, pivot, mode, pick, step, 'gap-filter': gapFilter, 'gap-search': gapSearch };

export default { ...HEAD, load, render, actions };
