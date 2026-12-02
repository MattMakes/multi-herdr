import { flowChart, rhythmHeat, sparkline, stackedBars, trendCard } from '../charts.js';
import { colorClass, emptyState, esc, integer, money, percent, shortDate, utcDate } from '../format.js';
import { eventQuery, invocationQuery } from '../state.js';
import { rowFilter, table } from '../tables.js';

const TOKEN_CLASSES = ['input', 'cache_write_5m', 'cache_write_1h', 'cache_read', 'output'];

const LOADS = {
  series: (api, query, signal) => api.invocations({ ...query, mode: 'series', by: 'teammate' }, signal),
  trends: (api, query, signal) => api.invocations({ ...query, mode: 'series', by: 'requested' }, signal),
  invocations: (api, query, signal) => api.invocations({ ...query, mode: 'breakdown', by: 'requested' }, signal),
  flows: (api, query, signal) => api.invocations({ ...query, mode: 'flows' }, signal),
  rhythm: (api, query, signal) => api.invocations({ ...query, mode: 'rhythm' }, signal),
  spend: (api, query, signal, events) => api.breakdown({ ...events, by: 'teammate' }, signal)
};

const loadEntry = (ctx, signal, now) => ([name, fetch]) =>
  fetch(ctx.api, invocationQuery(ctx.state, now), signal, eventQuery(ctx.state, now)).then(body => [name, body]);

async function load(ctx, signal) {
  const now = Date.now();
  const entries = await Promise.all(Object.entries(LOADS).map(loadEntry(ctx, signal, now)));
  return { from: invocationQuery(ctx.state, now).from, ...Object.fromEntries(entries) };
}

const rosterOf = ctx => ctx.snapshot?.filter_options?.teammates ?? [];
const tokenTotal = tokens => tokens ? TOKEN_CLASSES.reduce((total, name) => total + (tokens[name] ?? 0), 0) : null;
const keyed = rows => new Map((rows ?? []).map(row => [row.key, row]));
const trendOf = (series, name) => series.series?.find(entry => entry.key === name)?.values ?? (series.buckets ?? []).map(() => 0);

function leaderRow(name, { invoked, spent, trends }) {
  const calls = invoked.get(name);
  const spend = spent.get(name);
  return {
    name,
    count: calls?.count ?? 0,
    share: calls?.share ?? 0,
    substituted: calls?.substituted ?? 0,
    refused: calls?.refused ?? 0,
    failed: calls?.launch_failed ?? 0,
    tokens: tokenTotal(spend?.tokens),
    cost: spend?.cost_usd ?? null,
    unpriced: spend?.unpriced_events ?? 0,
    perDone: spend?.cost_per_done ?? null,
    cache: spend?.cache_hit ?? null,
    median: spend?.median_minutes ?? null,
    trend: trendOf(trends, name)
  };
}

const byCount = (a, b) => b.count - a.count;

function leaderRows(data) {
  const sources = { invoked: keyed(data.invocations.rows), spent: keyed(data.spend.rows), trends: data.trends };
  const names = [...new Set([...sources.invoked.keys(), ...sources.spent.keys()])];
  return names.map(name => leaderRow(name, sources)).sort(byCount);
}

const swatch = (name, roster) => `<span class="swatch ${colorClass(name, roster)}"></span>`;
const drawerButton = roster => name =>
  `<button class="text-button" data-teammate-drawer="${esc(name)}" aria-label="Open teammate ${esc(name)}">${swatch(name, roster)}${esc(name)} ↗</button>`;
const costText = (value, row) => money(value, row.unpriced);
const medianText = value => value === null ? '—' : value.toFixed(1);
const trendCell = roster => (value, row) => sparkline(row.trend, row.name, { roster });

const leaderColumns = roster => [
  { label: 'Teammate', value: row => row.name, html: drawerButton(roster) },
  { label: 'Invocations', value: row => row.count, format: integer, bar: true },
  { label: 'Share', value: row => row.share, format: percent },
  { label: 'Substituted', value: row => row.substituted, format: integer },
  { label: 'Refused', value: row => row.refused, format: integer },
  { label: 'Launch failed', value: row => row.failed, format: integer },
  { label: 'Tokens', value: row => row.tokens, format: integer, bar: true },
  { label: 'Cost', value: row => row.cost, format: costText, bar: true },
  { label: 'Cost / DONE', value: row => row.perDone, format: money },
  { label: 'Cache hit', value: row => row.cache, format: percent },
  { label: 'Median min', value: row => row.median, format: medianText },
  { label: 'Trend', value: row => row.trend.at(-1) ?? 0, html: trendCell(roster) }
];

const section = (name, content, note = '') =>
  `<section class="card"><div class="section-head"><div><h2>${esc(name)}</h2>${note ? `<p>${esc(note)}</p>` : ''}</div></div>${content}</section>`;

const coverageText = since => `Refusals and launch failures complete since ${utcDate(since)} UTC`;
const isLater = (since, from) => Boolean(since) && Date.parse(since) > Date.parse(from);
const coverageNote = (since, from) => isLater(since, from) ? `<p class="note">${esc(coverageText(since))}</p>` : '';

function heading(data) {
  const range = `${shortDate(data.from)} – ${shortDate(data.series.to ?? Date.now())} · UTC`;
  const intro = '<p>Launch outcomes, token spend and the routes between teammates.</p>';
  return `<div class="page-heading"><div><h1>Teammates</h1>${intro}${coverageNote(data.invocations.complete_since, data.from)}</div><span class="meta">${esc(range)}</span></div>`;
}

const trendItem = roster => row => trendCard(row.name, row.trend, row.count, { roster });
const trendGrid = (rows, roster) => rows.length ? `<div class="trend-grid">${rows.map(trendItem(roster)).join('')}</div>` : emptyState();
const leaderOptions = (ctx, roster) => ({
  sort: ctx.state.sorts?.leaderboard,
  rowAttrs: row => rowFilter('teammate', row.name),
  barColor: row => colorClass(row.name, roster)
});

function render(data, ctx) {
  const roster = rosterOf(ctx);
  const rows = leaderRows(data);
  const attempts = `${integer(data.series.total ?? 0)} launch attempts in selected range`;
  return heading(data) + '<div class="stack">' +
    section('Invocations per day', stackedBars(data.series, { key: 'teammate', roster, format: integer, title: 'Invocations per day by teammate' }), attempts) +
    section('Leaderboard', table('leaderboard', leaderColumns(roster), rows, leaderOptions(ctx, roster))) +
    section('Teammate trends', trendGrid(rows.filter(row => row.count > 0), roster)) +
    section('Requested → ran as', flowChart(data.flows, { roster }), 'Band width represents invocation count') +
    section('Invocation rhythm', data.rhythm.total ? rhythmHeat(data.rhythm) : emptyState(), 'By weekday and UTC hour') +
    '</div>';
}

export default { load, render };
