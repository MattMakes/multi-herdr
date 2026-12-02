import { createApi, connectStream } from './api.js';
import { brushContour } from './charts.js';
import { createDialogs } from './dialogs.js';
import { clock, esc, projectNames, shortDate } from './format.js';
import * as model from './state.js';
import overview from './views/overview.js';
import pools from './views/pools.js';
import teammates from './views/teammates.js';
import sessions from './views/sessions.js';
import explore from './views/explore.js';
import system from './views/system.js';
import sessionDrawer from './drawers/session.js';
import teammateDrawer from './drawers/teammate.js';

const VIEW_MODULES = { overview, pools, teammates, sessions, explore, system };
const DRAWERS = { session: sessionDrawer, teammate: teammateDrawer };
const DRAWER_TITLES = { session: 'Session detail', teammate: 'Teammate' };
const THEME_KEY = 'horch.telemetry.theme';
const STATUS_TEXT = { live: 'collector live', reconnecting: 'reconnecting…', disconnected: 'disconnected' };
const WEEKDAYS = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];
const FILTER_SELECTS = [['project', 'Project', 'All projects'], ['pool', 'Pool', 'All pools'], ['teammate', 'Teammate', 'All teammates']];
const OPTION_LISTS = { project: 'projects', pool: 'pools', teammate: 'teammates' };
const TYPING = 'input,select,textarea,[contenteditable="true"]';

const $ = (doc, selector) => doc.querySelector(selector);
const metaContent = (doc, name) => doc.querySelector(`meta[name="${name}"]`)?.content ?? '';
const viewModule = app => VIEW_MODULES[app.state.view];
const viewTitle = id => model.VIEWS.find(([name]) => name === id)?.[1] ?? id;
const isAbort = error => error?.name === 'AbortError';
const errorNote = error => `<p class="note form-error" role="alert">${esc(error.message || String(error))}</p>`;

function readTheme(win) {
  try {
    return win.localStorage.getItem(THEME_KEY) === 'light' ? 'light' : 'dark';
  } catch {
    return 'dark';
  }
}

function saveTheme(win, theme) {
  try {
    win.localStorage.setItem(THEME_KEY, theme);
  } catch {
    return;
  }
}

function applyTheme(doc, theme) {
  const other = theme === 'dark' ? 'Light' : 'Dark';
  doc.documentElement.dataset.theme = theme;
  $(doc, '#theme').textContent = other;
  $(doc, '#theme').setAttribute('aria-label', `Switch to ${other.toLowerCase()} theme`);
}

function toggleTheme(app) {
  const theme = app.doc.documentElement.dataset.theme === 'dark' ? 'light' : 'dark';
  applyTheme(app.doc, theme);
  saveTheme(app.win, theme);
}

function contextOf(app) {
  return {
    api: app.api,
    state: { ...app.state, sorts: app.sorts },
    snapshot: app.snapshot,
    setFilter: (key, value) => crossFilter(app, [[key, value]]),
    openSession: (id, back) => openDrawer(app, { type: 'session', id, back }),
    openTeammate: name => openDrawer(app, { type: 'teammate', id: name }),
    openDialog: html => app.dialogs.openModal(html),
    toast: (message, options) => app.dialogs.toast(message, options),
    refresh: () => reload(app)
  };
}

const navButton = current => ([id, title]) => `<button data-view="${id}" aria-pressed="${id === current}">${title}</button>`;

function renderNav(app) {
  $(app.doc, '#nav').innerHTML = model.VIEWS.map(navButton(app.state.view)).join('');
}

const liveCount = snapshot => snapshot?.snapshot?.live?.length ?? 0;
const fleetCount = snapshot => snapshot?.snapshot?.projects ?? 0;
const generatedAt = snapshot => snapshot?.snapshot?.generated_at;

function renderSummary(app) {
  if (!app.snapshot) return;
  const text = `${fleetCount(app.snapshot)} fleets · ${liveCount(app.snapshot)} live panes · ${clock(generatedAt(app.snapshot))}Z`;
  $(app.doc, '#summary').textContent = text;
}

