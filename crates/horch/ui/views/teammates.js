import { flowChart, rhythmHeat, sparkline, stackedBars, trendCard } from '../charts.js';
import { colorClass, emptyState, esc, integer, money, percent, shortDate, utcDate } from '../format.js';
import { apiFilter, EVENT_KEYS, INVOCATION_KEYS, invocationQuery } from '../state.js';
import { rowFilter, table } from '../tables.js';

const HEAD = { title: 'Teammates', intro: 'Launch outcomes, token spend and the routes between teammates.' };
const TOKEN_CLASSES = ['input', 'cache_write_5m', 'cache_write_1h', 'cache_read', 'output'];

const LOADS = {
  series: ['invocation', (api, query, signal) => api.invocations({ ...query, mode: 'series', by: 'teammate' }, signal)],
  trends: ['shared', (api, query, signal) => api.invocations({ ...query, mode: 'series', by: 'requested' }, signal)],
  invocations: ['shared', (api, query, signal) => api.invocations({ ...query, mode: 'breakdown', by: 'requested' }, signal)],
  flows: ['invocation', (api, query, signal) => api.invocations({ ...query, mode: 'flows' }, signal)],
  rhythm: ['invocation', (api, query, signal) => api.invocations({ ...query, mode: 'rhythm' }, signal)],
  spend: ['shared', (api, query, signal) => api.breakdown({ ...query, by: 'teammate' }, signal)]
};

const acceptsBoth = key => EVENT_KEYS.has(key) && INVOCATION_KEYS.has(key);
const SHARED_KEYS = new Set([...EVENT_KEYS].filter(acceptsBoth));
const outsideSharedScope = ([key]) => !SHARED_KEYS.has(key);
const filterKey = ([key]) => key;
const excludedKeys = filters => [...new Set(filters.filter(outsideSharedScope).map(filterKey))];

const loadEntry = (api, queries, signal) => ([name, [scope, fetch]]) =>
  fetch(api, queries[scope], signal).then(body => [name, body]);

async function load({ api, state }, signal) {
  const invocation = invocationQuery(state, Date.now());
  const shared = { ...invocation, filter: apiFilter(state.filters, SHARED_KEYS) };
  const entries = await Promise.all(Object.entries(LOADS).map(loadEntry(api, { invocation, shared }, signal)));
  return { from: shared.from, excluded: excludedKeys(state.filters), ...Object.fromEntries(entries) };
}

const rosterOf = ctx => ctx.snapshot?.filter_options?.teammates ?? [];
const tokenTotal = tokens => tokens ? TOKEN_CLASSES.reduce((total, name) => total + (tokens[name] ?? 0), 0) : null;
const keyed = rows => new Map((rows ?? []).map(row => [row.key, row]));
const trendOf = (series, name) => series.series?.find(entry => entry.key === name)?.values ?? (series.buckets ?? []).map(() => 0);

const NO_CALLS = { count: 0, substituted: 0, refused: 0, launch_failed: 0 };
const NO_SPEND = { cost_usd: null, share: null, unpriced_events: 0, cost_per_done: null, cache_hit: null, median_minutes: null };
const callsOf = row => row ? { count: row.count, substituted: row.substituted, refused: row.refused, launch_failed: row.launch_failed } : {};

function leaderRow(name, { invoked, spent, trends }) {
  const spend = spent.get(name);
  const tokens = tokenTotal(spend?.tokens);
  return { ...NO_SPEND, ...spend, ...NO_CALLS, ...callsOf(invoked.get(name)), name, tokens, trend: trendOf(trends, name) };
}

const byCount = (a, b) => b.count - a.count;
const leaderRowFrom = sources => name => leaderRow(name, sources);
const unionKeys = (left, right) => [...new Set([...left.keys(), ...right.keys()])];

function leaderRows(data) {
  const sources = { invoked: keyed(data.invocations.rows), spent: keyed(data.spend.rows), trends: data.trends };
  return unionKeys(sources.invoked, sources.spent).map(leaderRowFrom(sources)).sort(byCount);
}

const swatch = (name, roster) => `<span class="swatch ${colorClass(name, roster)}"></span>`;
const drawerButton = roster => name =>
  `<button class="text-button" data-teammate-drawer="${esc(name)}" aria-label="Open teammate ${esc(name)}">${swatch(name, roster)}${esc(name)} ↗</button>`;
