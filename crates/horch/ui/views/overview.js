import { gauge, spendCalendar, streamGraph } from '../charts.js';
import { clock, dateTime, duration, emptyState, esc, filterAttrs, integer, knownTime, money, pageHeading, percent, rangeLabel, projectNames, shortDate, tipAttrs, title, utcDate } from '../format.js';
import { applyPlan, livePlan, liveTable, matchesFilters } from '../live.js';
import { brushDomain, eventQuery, invocationQuery, timeWindow } from '../state.js';
import { badge, rowFilter, rowSession, shownRows, table } from '../tables.js';

export const STACK_KEYS = ['teammate', 'phase', 'agent', 'project', 'plan', 'run', 'kind', 'model', 'pool', 'via', 'effort'];
const DAY = 86400000;
const MINUTE = 60000;
const TIME_KEYS = new Set(['date', 'hour', 'weekday']);
const TOKEN_CLASSES = ['input', 'cache_write_5m', 'cache_write_1h', 'cache_read', 'output'];
const DASH = '—';
const HEAD = { title: 'Fleet overview', intro: 'Spend, quota headroom and the panes running now.' };
const NOTICE_LIMIT = 10;

const DEFINITIONS = {
  spend: 'Cost from UTC midnight to now inside the filters.',
  orchestrator: 'Cost with kind orchestrator divided by total cost.',
  cache: 'Cache read divided by cache read plus fresh tokens. Fresh is input plus cache writes.',
  idle: 'Cost of events that arrive while a record is idle, divided by total cost.',
  done: 'Cost of records with status done divided by their count.',
  launches: 'All launch attempts since UTC midnight inside the filters.'
};

const stackOf = state => STACK_KEYS.includes(state.stack) ? state.stack : 'teammate';
const todayState = (state, now) => ({ ...state, custom: [Math.floor(now / DAY) * DAY, now] });
const isTimeFilter = ([key]) => TIME_KEYS.has(key);
const calendarState = (state, now) => ({ ...state, custom: [brushDomain(now).from, now], filters: state.filters.filter(pair => !isTimeFilter(pair)) });

const LOADS = {
  stream: (api, state, now, signal) => api.series({ ...eventQuery(state, now), metric: 'cost', by: stackOf(state) }, signal),
  range: (api, state, now, signal) => api.breakdown({ ...eventQuery(state, now), by: 'teammate' }, signal),
  today: (api, state, now, signal) => api.breakdown({ ...eventQuery(todayState(state, now), now), by: 'teammate' }, signal),
  launches: (api, state, now, signal) => api.invocations({ ...invocationQuery(todayState(state, now), now), mode: 'breakdown', by: 'outcome' }, signal),
  calendar: (api, state, now, signal) => api.series({ ...eventQuery(calendarState(state, now), now), metric: 'cost', bucket: '1d' }, signal)
};

const loadEntry = (ctx, now, signal) => ([name, fetch]) => fetch(ctx.api, ctx.state, now, signal).then(body => [name, body]);

async function load(ctx, signal) {
  const entries = await Promise.all(Object.entries(LOADS).map(loadEntry(ctx, Date.now(), signal)));
  return Object.fromEntries(entries);
}

const snapOf = ctx => ctx.snapshot?.snapshot ?? {};
const optionsOf = ctx => ctx.snapshot?.filter_options ?? {};
const nowOf = ctx => Date.parse(snapOf(ctx).generated_at) || Date.now();
const allLive = ctx => snapOf(ctx).live ?? [];
const liveRows = ctx => allLive(ctx).filter(row => matchesFilters(row, ctx.state.filters));
const num = value => Number.isFinite(value) ? value : 0;
const tokenCount = tokens => TOKEN_CLASSES.reduce((total, name) => total + num(tokens?.[name]), 0);
const eventCount = list => list.reduce((total, row) => total + num(row.events), 0);
const tokensOf = list => list.reduce((total, row) => total + tokenCount(row.tokens), 0);
const modelNames = list => list.map(row => row.model).join(', ');

