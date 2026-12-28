import { burnChart } from '../charts.js';
import { clock, colorClass, dateTime, duration, emptyState, esc, knownTime, money, pageHeading, percent, range, rangeLabel, render as each, shortDate, tipAttrs } from '../format.js';
import { eventQuery, invocationQuery, iso, timeWindow } from '../state.js';
import { badge, rowFilter, shownRows, table } from '../tables.js';

const MINUTE = 60000;
const HOUR = 60 * MINUTE;
const HOLDS = [['until_probe', 'until next probe'], ['pinned', 'pinned']];
const HOLD_TEXT = Object.fromEntries(HOLDS);
const KEYLESS_WINDOWS = [['5h', '5h'], ['7d', '7d'], ['custom', 'Custom']];
const HISTORY_LIMIT = 30;
const REFUSAL_LIMIT = 1000;
const TOP_TEAMMATES = 5;
const NOTE_LIMIT = 240;
const MANUAL_BADGE = '<span class="badge">manual</span>';
const NO_OVERRIDES = { overrides: [], state_overrides: [] };
const seen = { key: '' };

const snapshotPools = ctx => ctx.snapshot?.snapshot?.pools ?? {};
const overridesOf = ctx => ctx.snapshot?.overrides ?? NO_OVERRIDES;
const poolsKey = ctx => JSON.stringify([snapshotPools(ctx), overridesOf(ctx)]);
const windowsOf = reading => reading.windows ?? [];
const rosterOf = ctx => ctx.snapshot?.filter_options?.teammates ?? [];

const windowMinutes = reading => windowsOf(reading).map(window => window.minutes ?? 0);
const longestMinutes = pools => Math.max(0, ...Object.values(pools).flatMap(windowMinutes));
const historyFrom = (ctx, from, now) => iso(Math.min(Date.parse(from), now - longestMinutes(snapshotPools(ctx)) * MINUTE));
const refusalQuery = query => ({ ...query, mode: 'rows', filter: [...query.filter, 'outcome:refused'], limit: REFUSAL_LIMIT });
const spendQuery = (ctx, now) => ({ ...eventQuery(ctx.state, now), by: 'pool,teammate' });

const historyQuery = (ctx, from, now) => ({ from: historyFrom(ctx, from, now), to: iso(now) });

function fetchAll(ctx, signal, invocations, now) {
  return Promise.all([
    ctx.api.quotaHistory(historyQuery(ctx, invocations.from, now), signal),
    ctx.api.invocations(refusalQuery(invocations), signal),
    ctx.api.breakdown(spendQuery(ctx, now), signal)
  ]);
}

const viewData = (now, from, [history, refusals, spend]) => ({ now, from, history, refusals, spend });

async function load(ctx, signal) {
  const now = Date.now();
  const invocations = invocationQuery(ctx.state, now);
  seen.key = poolsKey(ctx);
  return viewData(now, invocations.from, await fetchAll(ctx, signal, invocations, now));
}

const poolFilter = state => state.filters.filter(([key]) => key === 'pool').map(([, value]) => value);
const isChosen = (selected, pool) => !selected.length || selected.includes(pool);
const isSelected = selected => ([pool]) => isChosen(selected, pool);
const selectedPools = ctx => Object.entries(snapshotPools(ctx)).filter(isSelected(poolFilter(ctx.state)));

const clamp = (value, low, high) => Math.max(low, Math.min(high, value));
const resetTime = window => knownTime(window.resets_at);
const hoursLeft = (window, now) => (resetTime(window) - now) / HOUR;
const hasLeft = left => Number.isFinite(left) && left > 0;
const usedAt = (window, now) => resetTime(window) <= now ? 0 : window.used;
const elapsedShare = (window, left) => clamp(1 - left / (window.minutes / 60), 0.01, 1);
const paceOf = (window, now, left) => hasLeft(left) ? usedAt(window, now) / elapsedShare(window, left) : null;
const headroomOf = (window, now, left) => Math.max(0, 1 - usedAt(window, now)) / Math.max(hasLeft(left) ? left : 0, 1);

