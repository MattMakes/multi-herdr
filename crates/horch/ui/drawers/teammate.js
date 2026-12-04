import { flowList, stackedBars } from '../charts.js';
import { colorClass, dateTime, esc, integer, money, percent, projectNames, tipAttrs, title } from '../format.js';
import { eventQuery, invocationQuery, setFilter } from '../state.js';
import { badge, rowFilter, table } from '../tables.js';

const OUTCOMES = ['spawned', 'substituted', 'refused', 'launch_failed'];
const DASH = '—';

const requestedBy = (state, name) => setFilter(state, 'requested', name);
const assignedTo = (state, name) => setFilter(state, 'teammate', name);

const LOADS = {
  invocations: (api, { all }, signal) => api.invocations({ ...all, mode: 'breakdown', by: 'requested' }, signal),
  trend: (api, { requested }, signal) => api.invocations({ ...requested, mode: 'series', by: 'outcome' }, signal),
  flows: (api, { requested }, signal) => api.invocations({ ...requested, mode: 'flows' }, signal),
  recent: (api, { requested }, signal) => api.invocations({ ...requested, mode: 'rows', limit: 20, sort: 'ts', dir: 'desc' }, signal),
  spend: (api, { events }, signal) => api.breakdown({ ...events, by: 'teammate' }, signal),
  models: (api, { events }, signal) => api.breakdown({ ...events, by: 'model' }, signal)
};

const queriesFor = (name, state, now) => ({
  all: invocationQuery(state, now),
  requested: invocationQuery(requestedBy(state, name), now),
  events: eventQuery(assignedTo(state, name), now)
});

const loadEntry = (queries, ctx, signal) => ([key, fetch]) => fetch(ctx.api, queries, signal).then(body => [key, body]);

async function load(name, ctx, signal) {
  const queries = queriesFor(name, ctx.state, Date.now());
  const entries = await Promise.all(Object.entries(LOADS).map(loadEntry(queries, ctx, signal)));
  return { name, ...Object.fromEntries(entries) };
}

const rosterOf = ctx => ctx.snapshot?.filter_options?.teammates ?? [];
const rowFor = (body, name) => body.rows?.find(row => row.key === name);
const fixed = value => Number.isFinite(value) ? value.toFixed(1) : DASH;

const section = (name, content, className = 'card') =>
  `<section class="${className}"><div class="section-head"><div><h2>${esc(name)}</h2></div></div>${content}</section>`;

const stat = ([name, value, tip]) => `<div class="stat" ${tipAttrs(tip)}><small>${esc(name)}</small><strong>${esc(value)}</strong></div>`;

function tiles(calls, spend) {
  const list = [
    ['Invocations', integer(calls?.count ?? 0), 'Launch attempts that requested this teammate'],
    ['Share of all invocations', percent(calls?.share ?? 0), 'This teammate\'s launch attempts / all launch attempts in the selection'],
    ['Cost', money(spend?.cost_usd, spend?.unpriced_events), 'Estimated USD of this teammate\'s sessions; * marks unpriced events'],
    ['Cost per DONE', money(spend?.cost_per_done), 'Cost / sessions that finished DONE'],
    ['Cache hit', percent(spend?.cache_hit), 'cache_read / (cache_read + fresh)'],
    ['Median session minutes', fixed(spend?.median_minutes), 'Median wall-clock minutes of this teammate\'s sessions']
  ];
  return `<div class="card stats drawer-stats">${list.map(stat).join('')}</div>`;
}

const outcomeOrder = (a, b) => OUTCOMES.indexOf(a.key) - OUTCOMES.indexOf(b.key);
const orderedTrend = trend => ({ ...trend, series: (trend.series ?? []).toSorted(outcomeOrder) });
const trendChart = trend => stackedBars(orderedTrend(trend), { key: 'outcome', format: integer, w: 640, h: 220, title: 'Invocations by outcome' });

const OUTCOME_COLUMNS = [
  { label: 'Outcome', value: row => row.outcome, format: title },
  { label: 'Invocations', value: row => row.count, format: integer }
];
const outcomeRows = calls => OUTCOMES.map(outcome => ({ outcome, count: calls?.[outcome] ?? 0 }));