const unpricedTip = list => list?.length ? `Includes ${integer(eventCount(list))} unpriced event(s), ${integer(tokensOf(list))} tokens not in $: ${modelNames(list)}` : '';
const joinTips = (...tips) => tips.filter(Boolean).join(' ');
const tipOr = text => text ? ` ${tipAttrs(text)}` : '';

const noteHtml = note => note ? `<p>${note}</p>` : '';
const sectionHead = (name, { extra = '', note = '' }) => `<div class="section-head"><div><h2>${esc(name)}</h2>${noteHtml(note)}</div>${extra}</div>`;
const sectionAttrs = ({ id, sig }) => id ? ` id="${id}" data-sig="${sig}"` : '';
const section = (name, content, parts = {}) => `<section class="card"${sectionAttrs(parts)}>${sectionHead(name, parts)}${content}</section>`;

const mix = (value, char) => Math.imul(value ^ char.charCodeAt(0), 16777619) >>> 0;
const signature = text => [...text].reduce(mix, 2166136261).toString(36);

const option = selected => key => `<option value="${esc(key)}"${key === selected ? ' selected' : ''}>${esc(title(key))}</option>`;
const stackSelect = stack => `<label>Stack by<select id="overview-stack" name="stack" data-action="stack">${STACK_KEYS.map(option(stack)).join('')}</select></label>`;

const nameOr = names => key => names.get(key) ?? String(key);
const projectLabel = ctx => nameOr(projectNames(optionsOf(ctx).projects ?? []));
const labelFor = (stack, ctx) => stack === 'project' ? projectLabel(ctx) : String;

function heroFigure(range) {
  const totals = range?.totals ?? {};
  const figure = `<span class="hero-figure"${tipOr(unpricedTip(range?.unpriced))}>${esc(money(num(totals.cost_usd), totals.unpriced_events))}</span>`;
  return `${figure} in selected range`;
}

function spendSection(data, ctx) {
  const stack = stackOf(ctx.state);
  const options = { key: stack, roster: optionsOf(ctx).teammates ?? [], label: labelFor(stack, ctx), format: money, title: 'Spend stream graph' };
  return section('Spend over time', streamGraph(data.stream, options), { extra: stackSelect(stack), note: heroFigure(data.range) });
}

const unscoped = reading => (reading.windows ?? []).filter(item => !item.scope_model);
const scopedWindows = reading => (reading.windows ?? []).filter(item => item.scope_model);
const higher = (top, item) => !top || num(item.used) > num(top.used) ? item : top;
const worstWindow = reading => unscoped(reading).reduce(higher, null);
const isManual = reading => Boolean(reading.manual_state) || (reading.windows ?? []).some(item => item.manual);
const stateOf = reading => reading.manual_state ?? reading.state;

const minutesLeft = (item, now) => (knownTime(item.resets_at) - now) / MINUTE;
const elapsedOf = (item, now) => item.minutes - minutesLeft(item, now);
const paceOf = (item, now) => num(item.used) / Math.max(0.01, elapsedOf(item, now) / item.minutes);
const untilFull = (item, now) => (1 - item.used) * elapsedOf(item, now) / item.used;
const fillsFirst = (item, now) => item.used > 0 && untilFull(item, now) < minutesLeft(item, now);
const pendingForecast = (item, now) => fillsFirst(item, now) ? `100% in ${duration(untilFull(item, now))}` : 'Within limit to reset';
const forecast = (item, now) => item.used >= 1 ? 'Exhausted now' : pendingForecast(item, now);
const hasReset = (item, now) => Number.isFinite(minutesLeft(item, now));
const resetText = item => `resets ${shortDate(item.resets_at)} ${clock(item.resets_at)}Z`;
const paceParts = (item, now) => hasReset(item, now) ? [`${paceOf(item, now).toFixed(2)}×`, forecast(item, now)] : [];
const resetPart = (item, now) => item && hasReset(item, now) ? resetText(item) : '';
const scopedText = item => `${item.scope_model} ${item.name} ${Math.round(100 * num(item.used))}%`;
const coolingText = reading => reading.cooling_until ? `cooling until ${shortDate(reading.cooling_until)} ${clock(reading.cooling_until)}Z` : '';
const signalNote = reading => reading.no_signal ? 'no signal · public work only' : reading.reason ?? 'no reading';
const emptyNote = reading => reading.error ?? signalNote(reading);