const paceText = value => Number.isFinite(value) ? `${value.toFixed(2)}×` : '—';
const headroomText = value => Number.isFinite(value) ? `${(100 * value).toFixed(2)}%` : '—';
const UNTIL_TEXT = [[left => hasLeft(left), left => duration(left * 60)], [left => left <= 0, () => 'Reset passed']];
const untilText = left => UNTIL_TEXT.find(([when]) => when(left))?.[1](left) ?? '—';
const resetText = window => Number.isFinite(resetTime(window)) ? `${shortDate(resetTime(window))} ${clock(resetTime(window))}Z` : '—';

const MINUTE_NAME = /^(\d+)m$/;
const UNITS = [[1440, 'd'], [60, 'h']];
const wholeUnit = minutes => UNITS.find(([size]) => minutes % size === 0);
const unitName = minutes => wholeUnit(minutes) ? `${minutes / wholeUnit(minutes)[0]}${wholeUnit(minutes)[1]}` : `${minutes}m`;
const minuteName = name => MINUTE_NAME.test(name) ? unitName(Number(name.match(MINUTE_NAME)[1])) : name;
const nameOf = window => minuteName(String(window.name));
const windowLabel = window => window.scope_model ? `${nameOf(window)} · ${window.scope_model}` : nameOf(window);
const probeText = window => Number.isFinite(window.probe_used) ? `Probe ${percent(window.probe_used)}` : 'Manual window';
const resetMeta = window => `Resets ${resetText(window)}`;
const probeMeta = window => window.manual ? `${esc(`${probeText(window)} · ${resetMeta(window)}`)} ${MANUAL_BADGE}` : esc(resetMeta(window));

const stat = ([name, value, tip]) => `<div class="stat"${tip ? ` ${tipAttrs(tip)}` : ''}><small>${esc(name)}</small><strong>${esc(value)}</strong></div>`;

function windowStats(window, now) {
  const left = hoursLeft(window, now);
  const stats = [
    ['Used', percent(usedAt(window, now))],
    ['Pace', paceText(paceOf(window, now, left)), 'Used share divided by elapsed share.'],
    ['Headroom / hour', headroomText(headroomOf(window, now, left)), 'Unused share divided by the hours until reset.'],
    ['Until reset', untilText(left)]
  ];
  return `<div class="stats">${stats.map(stat).join('')}</div>`;
}

const LEGEND = [
  ['accent', 'Actual', ''], ['muted', 'Ideal', ' stroke-dasharray="4 3"'],
  ['tight', 'Forecast', ' stroke-dasharray="4 3"'], ['cooling', 'Reset', ' stroke-dasharray="2 3"']
];
const lineSample = (color, dash) =>
  `<svg class="legend-line swatch-${color}" width="16" height="2" viewBox="0 0 16 2" aria-hidden="true"><line x1="0" y1="1" x2="16" y2="1" stroke="currentColor" stroke-width="2"${dash}/></svg>`;
const legendItem = ([color, name, dash]) => `<span>${lineSample(color, dash)}${name}</span>`;
const poolLegend = () => `<div class="lineup note burn-legend">${LEGEND.map(legendItem).join('')}</div>`;
const windowHead = window => `<div class="section-head"><h3>${esc(windowLabel(window))} window</h3><span class="meta">${probeMeta(window)}</span></div>`;
const burnOf = (window, { pool, data }) => burnChart({ pool, window, label: nameOf(window), entries: data.history?.entries ?? [], now: data.now });

const windowCard = (window, i, context) =>
  `<article class="pool-window">${windowHead(window)}${windowStats(window, context.data.now)}${burnOf(window, context)}</article>`;

const coolingText = reading => reading.cooling_until ? `cooling until ${dateTime(reading.cooling_until)} UTC` : '';
const signalNote = reading => reading.reason || reading.error || coolingText(reading) || 'no reading';
const NO_SIGNAL = /^no signal/i;
const signalText = note => NO_SIGNAL.test(note) ? note.replace(NO_SIGNAL, 'No quota signal') : `No quota signal · ${note}`;
const noSignal = reading => `<p class="note">${esc(signalText(signalNote(reading)))}</p>`;