function renderStatus(app, status) {
  const pill = $(app.doc, '#status');
  pill.className = `live meta ${status}`;
  pill.textContent = STATUS_TEXT[status];
}

const optionTag = selected => ([value, label]) => `<option value="${esc(value)}"${value === selected ? ' selected' : ''}>${esc(label)}</option>`;
const selectTag = (id, label, options, selected) =>
  `<label>${esc(label)}<select id="${id}">${options.map(optionTag(selected)).join('')}</select></label>`;

function rangeSelect(state) {
  const options = state.custom ? [...model.RANGES, ['custom', 'Brush selection']] : model.RANGES;
  return selectTag('range', 'Time', options, state.custom ? 'custom' : state.range);
}

const firstValue = (filters, key) => filters.find(([name]) => name === key)?.[1] ?? '';
const optionValues = (app, key) => app.snapshot?.filter_options?.[OPTION_LISTS[key]] ?? [];
const withSelected = (values, selected) => selected && !values.includes(selected) ? [...values, selected] : values;
const projectLabel = names => value => [value, names.get(value) ?? value];
const plainLabel = value => [value, value];
const labelOf = (key, app) => key === 'project' ? projectLabel(projectNames(optionValues(app, 'project'))) : plainLabel;

function filterSelect(app, [key, label, all]) {
  const selected = firstValue(app.state.filters, key);
  const values = withSelected(optionValues(app, key), selected);
  return selectTag(key, label, [['', all], ...values.map(labelOf(key, app))], selected);
}

function hourText(value) {
  return `${String(value).padStart(2, '0')}:00 UTC`;
}

const CHIP_TEXT = {
  hour: hourText,
  weekday: value => WEEKDAYS[Number(value)] ?? value
};

function chipText(app, key, value) {
  if (key === 'project') return projectNames(optionValues(app, 'project')).get(value) ?? value;
  return CHIP_TEXT[key]?.(value) ?? value;
}

const filterChip = app => ([key, value]) =>
  `<button class="chip" data-clear="${esc(key)}" data-value="${esc(value)}" aria-label="Remove filter ${esc(key)} ${esc(value)}">${esc(key)}: ${esc(chipText(app, key, value))} ×</button>`;

function brushChip(state) {
  if (!state.custom) return '';
  const [from, to] = state.custom;
  return `<button class="chip" data-clear="time" aria-label="Remove the brush selection">Brush ${esc(shortDate(from))} – ${esc(shortDate(to - 1))} ×</button>`;
}

function filtersMarkup(app) {
  const selects = [rangeSelect(app.state), ...FILTER_SELECTS.map(field => filterSelect(app, field))].join('');
  const chips = brushChip(app.state) + app.state.filters.map(filterChip(app)).join('');
  return `${selects}<div class="chips">${chips}</div>`;
}

function renderFilters(app) {
  const markup = filtersMarkup(app);
  if (markup === app.filtersMarkup) return;
  const box = $(app.doc, '#filters');
  const focused = box.contains(app.doc.activeElement) ? app.doc.activeElement.id : '';
  app.filtersMarkup = markup;
  box.innerHTML = markup;
  if (focused) app.doc.getElementById(focused)?.focus();
}

function brushDomain(app) {
  const domain = model.brushDomain(Date.now());
  const selection = app.brush.preview ?? model.timeWindow(app.state, domain.to);
  return { ...domain, selection };
}

const emptySeries = { buckets: [], series: [] };

function renderBrush(app) {
  const domain = brushDomain(app);
  $(app.doc, '#brush').innerHTML = brushContour(app.brush.series ?? emptySeries, domain);
  const [from, to] = domain.selection;
  const dates = [shortDate(domain.from), `${shortDate(from)} · ${shortDate(Math.max(from, to - 1))}`, shortDate(domain.to)];
  $(app.doc, '#brush-dates').innerHTML = dates.map(text => `<span>${esc(text)}</span>`).join('');
}