const costText = (value, row) => money(value, row.unpriced_events);
const medianText = value => Number.isFinite(value) ? value.toFixed(1) : '—';
const trendCell = roster => (value, row) => sparkline(row.trend, row.name, { roster });

const leaderColumns = roster => [
  { label: 'Teammate', value: row => row.name, html: drawerButton(roster) },
  { label: 'Invocations', value: row => row.count, format: integer, bar: true },
  { label: 'Substituted', value: row => row.substituted, format: integer, bar: true },
  { label: 'Refused', value: row => row.refused, format: integer, bar: true },
  { label: 'Launch failed', value: row => row.launch_failed, format: integer, bar: true },
  { label: 'Tokens', value: row => row.tokens, format: integer, bar: true },
  { label: 'Cost', value: row => row.cost_usd, format: costText, bar: true },
  { label: 'Cost share', value: row => row.share, format: percent, bar: true, tip: 'Teammate cost divided by the total cost in the selection' },
  { label: 'Cost / DONE', value: row => row.cost_per_done, format: money, bar: true },
  { label: 'Cache hit', value: row => row.cache_hit, format: percent, bar: true },
  { label: 'Median min', value: row => row.median_minutes, format: medianText, bar: true },
  { label: 'Trend', value: row => row.trend.at(-1) ?? 0, html: trendCell(roster) }
];

const section = (name, content, note = '') =>
  `<section class="card"><div class="section-head"><div><h2>${esc(name)}</h2>${note ? `<p>${esc(note)}</p>` : ''}</div></div>${content}</section>`;

const coverageText = since => `Refusals and launch failures complete since ${utcDate(since)} UTC`;
const isLater = (since, from) => Boolean(since) && Date.parse(since) > Date.parse(from);
const coverageNote = (since, from) => isLater(since, from) ? `<p class="note">${esc(coverageText(since))}</p>` : '';

function heading(data) {
  const range = `${shortDate(data.from)} – ${shortDate(data.series.to ?? Date.now())} · UTC`;
  const intro = `<p>${esc(HEAD.intro)}</p>`;
  return `<div class="page-heading"><div><h1>Teammates</h1>${intro}${coverageNote(data.invocations.complete_since, data.from)}</div><span class="meta">${esc(range)}</span></div>`;
}

const trendItem = roster => row => trendCard(row.name, row.trend, row.count, { roster });
const trendGrid = (rows, roster) => rows.length ? `<div class="trend-grid">${rows.map(trendItem(roster)).join('')}</div>` : emptyState();
const leaderOptions = (ctx, roster) => ({
  sort: ctx.state.sorts?.leaderboard,
  rowAttrs: row => rowFilter('teammate', row.name),
  barColor: row => colorClass(row.name, roster)
});

const attemptsText = series => `${integer(series.total ?? 0)} launch attempts in selected range`;
const invocationBars = (series, roster) => stackedBars(series, { key: 'teammate', roster, format: integer, title: 'Invocations per day by teammate' });
const isInvoked = row => row.count > 0;
const rhythmChart = rhythm => rhythm.total ? rhythmHeat(rhythm) : emptyState();
const leaderboardNote = excluded => excluded?.length ? `Leaderboard columns exclude ${excluded.join(', ')} filters.` : '';

function sections(data, ctx, roster) {
  const rows = leaderRows(data);
  return [
    section('Invocations per day', invocationBars(data.series, roster), attemptsText(data.series)),
    section('Leaderboard', table('leaderboard', leaderColumns(roster), rows, leaderOptions(ctx, roster)), leaderboardNote(data.excluded)),
    section('Teammate trends', trendGrid(rows.filter(isInvoked), roster)),
    section('Requested → ran as', flowChart(data.flows, { roster }), 'Band width represents invocation count'),
    section('Invocation rhythm', rhythmChart(data.rhythm), 'By weekday and UTC hour')
  ];
}

const render = (data, ctx) => `${heading(data)}<div class="stack">${sections(data, ctx, rosterOf(ctx)).join('')}</div>`;

export default { ...HEAD, load, render };