const isIdle = window => !Number.isFinite(resetTime(window)) && !(window.used > 0);
const isActive = window => !isIdle(window);
const byUsed = now => (a, b) => usedAt(b, now) - usedAt(a, now);
const activeWindows = (reading, now) => windowsOf(reading).filter(isActive).toSorted(byUsed(now));
const idleNote = reading => {
  const idle = windowsOf(reading).filter(isIdle).map(windowLabel);
  return idle.length ? `<p class="note">No usage and no reset time: ${esc(idle.join(', '))}</p>` : '';
};
const windowGrid = (active, pool, data) => `<div class="two-up">${each(active, windowCard, { pool, data })}</div>${poolLegend()}`;
const activeBlock = (active, pool, data) => active.length ? windowGrid(active, pool, data) : '';
const signalBlock = reading => windowsOf(reading).length ? idleNote(reading) : noSignal(reading);

const holdText = hold => HOLD_TEXT[hold] ?? String(hold ?? '');
const overrideText = (what, hold, at) => `${what} · ${holdText(hold)} · set ${dateTime(at)} UTC`;
const bannerNote = note => note ? `<p>${esc(note)}</p>` : '';
const banner = (text, note) => `<div class="override-banner">${MANUAL_BADGE}<span>${esc(text)}</span>${bannerNote(note)}</div>`;
const stateBanner = r => banner(overrideText(`Forced ${r.manual_state}`, r.manual_state_hold, r.manual_state_set_at), r.manual_state_note);
const windowBanner = w => banner(overrideText(`${windowLabel(w)} ${percent(w.used)}`, w.override_hold, w.override_set_at), w.override_note);
const isManual = window => Boolean(window.manual);
const stateBanners = reading => reading.manual_state ? [stateBanner(reading)] : [];
const banners = reading => [...stateBanners(reading), ...windowsOf(reading).filter(isManual).map(windowBanner)];

const disabledAttr = disabled => disabled ? ' disabled' : '';
const actionButton = (action, pool, text, disabled = false) =>
  `<button data-action="${action}" data-pool="${esc(pool)}"${disabledAttr(disabled)}>${text}</button>`;
const controls = (pool, overridden) =>
  `<div class="pool-actions">${actionButton('setUsage', pool, 'Set usage')}${actionButton('clearOverride', pool, 'Clear override', !overridden)}${actionButton('markExhausted', pool, 'Mark exhausted')}</div>`;

const byCost = (a, b) => b.cost_usd - a.cost_usd;
const spendsIn = pool => cell => cell.row === pool && cell.cost_usd > 0;
const topCells = (spend, pool) => (spend?.cells ?? []).filter(spendsIn(pool)).sort(byCost).slice(0, TOP_TEAMMATES);
const teammateText = cell => `${cell.col} · ${money(cell.cost_usd, cell.unpriced_events)}`;
const teammateButton = roster => cell =>
  `<button class="text-button" data-teammate-drawer="${esc(cell.col)}" aria-label="Open teammate ${esc(cell.col)}"><span class="swatch ${colorClass(cell.col, roster)}"></span>${esc(teammateText(cell))}</button>`;
const teammateList = (cells, roster) => cells.length ? `<div class="lineup">${cells.map(teammateButton(roster)).join('')}</div>` : emptyState('No spend in this selection.');
const topTeammates = (pool, { data, roster }) => `<div><h3>Top teammates by spend</h3>${teammateList(topCells(data.spend, pool), roster)}</div>`;

const bannerBlock = notes => notes.length ? `<div>${notes.join('')}</div>` : '';

function cardParts(pool, reading, context) {
  const active = activeWindows(reading, context.data.now);
  const teammates = topTeammates(pool, context);
  return active.length ? [activeBlock(active, pool, context.data), signalBlock(reading), teammates] : [teammates, signalBlock(reading)];
}

const cardId = i => `pool-card-${i}`;

const cardHead = (pool, reading, notes) => `<div class="section-head"><h2>${esc(pool)} ${badge(reading.state)}</h2>${controls(pool, notes.length > 0)}</div>`;