async function loadBrush(app) {
  const domain = model.brushDomain(Date.now());
  const params = { metric: 'cost', bucket: '1d', from: model.iso(domain.from), to: model.iso(domain.to) };
  app.brush.series = await app.api.series(params).catch(() => null);
  renderBrush(app);
}

function brushTime(app, event) {
  const bounds = $(app.doc, '#brush').getBoundingClientRect();
  const domain = model.brushDomain(Date.now());
  const ratio = Math.max(0, Math.min(1, (event.clientX - bounds.left) / bounds.width));
  return domain.from + ratio * (domain.to - domain.from);
}

function beginBrush(app, event) {
  if (event.button !== 0) return;
  app.brush.anchor = brushTime(app, event);
  event.currentTarget.setPointerCapture(event.pointerId);
}

function moveBrush(app, event) {
  if (app.brush.anchor === null) return;
  const end = brushTime(app, event);
  app.brush.preview = [Math.min(app.brush.anchor, end), Math.max(app.brush.anchor, end)];
  renderBrush(app);
}

function finishBrush(app, event) {
  if (app.brush.anchor === null) return;
  const selection = model.brushSelect(app.brush.anchor, brushTime(app, event), model.brushDomain(Date.now()));
  app.brush.anchor = null;
  app.brush.preview = null;
  if (selection) commit(app, model.setCustom(app.state, selection.map(Math.round)));
  else renderBrush(app);
}

const ARROWS = { ArrowLeft: -1, ArrowRight: 1 };

function shiftBrush(app, event) {
  const direction = ARROWS[event.key];
  if (!direction) return;
  event.preventDefault();
  const domain = model.brushDomain(Date.now());
  commit(app, model.setCustom(app.state, model.brushShift(model.timeWindow(app.state, domain.to), direction, domain)));
}

function renderChrome(app) {
  renderNav(app);
  renderFilters(app);
  renderBrush(app);
  renderSummary(app);
}

function writeUrl(app, push) {
  const url = `${app.win.location.pathname}${model.encode(app.state)}`;
  if (url === `${app.win.location.pathname}${app.win.location.search}`) return;
  app.win.history[push ? 'pushState' : 'replaceState'](null, '', url);
}

function commit(app, next, { push = false } = {}) {
  if (next === app.state) return;
  const viewChanged = next.view !== app.state.view;
  app.state = next;
  writeUrl(app, push);
  renderChrome(app);
  loadView(app, viewChanged);
}

function crossFilter(app, pairs) {
  app.dialogs.closeDrawer();
  commit(app, pairs.reduce((state, [key, value]) => model.setFilter(state, key, value), app.state));
}

const placeholder = title =>
  `<div class="page-heading"><div><h1>${esc(title)}</h1><p>This view is not built yet.</p></div></div>`;

function paintView(app, animate = false) {
  const view = viewModule(app);
  const root = $(app.doc, '#view');
  root.classList.remove('animate');
  root.innerHTML = view.render ? view.render(app.view.data, contextOf(app)) : placeholder(viewTitle(app.state.view));
  if (animate) root.classList.add('animate');
  app.view.ready = true;
  hideTip(app);
}

async function fetchView(app, view, signal) {
  return view.load ? view.load(contextOf(app), signal) : undefined;
}

async function loadView(app, animate = false) {
  app.view.controller?.abort();
  const controller = new AbortController();
  const view = viewModule(app);
  app.view = { controller, data: undefined, ready: false };
  $(app.doc, '#view').setAttribute('aria-busy', 'true');
  try {
    app.view.data = await fetchView(app, view, controller.signal);
    if (!controller.signal.aborted) paintView(app, animate);
  } catch (error) {
    if (!isAbort(error) && !controller.signal.aborted) $(app.doc, '#view').innerHTML = placeholder(viewTitle(app.state.view)) + errorNote(error);
  } finally {
    if (app.view.controller === controller) $(app.doc, '#view').removeAttribute('aria-busy');
  }
}