const worstScoped = reading => scopedWindows(reading).reduce(higher, null);
const scopedPart = reading => worstScoped(reading) ? scopedText(worstScoped(reading)) : '';
const windowNote = (item, now) => [item.name, ...paceParts(item, now)];

const noWindowNote = reading => scopedWindows(reading).length ? [] : [emptyNote(reading)];

const joinParts = parts => parts.filter(Boolean).join(' · ');

function poolNoteLines(reading, now) {
  const item = worstWindow(reading);
  const first = item ? windowNote(item, now) : noWindowNote(reading);
  const second = [resetPart(item, now), scopedPart(reading), coolingText(reading), reading.manual_state_note ?? ''];
  return [joinParts(first), joinParts(second)].filter(Boolean);
}

const noteLine = text => `<div class="note pool-note" data-tip="${esc(text)}">${esc(text)}</div>`;

const manualPill = reading => isManual(reading) ? ' <span class="badge" data-tip="A manual override is active">manual</span>' : '';
const poolGauge = (name, reading) => gauge(name, worstWindow(reading) ? { used: worstWindow(reading).used, state: stateOf(reading) } : null);

function poolRow([name, reading], now) {
  const head = `<button class="text-button" ${filterAttrs('pool', name)}>${esc(name)}</button> ${badge(stateOf(reading))}${manualPill(reading)}`;
  return `<div class="gauge-row">${poolGauge(name, reading)}<div>${head}${poolNoteLines(reading, now).map(noteLine).join('')}</div></div>`;
}

const chosenPools = filters => filters.filter(([key]) => key === 'pool').map(([, value]) => value);
const poolShown = chosen => ([name]) => !chosen.length || chosen.includes(name);
const poolEntries = ctx => Object.entries(snapOf(ctx).pools ?? {}).filter(poolShown(chosenPools(ctx.state.filters)));
const poolRowAt = now => entry => poolRow(entry, now);
const poolList = rows => rows.length ? `<div class="gauge-list">${rows.join('')}</div>` : emptyState('No pool readings in this selection.');
const POOL_LINK = '<button class="text-button" data-view="pools">Pool details ↗</button>';

function poolsSection(ctx) {
  const content = poolList(poolEntries(ctx).map(poolRowAt(nowOf(ctx))));
  return section('Usage pools', content, { id: 'overview-pools', sig: signature(content), extra: POOL_LINK });
}

const totalsOf = response => response?.totals ?? {};
const rowCosts = rows => Object.fromEntries(rows.map(row => [row.record_id, num(row.cost_usd)]));
const rowUnpriced = rows => rows.reduce((total, row) => total + num(row.unpriced_events), 0);
const addedCost = costs => (total, row) => total + Math.max(0, num(row.cost_usd) - (costs[row.record_id] ?? 0));
const spendToday = (base, rows) => num(base.cost) + rows.reduce(addedCost(base.costs), 0);
const spendText = (base, rows) => money(spendToday(base, rows), num(base.unpriced) + rowUnpriced(rows));

function spendStat(today, rows) {
  const base = { cost: num(totalsOf(today).cost_usd), unpriced: num(totalsOf(today).unpriced_events), costs: rowCosts(rows) };
  const attrs = ` data-live="overview" data-field="spend-today" data-base="${base.cost}" data-unpriced="${base.unpriced}" data-costs="${esc(JSON.stringify(base.costs))}"`;
  return ['Spend today', spendText(base, rows), joinTips(DEFINITIONS.spend, unpricedTip(today?.unpriced)), attrs];
}

const stat = ([name, value, tip, attrs = '']) =>
  `<div class="stat" ${tipAttrs(tip)} tabindex="0" role="group"><small>${esc(name)}</small><strong${attrs}>${esc(value)}</strong></div>`;