function poolCard([pool, reading], i, context) {
  const notes = banners(reading);
  const body = `<div class="stack">${bannerBlock(notes)}${cardParts(pool, reading, context).join('')}</div>`;
  return `<section class="card pool-card" data-pool="${esc(pool)}" id="${cardId(i)}" tabindex="-1">${cardHead(pool, reading, notes)}${body}</section>`;
}

const poolCards = (list, context) => list.length ? each(list, poolCard, context) : emptyState('No pool readings in this selection.');

const ACTION_TEXT = { set: () => 'Set usage', clear: () => 'Clear override', force_state: entry => entry.state === 'exhausted' ? 'Mark exhausted' : `Force ${entry.state}` };
const actionText = entry => ACTION_TEXT[entry.action]?.(entry) ?? String(entry.action ?? 'Manual');
const usedSuffix = used => Number.isFinite(used) ? ` ${percent(used)}` : '';
const entryDetail = entry => entry.window ? `${windowLabel({ name: entry.window, scope_model: entry.scope_model })}${usedSuffix(entry.used)}` : '';
const joinNote = (...parts) => parts.filter(Boolean).join(' · ');
const manualRow = entry => ({ time: Date.parse(entry.ts), pool: entry.pool, action: actionText(entry), note: joinNote(entryDetail(entry), entry.note) });
const refusalRow = row => ({ time: Date.parse(row.ts), pool: row.pool ?? 'unknown', action: 'Refused', note: joinNote(row.requested, row.reason) });
const isManualIn = (from, selected) => entry => entry.source === 'manual' && Date.parse(entry.ts) >= from && isChosen(selected, entry.pool);
const newestFirst = (a, b) => b.time - a.time;

function historyRows(data, selected) {
  const manual = (data.history?.entries ?? []).filter(isManualIn(Date.parse(data.from), selected)).map(manualRow);
  return [...manual, ...(data.refusals?.rows ?? []).map(refusalRow)].sort(newestFirst);
}

const HISTORY_COLUMNS = [
  { label: 'Time (UTC)', value: row => row.time, format: dateTime },
  { label: 'Pool', value: row => row.pool },
  { label: 'Action', value: row => row.action },
  { label: 'Note', value: row => row.note || null }
];

const historyOptions = ctx => ({ sort: ctx.state.sorts?.['quota-history'], ...shownRows(ctx.state, 'quota-history', HISTORY_LIMIT), rowAttrs: row => rowFilter('pool', row.pool), empty: 'No overrides or refusals in this selection.' });
const isCut = refusals => refusals?.total > refusals?.rows?.length;
const cutNote = refusals => isCut(refusals) ? `<p class="note">Only the newest ${refusals.rows.length} of ${refusals.total} refusals are loaded.</p>` : '';
const historyTable = (data, ctx) => `${table('quota-history', HISTORY_COLUMNS, historyRows(data, poolFilter(ctx.state)), historyOptions(ctx))}${cutNote(data.refusals)}`;

const section = (name, content) => `<section class="card"><div class="section-head"><h2>${esc(name)}</h2></div>${content}</section>`;
const HEAD = { title: 'Usage pools', intro: 'Compare consumption with the reset schedule and adjust probe readings.' };
const heading = (ctx, now) => pageHeading(HEAD.title, HEAD.intro, rangeLabel(timeWindow(ctx.state, now)));

const worstWindow = (reading, now) => windowsOf(reading).toSorted(byUsed(now))[0] ?? null;
const worstLeft = (worst, now) => worst ? hoursLeft(worst, now) : NaN;

function summaryRow([pool, reading], i, now) {
  const worst = worstWindow(reading, now);
  const left = worstLeft(worst, now);
  return { pool, state: reading.state, target: cardId(i), used: worst ? usedAt(worst, now) : null, pace: worst ? paceOf(worst, now, left) : null, left };
}

const leftValue = row => Number.isFinite(row.left) ? row.left : null;
const jumpButton = (value, row) => `<button class="text-button" data-action="jump" data-target="${row.target}" aria-label="Go to pool ${esc(value)}">${esc(value)}</button>`;
const SUMMARY_COLUMNS = [
  { label: 'Pool', value: row => row.pool, html: jumpButton },
  { label: 'State', value: row => row.state ?? 'unknown', html: value => badge(value) },
  { label: 'Worst %', value: row => row.used, format: percent },
  { label: 'Pace', value: row => row.pace, format: paceText },
  { label: 'Until reset', value: leftValue, format: value => Number.isFinite(value) ? untilText(value) : '—' }
];