const drawerKey = route => `${route.type}:${route.id}`;

const drawerPlaceholder = route =>
  `<div class="drawer-head"><div><small class="drawer-eyebrow">${esc(DRAWER_TITLES[route.type])}</small><h2 id="drawer-title">${esc(route.id)}</h2></div><button data-close="drawer">Close</button></div><p class="note">This drawer is not built yet.</p>`;

function drawerHtml(app, route) {
  const drawer = DRAWERS[route.type];
  return drawer.render ? drawer.render(app.drawer.data, contextOf(app)) : drawerPlaceholder(route);
}

function paintDrawer(app) {
  const route = app.drawer.route;
  app.dialogs.showDrawer(drawerKey(route), drawerHtml(app, route), route.back);
}

async function fetchDrawer(app, route, signal) {
  const drawer = DRAWERS[route.type];
  return drawer.load ? drawer.load(route.id, contextOf(app), signal) : undefined;
}

async function openDrawer(app, route) {
  app.drawer.controller?.abort();
  const controller = new AbortController();
  app.drawer = { route, controller, data: undefined };
  try {
    app.drawer.data = await fetchDrawer(app, route, controller.signal);
    if (!controller.signal.aborted) paintDrawer(app);
  } catch (error) {
    if (!isAbort(error) && !controller.signal.aborted) app.dialogs.showDrawer(drawerKey(route), drawerPlaceholder(route) + errorNote(error), route.back);
  }
}

async function reload(app) {
  app.snapshot = await app.api.snapshot().catch(() => app.snapshot);
  renderChrome(app);
  await loadView(app);
}

async function refresh(app) {
  const button = $(app.doc, '#refresh');
  if (button.disabled) return;
  button.disabled = true;
  button.textContent = 'Refreshing…';
  try {
    await app.api.refresh();
    await Promise.all([reload(app), loadBrush(app)]);
  } catch (error) {
    app.dialogs.toast(`Refresh failed: ${error.message}`);
  } finally {
    button.disabled = false;
    button.textContent = 'Refresh';
  }
}

function onSnapshot(app, snapshot) {
  app.snapshot = snapshot;
  renderSummary(app);
  renderFilters(app);
  const view = viewModule(app);
  if (app.view.ready && view.live) view.live(contextOf(app), $(app.doc, '#view'));
}

function sortTable(app, element) {
  const id = element.dataset.sort;
  const index = Number(element.dataset.index);
  const current = app.sorts[id];
  app.sorts = { ...app.sorts, [id]: { index, direction: current?.index === index ? -current.direction : 1 } };
  if (element.closest('#drawer')) {
    paintDrawer(app);
    return;
  }
  paintView(app);
  app.doc.querySelector(`#view [data-sort="${CSS.escape(id)}"][data-index="${index}"]`)?.focus({ preventScroll: true });
}

function moduleActions(app, element) {
  const inDrawer = element.closest('#drawer') && app.drawer.route;
  return (inDrawer ? DRAWERS[app.drawer.route.type] : viewModule(app)).actions ?? {};
}

function runAction(app, element) {
  const action = moduleActions(app, element)[element.dataset.action];
  if (action) action(element, contextOf(app));
}

function filterFrom(app, element) {
  const weekday = element.dataset.weekday;
  const pairs = [[element.dataset.filter, element.dataset.value]];
  crossFilter(app, weekday === undefined ? pairs : [['weekday', weekday], ...pairs]);
}

const backFrom = (app, element) => element.closest('#drawer') && app.drawer.route?.type === 'teammate' ? app.drawer.route.id : undefined;

const COMMANDS = {
  refresh: app => refresh(app),
  theme: app => toggleTheme(app),
  help: app => app.dialogs.toggleHelp()
};