const MODEL_COLUMNS = [
  { label: 'Model', value: row => row.key },
  { label: 'Sessions', value: row => row.records, format: integer },
  { label: 'Cost', value: row => row.cost_usd, format: (value, row) => money(value, row.unpriced_events) },
  { label: 'Cache hit', value: row => row.cache_hit, format: percent }
];
const modelOptions = ctx => ({ sort: ctx.state.sorts?.models, rowAttrs: row => rowFilter('model', row.key) });

const sessionButton = (row, name) =>
  `<button class="text-button" data-action="session" data-record="${esc(row.record_id)}" data-teammate="${esc(name)}" aria-label="Open session ${esc(row.record_id)}">${esc(row.ran_as ?? DASH)}</button>`;
const ranAsCell = name => (value, row) => row.record_id ? sessionButton(row, name) : esc(value ?? DASH);
const modeText = (value, row) => row.backfilled ? `${value} · backfilled` : value;
const projectText = names => value => names.get(value) ?? value ?? DASH;

const recentColumns = (name, names) => [
  { label: 'Time (UTC)', value: row => row.ts, format: dateTime },
  { label: 'Requested', value: row => row.requested },
  { label: 'Ran as', value: row => row.ran_as, html: ranAsCell(name) },
  { label: 'Outcome', value: row => row.outcome, format: title },
  { label: 'Reason', value: row => row.reason },
  { label: 'Pool', value: row => row.pool },
  { label: 'Pool state', value: row => row.pool_state, html: badge },
  { label: 'Mode', value: row => row.mode, format: modeText },
  { label: 'Invoked by', value: row => row.by },
  { label: 'Project', value: row => row.project, format: projectText(names) },
  { label: 'Run', value: row => row.run },
  { label: 'Task', value: row => row.task },
  { label: 'Launch ms', value: row => row.launch_ms, format: integer }
];

const sessionRow = (row, name) =>
  `data-row="session" data-action="session" data-record="${esc(row.record_id)}" data-teammate="${esc(name)}" tabindex="0" aria-label="Open session ${esc(row.record_id)}"`;
const recentRow = name => row => row.record_id ? sessionRow(row, name) : rowFilter('outcome', row.outcome);
const recentOptions = (ctx, name) => ({ sort: ctx.state.sorts?.['recent invocations'], rowAttrs: recentRow(name) });
const recentProjects = rows => projectNames(rows.map(row => row.project).filter(Boolean));

function head(name, roster) {
  const swatch = `<span class="swatch ${colorClass(name, roster)}"></span>`;
  return `<div class="drawer-head"><div><small class="drawer-eyebrow">Teammate</small><h2 id="drawer-title">${swatch}${esc(name)}</h2></div><button data-close="drawer">Close</button></div>`;
}

function twoTables(data, ctx) {
  const outcomes = table('outcomes', OUTCOME_COLUMNS, outcomeRows(rowFor(data.invocations, data.name)), { sort: ctx.state.sorts?.outcomes });
  const models = table('models', MODEL_COLUMNS, data.models.rows ?? [], modelOptions(ctx));
  return `<div class="two-up drawer-tables">${section('Outcomes', outcomes)}${section('Models', models)}</div>`;
}

function recentTable(data, ctx) {
  const recent = data.recent.rows ?? [];
  return table('recent invocations', recentColumns(data.name, recentProjects(recent)), recent, recentOptions(ctx, data.name));
}

const filterButton = name =>
  `<button class="primary drawer-filter" data-action="filterTeammate" data-teammate="${esc(name)}">Filter the page to this teammate</button>`;

function parts(data, ctx, roster) {
  return [
    head(data.name, roster),
    tiles(rowFor(data.invocations, data.name), rowFor(data.spend, data.name)),
    section('Invocation trend', trendChart(data.trend), 'card drawer-chart'),
    twoTables(data, ctx),
    section('Requested as this teammate, ran as', flowList(data.flows.links ?? [], { roster })),
    section('Last 20 invocations', recentTable(data, ctx)),
    filterButton(data.name)
  ];
}

const render = (data, ctx) => parts(data, ctx, rosterOf(ctx)).join('');

const actions = {
  session: (element, ctx) => ctx.openSession(element.dataset.record, element.dataset.teammate),
  filterTeammate: (element, ctx) => ctx.setFilter('teammate', element.dataset.teammate)
};

export default { load, render, actions };