const summaryRows = (list, now) => list.map((entry, i) => summaryRow(entry, i, now));
const summaryOptions = ctx => ({ sort: ctx.state.sorts?.['pool-summary'] });
const summaryTable = (list, data, ctx) => list.length ? section('Closest limits', table('pool-summary', SUMMARY_COLUMNS, summaryRows(list, data.now), summaryOptions(ctx))) : '';

function render(data, ctx) {
  const list = selectedPools(ctx);
  const cards = poolCards(list, { data, roster: rosterOf(ctx) });
  return `${heading(ctx, data.now)}<div class="stack">${summaryTable(list, data, ctx)}${cards}${section('Override and refusal history', historyTable(data, ctx))}</div>`;
}

const percentValue = used => Number.isFinite(used) ? Math.round(used * 1000) / 10 : 0;
const pairAttrs = (i, value) => `min="0" max="100" step="0.1" data-action="sync" data-pair="${i}" value="${value}"`;
const sliderInput = (label, i, value) => `<label>${esc(label)} used (%)<input type="range" name="slider-${i}" ${pairAttrs(i, value)}></label>`;
const numberInput = (label, i, value) =>
  `<label><input type="number" name="used-${i}" required aria-label="${esc(label)} percent" ${pairAttrs(i, value)}></label>`;
const pairFields = (label, i, value) => `<div class="window-fields">${sliderInput(label, i, value)}${numberInput(label, i, value)}</div>`;
const hiddenInput = (name, value) => `<input type="hidden" name="${name}" value="${esc(value ?? '')}">`;
const windowFields = (window, i) =>
  hiddenInput(`window-${i}`, window.name) + hiddenInput(`scope-${i}`, window.scope_model) + pairFields(`${windowLabel(window)} window`, i, percentValue(window.used));

const optionTag = selected => ([value, text]) => `<option value="${esc(value)}"${value === selected ? ' selected' : ''}>${esc(text)}</option>`;
const selectField = (label, name, options, selected) => `<label>${esc(label)}<select name="${name}">${options.map(optionTag(selected)).join('')}</select></label>`;
const customField = '<label>Custom window<input name="custom" placeholder="90m, 12h or 2d" autocomplete="off"></label>';
const keylessFields = () =>
  `<p class="note">This pool has no quota window. Choose a window to add 1.</p><div class="window-fields">${selectField('Window', 'window', KEYLESS_WINDOWS, '5h')}${customField}</div>${pairFields('New window', 0, 0)}`;
const usageFields = windows => windows.length ? each(windows, windowFields) : keylessFields();

const RESET_FIELD = '<label>Reset time (UTC)<input name="resets_at" type="datetime-local"><small>Leave blank to keep the probe reset time.</small></label>';
const noteField = note => `<label>Note<textarea name="note" rows="2" maxlength="${NOTE_LIMIT}">${esc(note)}</textarea></label>`;
const firstManual = reading => windowsOf(reading).find(isManual) ?? {};
const holdOf = reading => firstManual(reading).override_hold ?? reading.manual_state_hold ?? 'until_probe';
const noteOf = reading => firstManual(reading).override_note ?? reading.manual_state_note ?? '';
const MODAL_ACTIONS = '<p class="form-error" role="alert" data-error hidden></p><div class="dialog-actions"><button type="button" data-close="modal">Cancel</button><button class="primary" type="submit">Save</button></div>';

function modalHtml(pool, reading) {
  const windows = windowsOf(reading);
  const head = `<div class="drawer-head"><h2>Set usage · ${esc(pool)}</h2></div>`;
  const fields = usageFields(windows) + RESET_FIELD + selectField('Duration', 'hold', HOLDS, holdOf(reading)) + noteField(noteOf(reading));
  return `<form data-action="save" data-pool="${esc(pool)}" data-windows="${windows.length}">${head}${fields}${MODAL_ACTIONS}</form>`;
}