const HANDLERS = [
  ['action', runAction],
  ['command', (app, element) => COMMANDS[element.dataset.command]?.(app)],
  ['view', (app, element) => commit(app, model.setView(app.state, element.dataset.view), { push: true })],
  ['clear', (app, element) => commit(app, model.removeFilter(app.state, element.dataset.clear, element.dataset.value))],
  ['close', (app, element) => app.doc.getElementById(element.dataset.close)?.close()],
  ['sort', sortTable],
  ['teammateDrawer', (app, element) => openDrawer(app, { type: 'teammate', id: element.dataset.teammateDrawer })],
  ['session', (app, element) => openDrawer(app, { type: 'session', id: element.dataset.session, back: backFrom(app, element) })],
  ['filter', filterFrom]
];

const attributeName = key => `data-${key.replace(/[A-Z]/g, letter => `-${letter.toLowerCase()}`)}`;
const ACTION_SELECTOR = HANDLERS.map(([key]) => `[${attributeName(key)}]`).join(',');
const FIELD_ACTION = `form,${TYPING}`;
const isFieldAction = element => element.matches(FIELD_ACTION) && element.dataset.action !== undefined;

function dispatch(app, element) {
  const handler = HANDLERS.find(([key]) => Object.hasOwn(element.dataset, key));
  handler?.[1](app, element);
}

function onClick(app, event) {
  const element = event.target.closest(ACTION_SELECTOR);
  if (element && !isFieldAction(element)) dispatch(app, element);
}

const FILTER_FIELDS = new Set(['project', 'pool', 'teammate']);

function onFilterChange(app, target) {
  if (target.id === 'range') commit(app, model.setRange(app.state, target.value));
  else if (FILTER_FIELDS.has(target.id)) commit(app, model.setFilter(app.state, target.id, target.value));
}

function onChange(app, event) {
  if (event.target.closest('#filters')) onFilterChange(app, event.target);
}

function onInput(app, event) {
  const target = event.target;
  if (!target.closest('#filters') && target.dataset?.action !== undefined) runAction(app, target);
}

function onSubmit(app, event) {
  const form = event.target.closest('form[data-action]');
  if (!form) return;
  event.preventDefault();
  runAction(app, form);
}

const OPEN_DIALOG_IDS = { drawer: 'drawer', modal: 'modal', help: 'help' };
const openDialogName = app => OPEN_DIALOG_IDS[app.dialogs.openDialog()?.id] ?? null;
const isTyping = target => Boolean(target.closest?.(TYPING)) || target.isContentEditable === true;

const SHORTCUT_ACTIONS = {
  view: (app, result) => commit(app, model.setView(app.state, result.view), { push: true }),
  'focus-filters': app => $(app.doc, '#range')?.focus(),
  refresh: app => refresh(app),
  help: app => app.dialogs.toggleHelp(),
  close: () => undefined,
  'clear-newest': app => commit(app, model.clearNewest(app.state))
};

const PREVENT = new Set(['focus-filters', 'help']);

function activateMark(app, event) {
  const target = event.target;
  if (event.key !== 'Enter' || target.matches('button,a,input,select,textarea')) return false;
  if (!target.matches(ACTION_SELECTOR)) return false;
  event.preventDefault();
  dispatch(app, target);
  return true;
}

function onKey(app, event) {
  if (activateMark(app, event)) return;
  const context = { typing: isTyping(event.target), dialog: openDialogName(app), pending: app.pending };
  const result = model.shortcut(event, context);
  app.pending = result.pending;
  if (!result.action) return;
  if (PREVENT.has(result.action)) event.preventDefault();
  SHORTCUT_ACTIONS[result.action](app, result);
}

function tipBox(app, host) {
  const tip = app.doc.getElementById('tip') ?? app.doc.createElement('div');
  tip.id = 'tip';
  tip.setAttribute('role', 'tooltip');
  if (tip.parentElement !== host) host.append(tip);
  return tip;
}