const RANGE_TILES = [
  ['Orchestrator share', totals => percent(totals.orchestrator_share), DEFINITIONS.orchestrator],
  ['Cache hit', totals => percent(totals.cache_hit), DEFINITIONS.cache],
  ['Idle spend share', totals => percent(totals.idle_spend_share), DEFINITIONS.idle],
  ['Cost per DONE', totals => money(totals.cost_per_done, totals.unpriced_events), DEFINITIONS.done]
];

const rangeTile = totals => ([name, value, tip]) => [name, value(totals), tip];
const launchTile = launches => ['Invocations today', integer(num(launches?.total)), DEFINITIONS.launches];

function insights(data, rows) {
  const tiles = [spendStat(data.today, rows), ...RANGE_TILES.map(rangeTile(totalsOf(data.range))), launchTile(data.launches)];
  return `<div class="card stats">${tiles.map(stat).join('')}</div>`;
}

const isOrchestrator = row => row.kind === 'orchestrator';
export const fleetCount = snapshot => (snapshot?.live ?? []).filter(isOrchestrator).length;
const liveNoteText = (rows, ctx) => `${integer(rows.length)} of ${integer(allLive(ctx).length)} panes in selection · ${integer(fleetCount(snapOf(ctx)))} fleets · updates live`;
const liveNote = (rows, ctx) => `<span data-live="overview" data-field="live-note">${esc(liveNoteText(rows, ctx))}</span>`;
const STRUCTURE = ['record_id', 'role', 'via', 'project', 'model', 'phase', 'run', 'plan', 'idle', 'pool', 'pool_state'];
const structureOf = row => STRUCTURE.map(key => row[key] ?? null);
const structureText = row => JSON.stringify(structureOf(row));
const liveSig = (rows, ctx) => signature(JSON.stringify([rows.map(structureText).sort(), ctx.state.sorts?.live ?? null]));

function liveSection(rows, ctx) {
  const options = { sort: ctx.state.sorts?.live, projects: optionsOf(ctx).projects ?? [], roster: optionsOf(ctx).teammates ?? [] };
  return section('Live panes', liveTable(rows, options), { id: 'overview-live', sig: liveSig(rows, ctx), note: liveNote(rows, ctx) });
}

const calendarSection = data =>
  section('35-day spend calendar', spendCalendar(data.calendar ?? { buckets: [] }), { note: esc('Daily UTC spend inside the current filters') });

const unpricedNotice = row => ({
  signal: 'Unpriced model', record: `${row.model} *`, reason: `${integer(num(row.events))} event(s), ${integer(tokenCount(row.tokens))} tokens not in $`,
  at: row.last_event_at ?? null, attrs: rowFilter('model', row.model)
});
const unreadNotice = note => ({
  signal: 'Unread session', record: `${note.role} (${note.agent})`, reason: note.reason, at: note.last_event_at ?? null, attrs: rowSession(note.record_id)
});

const newer = (left, right) => !left || (right && Date.parse(right) > Date.parse(left)) ? right : left;
const lastEventAt = note => note.last_event_at;
const newestOf = notes => notes.map(lastEventAt).reduce(newer, null) ?? null;
const systemRow = size => `data-row="view" data-view="system" tabindex="0" aria-label="Open the System view for ${size} unread sessions"`;

const groupNotice = notes => ({
  signal: 'Unread sessions', record: `${integer(notes.length)} sessions`, reason: notes[0].reason, at: newestOf(notes), attrs: systemRow(notes.length)
});

const reasonNotice = notes => notes.length > 1 ? groupNotice(notes) : unreadNotice(notes[0]);
const byReason = (groups, note) => groups.set(note.reason, [...(groups.get(note.reason) ?? []), note]);
const unreadNotices = unread => [...unread.reduce(byReason, new Map()).values()].map(reasonNotice);
const UNREAD_FILTER_KEYS = new Set(['project', 'teammate', 'pool']);
const isUnreadFilter = ([key]) => UNREAD_FILTER_KEYS.has(key);
const unreadMatcher = filters => note => matchesFilters(note, filters.filter(isUnreadFilter));
const unreadRows = ctx => (snapOf(ctx).unread ?? []).filter(unreadMatcher(ctx.state.filters));
const errorNotices = error => error ? [{ signal: 'Collector error', record: 'collector', reason: error, at: null }] : [];