const readingOf = (ctx, pool) => snapshotPools(ctx)[pool] ?? {};
const setUsage = (element, ctx) => ctx.openDialog(modalHtml(element.dataset.pool, readingOf(ctx, element.dataset.pool)));

const isPartner = element => field => field.name !== element.name;
const partners = element => [...element.form.querySelectorAll(`[data-pair="${element.dataset.pair}"]`)].filter(isPartner(element));
const assign = value => field => Object.assign(field, { value });
const copyPair = element => partners(element).forEach(assign(element.value));
const sync = element => element.validity?.valid !== false && copyPair(element);

const reader = form => name => form.elements.namedItem(name)?.value ?? '';
const resetsAt = text => text ? `${text.slice(0, 16)}:00Z` : null;
const usedOf = (get, i) => Number(get(`used-${i}`)) / 100;
const windowRequest = (get, resets) => i => ({ window: get(`window-${i}`), scope_model: get(`scope-${i}`) || null, used: usedOf(get, i), resets_at: resets });
const keylessName = get => get('window') === 'custom' ? get('custom').trim() : get('window');
const keylessRequest = (get, resets) => [{ window: keylessName(get), scope_model: null, used: usedOf(get, 0), resets_at: resets }];
const windowRequests = (count, get, resets) => count ? range(count).map(windowRequest(get, resets)) : keylessRequest(get, resets);
const setBody = (pool, count, get) =>
  ({ action: 'set', pool, windows: windowRequests(count, get, resetsAt(get('resets_at'))), hold: get('hold'), note: get('note').trim() || null });

async function submit(form, ctx) {
  const pool = form.dataset.pool;
  await ctx.api.override(setBody(pool, Number(form.dataset.windows), reader(form)));
  form.closest('dialog')?.close();
  ctx.toast(`Saved the usage of ${pool}`);
}

const showError = form => error => Object.assign(form.querySelector('[data-error]'), { textContent: error.message, hidden: false });

async function save(form, ctx) {
  const button = form.querySelector('[type="submit"]');
  button.disabled = true;
  await submit(form, ctx).catch(showError(form));
  button.disabled = false;
}

const CLEAR = pool => ({ action: 'clear', pool, window: null, scope_model: null });
const ofPool = pool => item => item.pool === pool;
const stateOf = (overrides, pool) => overrides.state_overrides?.find(ofPool(pool)) ?? null;
const failed = (ctx, what) => error => ctx.toast(`${what} failed: ${error.message}`);
const restored = (ctx, pool) => () => ctx.toast(`Restored the state override of ${pool}`);
const undoer = (ctx, pool, expected, prior) => () =>
  ctx.api.override({ action: 'undo_state', pool, expected, prior }).then(restored(ctx, pool), failed(ctx, 'Undo'));

async function forceExhausted(pool, ctx) {
  const prior = stateOf(overridesOf(ctx), pool);
  const result = await ctx.api.override({ action: 'mark_exhausted', pool, prior });
  const expected = stateOf(result.overrides, pool);
  ctx.toast(`Marked ${pool} exhausted`, { undo: undoer(ctx, pool, expected, prior) });
}

async function clearPool(pool, ctx) {
  await ctx.api.override(CLEAR(pool));
  ctx.toast(`Cleared the overrides of ${pool}`);
}

const markExhausted = (element, ctx) => forceExhausted(element.dataset.pool, ctx).catch(failed(ctx, 'Mark exhausted'));
const clearOverride = (element, ctx) => clearPool(element.dataset.pool, ctx).catch(failed(ctx, 'Clear override'));

function reloadOnChange(ctx, key) {
  seen.key = key;
  ctx.refresh();
}

const live = ctx => poolsKey(ctx) !== seen.key && reloadOnChange(ctx, poolsKey(ctx));

function jump(element) {
  const card = element.ownerDocument.getElementById(element.dataset.target);
  card?.scrollIntoView({ block: 'start' });
  card?.focus({ preventScroll: true });
}

const actions = { setUsage, sync, save, markExhausted, clearOverride, jump };

export default { ...HEAD, load, render, actions, live };