function placeTip(app, element, point, label) {
  const tip = tipBox(app, element.closest('dialog') ?? app.doc.body);
  tip.textContent = label;
  const { innerWidth, innerHeight } = app.win;
  tip.style.left = `${Math.max(4, Math.min(point.x + 14, innerWidth - tip.offsetWidth - 12))}px`;
  tip.style.top = `${Math.max(4, Math.min(point.y + 14, innerHeight - tip.offsetHeight - 12))}px`;
}

function hideTip(app) {
  app.doc.getElementById('tip')?.remove();
}

function streamTip(element, clientX) {
  const chart = element.ownerSVGElement;
  const bounds = chart.getBoundingClientRect();
  const width = chart.viewBox.baseVal.width;
  const tips = JSON.parse(element.dataset.streamTips);
  const index = Math.floor(((clientX - bounds.left) / bounds.width * width - 12) / (width - 24) * tips.length);
  return tips[Math.max(0, Math.min(index, tips.length - 1))];
}

const tipText = (element, clientX) => element.dataset.streamTips ? streamTip(element, clientX) : element.dataset.tip;

function onPointer(app, event) {
  const element = event.target.closest?.('[data-tip]');
  if (element) placeTip(app, element, { x: event.clientX, y: event.clientY }, tipText(element, event.clientX));
  else hideTip(app);
}

function onFocusTip(app, event) {
  const element = event.target.closest?.('[data-tip]');
  if (!element || element.dataset.streamTips) return;
  const rect = element.getBoundingClientRect();
  placeTip(app, element, { x: rect.left, y: rect.bottom }, element.dataset.tip);
}

function onPopState(app) {
  const next = model.decode(app.win.location.search);
  const viewChanged = next.view !== app.state.view;
  app.state = next;
  renderChrome(app);
  loadView(app, viewChanged);
}

function listen(app) {
  const { doc, win } = app;
  doc.addEventListener('click', event => onClick(app, event));
  doc.addEventListener('change', event => onChange(app, event));
  doc.addEventListener('input', event => onInput(app, event));
  doc.addEventListener('submit', event => onSubmit(app, event));
  doc.addEventListener('keydown', event => onKey(app, event));
  doc.addEventListener('pointermove', event => onPointer(app, event));
  doc.addEventListener('focusin', event => onFocusTip(app, event));
  doc.addEventListener('focusout', () => hideTip(app));
  win.addEventListener('popstate', () => onPopState(app));
  const brush = $(doc, '#brush');
  brush.addEventListener('pointerdown', event => beginBrush(app, event));
  brush.addEventListener('pointermove', event => moveBrush(app, event));
  brush.addEventListener('pointerup', event => finishBrush(app, event));
  brush.addEventListener('pointercancel', event => finishBrush(app, event));
  brush.addEventListener('keydown', event => shiftBrush(app, event));
}

const browserTimers = win => ({ set: (run, delay) => win.setTimeout(run, delay), clear: id => win.clearTimeout(id) });

function connect(app) {
  return connectStream({
    EventSource: app.win.EventSource,
    timers: browserTimers(app.win),
    onStatus: status => renderStatus(app, status),
    onSnapshot: snapshot => onSnapshot(app, snapshot)
  });
}

function createApp(doc, win) {
  return {
    doc,
    win,
    api: createApi({ fetch: win.fetch.bind(win), token: metaContent(doc, 'horch-token') }),
    dialogs: createDialogs(doc),
    state: model.decode(win.location.search),
    snapshot: null,
    sorts: {},
    pending: false,
    filtersMarkup: '',
    brush: { series: null, anchor: null, preview: null },
    view: { controller: null, data: undefined, ready: false },
    drawer: { route: null, controller: null, data: undefined }
  };
}

async function start(doc, win) {
  const app = createApp(doc, win);
  applyTheme(doc, readTheme(win));
  $(doc, '#server-url').textContent = metaContent(doc, 'horch-url') || win.location.origin;
  listen(app);
  app.snapshot = await app.api.snapshot().catch(() => null);
  renderChrome(app);
  loadView(app, true);
  loadBrush(app);
  connect(app);
}

start(document, window);