const dayTime = (value, now) => utcDate(value) === utcDate(now) ? clock(value) : dateTime(value);
const eventTime = now => value => value ? dayTime(value, now) : DASH;
const noticeColumns = now => [
  { label: 'Signal', value: row => row.signal },
  { label: 'Record', value: row => row.record },
  { label: 'Reason', value: row => row.reason },
  { label: 'Last event (UTC)', value: row => row.at, format: eventTime(now) }
];

function noticeRows(unpriced, ctx) {
  const unread = unreadNotices(unreadRows(ctx));
  return [...unpriced.map(unpricedNotice), ...unread, ...errorNotices(ctx.snapshot?.server?.last_error)];
}

function noticesSection(unpriced, ctx) {
  const rows = noticeRows(unpriced, ctx);
  const options = { sort: ctx.state.sorts?.notices, rowAttrs: row => row.attrs, empty: 'No collector notices.', ...shownRows(ctx.state, 'notices', NOTICE_LIMIT) };
  const content = `<div data-unpriced-models="${esc(JSON.stringify(unpriced))}">${table('notices', noticeColumns(nowOf(ctx)), rows, options)}</div>`;
  return section('Collector notices', content, { id: 'overview-notices', sig: signature(content) });
}

const topPlan = plan => plan ? `<button class="top-plan" ${filterAttrs('plan', plan)}><small>Top plan</small>${esc(plan)}</button>` : '';

const headingAside = ctx =>
  `<div class="lineup">${topPlan(snapOf(ctx).insights?.top_plan)}${rangeLabel(timeWindow(ctx.state, nowOf(ctx)))}</div>`;
const heading = ctx => pageHeading(HEAD.title, HEAD.intro, headingAside(ctx));

function render(data, ctx) {
  const rows = liveRows(ctx);
  const hero = `<div class="hero-layout">${spendSection(data, ctx)}${poolsSection(ctx)}</div>`;
  const tail = [liveSection(rows, ctx), calendarSection(data), noticesSection(data.range?.unpriced ?? [], ctx)].join('');
  return `${heading(ctx)}<div class="stack">${insights(data, rows)}${hero}${tail}</div>`;
}

const SECTION_HEAD = /^<section class="card" id="([^"]+)" data-sig="([^"]+)"/;
const isStale = (node, sig) => Boolean(node) && node.dataset.sig !== sig;

function replaceNode(node, markup) {
  node.outerHTML = markup;
}

const rewriteNode = (node, sig, markup) => isStale(node, sig) && replaceNode(node, markup);
const rewriteKey = (root, [, id, sig], markup) => rewriteNode(root.querySelector(`#${id}`), sig, markup);
const rewrite = root => markup => rewriteKey(root, markup.match(SECTION_HEAD), markup);

const storedUnpriced = root => JSON.parse(root.querySelector('[data-unpriced-models]')?.dataset.unpricedModels ?? '[]');

function spendEntry(root, rows) {
  const node = root.querySelector('[data-field="spend-today"]');
  const base = { cost: Number(node?.dataset.base), unpriced: Number(node?.dataset.unpriced), costs: JSON.parse(node?.dataset.costs ?? '{}') };
  return { id: 'overview', field: 'spend-today', text: spendText(base, rows) };
}

function live(ctx, root) {
  const rows = liveRows(ctx);
  [poolsSection(ctx), liveSection(rows, ctx), noticesSection(storedUnpriced(root), ctx)].forEach(rewrite(root));
  const overview = [spendEntry(root, rows), { id: 'overview', field: 'live-note', text: liveNoteText(rows, ctx) }];
  applyPlan(root, [...livePlan(rows), ...overview]);
}

const actions = {
  stack: (element, ctx) => ctx.setSettings([['stack', element.value]])
};

export default { ...HEAD, load, render, live, actions };
