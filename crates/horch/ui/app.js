import { createApi, connectStream } from './api.js';
import { brushContour, crowdedIndexes, minChartWidth, textScale } from './charts.js';
import { Dialogs } from './dialogs.js';
import { clock, esc, loadFailed, loadingFrame, portLabel, projectNames, shortDate } from './format.js';
import * as model from './state.js';
import overview, { fleetCount } from './views/overview.js';
import journal from './views/journal.js';
import agents from './views/agents.js';
import runs from './views/runs.js';
import pools from './views/pools.js';
import teammates from './views/teammates.js';
import sessions from './views/sessions.js';
import explore from './views/explore.js';
import system from './views/system.js';
import skillGraph from './views/skill-graph.js';
import workflows, { requestWorkflow } from './views/workflows.js';
import sessionDrawer from './drawers/session.js';
import teammateDrawer from './drawers/teammate.js';

const VIEW_MODULES = { overview, journal, agents, runs, pools, teammates, sessions, explore, system, 'skill-graph': skillGraph, workflows };
const DRAWERS = { session: sessionDrawer, teammate: teammateDrawer };
const DRAWER_TITLES = { session: 'Session detail', teammate: 'Teammate' };
const THEME_KEY = 'horch.telemetry.theme';
const STATUS_TEXT = { live: 'collector live', reconnecting: 'reconnecting…', disconnected: 'disconnected' };
const WEEKDAYS = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];
const FILTER_SELECTS = [['project', 'Project', 'All projects'], ['pool', 'Pool', 'All pools'], ['teammate', 'Teammate', 'All teammates']];
const OPTION_LISTS = { project: 'projects', pool: 'pools', teammate: 'teammates' };
const UNTIMED_VIEWS = new Set(['runs', 'workflows']);
const TYPING = 'input,select,textarea,[contenteditable="true"]';
const NATIVE = 'button,a,input,select,textarea,summary';
const WAITING = 'Waiting for the collector';
const KEY_HASH = '#key=';
const LINK_REFUSED = "This page only reads now, because its link was used before or is too old. Run 'horch telemetry open' to open it for writing.";

const $ = (doc, selector) => doc.querySelector(selector);
const metaContent = (doc, name) => doc.querySelector(`meta[name="${name}"]`)?.content ?? '';
const viewModule = app => VIEW_MODULES[app.state.view];
const viewTitle = id => model.VIEWS.find(([name]) => name === id)?.[1] ?? id;
const errorText = error => error.message || String(error);
const orElse = value => () => value;
const settle = promise => promise.then(data => ({ data }), error => ({ error }));

const readTheme = win => win.localStorage.getItem(THEME_KEY) === 'light' ? 'light' : 'dark';
const otherTheme = theme => theme === 'dark' ? 'Light' : 'Dark';

function applyTheme(doc, theme) {
  const button = $(doc, '#theme');
  doc.documentElement.dataset.theme = theme;
  button.textContent = otherTheme(theme);
  button.setAttribute('aria-label', `Switch to ${otherTheme(theme).toLowerCase()} theme`);
}

function toggleTheme(app) {
  const theme = app.doc.documentElement.dataset.theme === 'dark' ? 'light' : 'dark';
  applyTheme(app.doc, theme);
  app.win.localStorage.setItem(THEME_KEY, theme);
}

const ctxSetFilter = (app, key, value) => crossFilter(app, [[key, value]]);
const ctxSession = (app, id, back) => openDrawer(app, { type: 'session', id, back });
const ctxTeammate = (app, name) => openDrawer(app, { type: 'teammate', id: name });
const ctxDialog = (app, html) => app.dialogs.openModal(html);
const ctxToast = (app, message, options) => app.dialogs.toast(message, options);
const withSettings = (state, pairs) => pairs.reduce((s, [k, v]) => model.setSetting(s, k, v), state);
const ctxSettings = (app, pairs) => commit(app, withSettings(app.state, pairs));

function travel(app, next) {
  app.dialogs.closeDrawer();
  app.focusHeading = true;
  commit(app, next, { push: true });
}

const ctxNavigate = (app, pairs) => travel(app, withSettings(app.state, pairs));
const ctxNavigateToRun = (app, params) => travel(app, model.openRun(app.state, params));
const ctxOpenRunCost = (app, params) => travel(app, model.openRunCost(app.state, params));
const teammatePage = name => [['mode', 'teammate'], ['teammate', name]];
const ctxOpenTeammatePage = (app, name) => travel(app, withSettings(model.setView(app.state, 'skill-graph'), teammatePage(name)));

const skillPage = id => [['mode', 'skill'], ['skill', id]];
const ctxOpenSkill = (app, id) => commit(app, withSettings(model.setView(app.state, 'skill-graph'), skillPage(id)), { push: true });

function ctxOpenWorkflow(app, request) {
  app.dialogs.closeDrawer();
  requestWorkflow(request);
  commit(app, model.setView(app.state, 'workflows'), { push: true });
}

const ctxSetRuns = (app, patch, options) => commit(app, model.setRuns(app.state, patch), options);
const ctxPushDive = (app, entry) => travel(app, model.pushDive(app.state, entry));
const ctxPopDive = app => travel(app, model.popDive(app.state));
const ctxCopy = (app, text) => app.win.navigator.clipboard.writeText(text);

const plainText = text => new Blob([text], { type: 'text/plain' });
async function ctxCopyLater(app, text) {
  const { navigator, ClipboardItem } = app.win;
  await navigator.clipboard.write([new ClipboardItem({ 'text/plain': text.then(plainText) })]);
}

const FILE_LIFE_MS = 60000;
function ctxDownload(app, { name, text }) {
  const href = URL.createObjectURL(new Blob([text], { type: 'application/json' }));
  Object.assign(app.doc.createElement('a'), { href, download: name }).click();
  app.win.setTimeout(URL.revokeObjectURL, FILE_LIFE_MS, href);
}

function ctxShowWorkflow(app, id, { push = false } = {}) {
  const next = model.setWorkflow(app.state, id);
  if (next === app.state) return;
  const isNewEntry = push && app.state.workflow !== '';
  app.state = next;
  writeUrl(app, isNewEntry);
}

const messageActions = app => ({ openDialog: ctxDialog.bind(null, app), toast: ctxToast.bind(null, app) });
const linkActions = app => ({
  showWorkflow: ctxShowWorkflow.bind(null, app), copyLater: ctxCopyLater.bind(null, app), download: ctxDownload.bind(null, app),
  openSkill: ctxOpenSkill.bind(null, app), openTeammatePage: ctxOpenTeammatePage.bind(null, app), openWorkflow: ctxOpenWorkflow.bind(null, app)
});
const runActions = app => ({
  navigateToRun: ctxNavigateToRun.bind(null, app),
  openRunCost: ctxOpenRunCost.bind(null, app),
  setRuns: ctxSetRuns.bind(null, app),
  pushDive: ctxPushDive.bind(null, app),
  popDive: ctxPopDive.bind(null, app),
  copy: ctxCopy.bind(null, app)
});

function contextActions(app) {
  return {
    ...runActions(app),
    setFilter: ctxSetFilter.bind(null, app),
    setSettings: ctxSettings.bind(null, app),
    navigate: ctxNavigate.bind(null, app),
    openSession: ctxSession.bind(null, app),
    openTeammate: ctxTeammate.bind(null, app),
    ...linkActions(app),
    ...messageActions(app),
    refresh: reload.bind(null, app)
  };
}

function contextOf(app) {
  return {
    api: app.api,
    storage: app.win.localStorage,
    state: { ...app.state, sorts: app.sorts, expanded: app.expanded },
    snapshot: app.snapshot,
    ...contextActions(app)
  };
}

const navButton = current => ([id, title]) => `<button data-view="${id}" aria-pressed="${id === current}">${title}</button>`;

const centerOffset = (nav, button) => button.offsetLeft - nav.offsetLeft - (nav.clientWidth - button.offsetWidth) / 2;

const activeButton = nav => nav.querySelector?.('[aria-pressed="true"]');

function scrollToButton(nav, button) {
  nav.scrollLeft = centerOffset(nav, button);
}

const revealActive = nav => activeButton(nav) && scrollToButton(nav, activeButton(nav));

function renderNav(app) {
  const nav = $(app.doc, '#nav');
  nav.innerHTML = model.VIEWS.map(navButton(app.state.view)).join('');
  revealActive(nav);
}

const liveCount = body => body.snapshot?.live?.length ?? 0;
const summaryText = body => `${fleetCount(body.snapshot)} fleets · ${liveCount(body)} live panes · ${clock(Date.now())}Z`;
const summaryLabel = snapshot => snapshot ? summaryText(snapshot) : WAITING;
const updateSummary = (node, text) => node.textContent === text || (node.textContent = text);
const renderSummary = app => updateSummary($(app.doc, '#summary'), summaryLabel(app.snapshot));

function renderStatus(app, status) {
  const pill = $(app.doc, '#status');
  pill.className = `live meta ${status}`;
  pill.textContent = STATUS_TEXT[status];
}

const optionTag = selected => ([value, label]) => `<option value="${esc(value)}"${value === selected ? ' selected' : ''}>${esc(label)}</option>`;
const selectTag = (id, label, options, selected) =>
  `<label>${esc(label)}<select id="${id}">${options.map(optionTag(selected)).join('')}</select></label>`;

const rangeOptions = state => state.custom ? [...model.RANGES, ['custom', 'Brush selection']] : model.RANGES;
const rangeSelect = state => selectTag('range', 'Time', rangeOptions(state), state.custom ? 'custom' : state.range);

const firstValue = (filters, key) => filters.find(([name]) => name === key)?.[1] ?? '';
const optionValues = (app, key) => app.snapshot?.filter_options?.[OPTION_LISTS[key]] ?? [];
const withSelected = (values, selected) => selected && !values.includes(selected) ? [...values, selected] : values;
const projectLabel = names => value => [value, names.get(value) ?? value];
const plainLabel = value => [value, value];
const labelOf = (key, app) => key === 'project' ? projectLabel(projectNames(optionValues(app, 'project'))) : plainLabel;
const selectOptions = (app, key, all, selected) => [['', all], ...withSelected(optionValues(app, key), selected).map(labelOf(key, app))];

function filterSelect(app, [key, label, all]) {
  const selected = firstValue(app.state.filters, key);
  return selectTag(key, label, selectOptions(app, key, all, selected), selected);
}

const filterSelectFor = app => field => filterSelect(app, field);
const hourText = value => `${String(value).padStart(2, '0')}:00 UTC`;
const keepText = value => value;

const CHIP_TEXT = {
  hour: hourText,
  weekday: value => WEEKDAYS[Number(value)] ?? value,
  project: (value, app) => projectNames(optionValues(app, 'project')).get(value) ?? value
};

const chipText = (app, key, value) => (CHIP_TEXT[key] ?? keepText)(value, app);

const filterChip = app => ([key, value]) =>
  `<button class="chip" data-clear="${esc(key)}" data-value="${esc(value)}" aria-label="Remove filter ${esc(key)} ${esc(value)}">${esc(key)}: ${esc(chipText(app, key, value))} ×</button>`;

const customChip = ([from, to]) =>
  `<button class="chip" data-clear="time" aria-label="Remove the brush selection">Brush ${esc(shortDate(from))} – ${esc(shortDate(to - 1))} ×</button>`;
const brushChip = state => state.custom ? customChip(state.custom) : '';

function filtersMarkup(app) {
  const selects = [rangeSelect(app.state), ...FILTER_SELECTS.map(filterSelectFor(app))].join('');
  return `${selects}<div class="chips">${brushChip(app.state)}${app.state.filters.map(filterChip(app)).join('')}</div>`;
}

const focusedId = (box, doc) => box.contains(doc.activeElement) ? doc.activeElement.id : '';

function writeFilters(app, markup) {
  const box = $(app.doc, '#filters');
  const focused = focusedId(box, app.doc);
  app.filtersMarkup = markup;
  box.innerHTML = markup;
  if (focused) app.doc.getElementById(focused)?.focus();
}

const rewriteChanged = (app, markup) => markup === app.filtersMarkup || writeFilters(app, markup);
const renderFilters = app => rewriteChanged(app, filtersMarkup(app));

const brushNow = () => model.brushDomain(Date.now());
const brushView = app => ({ ...brushNow(), selection: app.brush.preview ?? model.timeWindow(app.state, Date.now()) });
const brushDates = domain => [shortDate(domain.from), `${shortDate(domain.selection[0])} – ${shortDate(Math.max(domain.selection[0], domain.selection[1] - 1))}`, shortDate(domain.to)];
const dateSpan = text => `<span>${esc(text)}</span>`;
const EMPTY_SERIES = { buckets: [], series: [] };

function renderBrush(app) {
  const domain = brushView(app);
  $(app.doc, '#brush').innerHTML = brushContour(app.brush.series ?? EMPTY_SERIES, domain);
  $(app.doc, '#brush-dates').innerHTML = brushDates(domain).map(dateSpan).join('');
}

const brushParams = domain => ({ metric: 'cost', bucket: '1d', from: model.iso(domain.from), to: model.iso(domain.to) });

async function loadBrush(app) {
  app.brush.series = await app.api.series(brushParams(brushNow())).catch(orElse(null));
  renderBrush(app);
}

const clampRatio = value => Math.max(0, Math.min(1, value));

function brushTime(app, event) {
  const bounds = $(app.doc, '#brush').getBoundingClientRect();
  const domain = brushNow();
  return domain.from + clampRatio((event.clientX - bounds.left) / bounds.width) * (domain.to - domain.from);
}

function anchorBrush(app, event) {
  app.brush.anchor = brushTime(app, event);
  event.currentTarget.setPointerCapture(event.pointerId);
}

const beginBrush = (app, event) => event.button === 0 && anchorBrush(app, event);

function previewBrush(app, event) {
  const end = brushTime(app, event);
  app.brush.preview = [Math.min(app.brush.anchor, end), Math.max(app.brush.anchor, end)];
  renderBrush(app);
}

const moveBrush = (app, event) => app.brush.anchor === null || previewBrush(app, event);
const applySelection = (app, selection) => selection ? commit(app, model.setCustom(app.state, selection.map(Math.round))) : renderBrush(app);

function endBrush(app, event) {
  const selection = model.brushSelect(app.brush.anchor, brushTime(app, event), brushNow());
  app.brush.anchor = null;
  app.brush.preview = null;
  applySelection(app, selection);
}

const finishBrush = (app, event) => app.brush.anchor === null || endBrush(app, event);
const ARROWS = { ArrowLeft: -1, ArrowRight: 1 };
const shifted = (app, direction) => model.brushShift(model.timeWindow(app.state, Date.now()), direction, brushNow());

function moveWindow(app, event, direction) {
  event.preventDefault();
  commit(app, model.setCustom(app.state, shifted(app, direction)));
}

const shiftBrush = (app, event) => ARROWS[event.key] && moveWindow(app, event, ARROWS[event.key]);

function showTimeBars(app) {
  const hidden = UNTIMED_VIEWS.has(app.state.view);
  $(app.doc, '#brush-wrap').hidden = hidden;
  $(app.doc, '#filters').hidden = hidden;
}

const alternateOf = state => state.workflow ? `/api/workflows/${encodeURIComponent(state.workflow)}` : '/api/snapshot';
function renderAlternate(app) {
  $(app.doc, '#alternate').href = alternateOf(app.state);
}

function renderChrome(app) {
  renderAlternate(app);
  showTimeBars(app);
  renderNav(app);
  renderFilters(app);
  renderBrush(app);
  renderSummary(app);
}

function writeUrl(app, push) {
  const url = `${app.win.location.pathname}${model.encode(app.state)}`;
  app.win.history[push ? 'pushState' : 'replaceState'](null, '', url);
  renderAlternate(app);
}

function apply(app, next, push) {
  const viewChanged = next.view !== app.state.view;
  app.state = next;
  writeUrl(app, push);
  renderChrome(app);
  loadView(app, viewChanged);
}

const isElsewhere = (next, now) => next.view !== now.view || next.workflow !== now.workflow;
const holdsUnsaved = (app, next) => isElsewhere(next, app.state) && Boolean(viewModule(app).unsaved?.());
const askToLeave = (app, next, push) => viewModule(app).askToLeave(contextOf(app), () => apply(app, next, push));
const leaveOrAsk = (app, next, push) => holdsUnsaved(app, next) ? askToLeave(app, next, push) : apply(app, next, push);
const commit = (app, next, { push = false } = {}) => next === app.state || leaveOrAsk(app, next, push);
const applyPair = (state, [key, value]) => model.setFilter(state, key, value);

const filterTarget = state => state.view === 'runs' ? model.setView(state, 'overview') : state;

function crossFilter(app, pairs) {
  app.dialogs.closeDrawer();
  commit(app, pairs.reduce(applyPair, filterTarget(app.state)), { push: app.state.view === 'runs' });
}

const headOf = app => ({ title: viewModule(app).title ?? viewTitle(app.state.view), intro: viewModule(app).intro ?? '' });
const viewHtml = (app, view) => view.render(app.view.data, contextOf(app));

const headingSelectors = app => [...(viewModule(app).headings ?? []), 'h1'];
const headingOf = (app, root) => headingSelectors(app).map(selector => root.querySelector(selector)).find(Boolean);

function focusHeading(app, root) {
  const heading = headingOf(app, root);
  app.focusHeading = false;
  heading.tabIndex = -1;
  heading.focus({ preventScroll: true });
}

const focusedIdIn = (app, root) => root.contains(app.doc.activeElement) ? app.doc.activeElement.id : '';
const refocusId = (app, id) => id && app.doc.getElementById(id)?.focus({ preventScroll: true });

function paintView(app, animate = false) {
  const root = $(app.doc, '#view');
  const focused = focusedIdIn(app, root);
  root.classList.remove('animate');
  root.innerHTML = viewHtml(app, viewModule(app));
  root.classList.toggle('animate', animate);
  app.view.ready = true;
  hideTip(app);
  if (app.focusHeading) focusHeading(app, root);
  else refocusId(app, focused);
}

function paintViewError(app, error) {
  $(app.doc, '#view').innerHTML = loadFailed(headOf(app), errorText(error), 'retry-view');
}

const setBusy = (app, busy) => busy ? $(app.doc, '#view').setAttribute('aria-busy', 'true') : $(app.doc, '#view').removeAttribute('aria-busy');
const fetchView = async (app, view, signal) => view.load ? view.load(contextOf(app), signal) : undefined;

const needsFrame = (root, fresh) => fresh || !root.childElementCount;

function paintFrame(app, root) {
  root.innerHTML = loadingFrame(headOf(app));
}

const showLoading = (app, fresh) => needsFrame($(app.doc, '#view'), fresh) && paintFrame(app, $(app.doc, '#view'));

function restartView(app, fresh) {
  app.view.controller?.abort();
  const controller = new AbortController();
  app.view = { controller, data: undefined, ready: false };
  setBusy(app, true);
  showLoading(app, fresh);
  return controller;
}

const paintOutcome = (app, outcome, animate) => outcome.error ? paintViewError(app, outcome.error) : paintView(app, animate);

function showOutcome(app, outcome, animate) {
  setBusy(app, false);
  app.view.data = outcome.data;
  paintOutcome(app, outcome, animate);
}

const showCurrentView = (app, controller, outcome, animate) => app.view.controller === controller && showOutcome(app, outcome, animate);

async function loadView(app, animate = false) {
  const controller = restartView(app, animate);
  const outcome = await settle(fetchView(app, viewModule(app), controller.signal));
  showCurrentView(app, controller, outcome, animate);
}

const drawerKey = route => `${route.type}:${route.id}`;

const drawerHead = route =>
  `<div class="drawer-head"><div><small class="drawer-eyebrow">${esc(DRAWER_TITLES[route.type])}</small><h2 id="drawer-title">${esc(route.id)}</h2></div><button data-close="drawer">Close</button></div>`;
const drawerFailed = (route, error) =>
  `${drawerHead(route)}<div class="load-state"><p class="form-error" role="alert">Could not load ${esc(route.id)}: ${esc(errorText(error))}</p><button data-command="retry-drawer">Retry</button></div>`;

const drawerHtml = (app, drawer) => drawer.render(app.drawer.data, contextOf(app));
const showDrawer = (app, route, html) => app.dialogs.showDrawer(drawerKey(route), html, route.back);
const paintDrawer = app => showDrawer(app, app.drawer.route, drawerHtml(app, DRAWERS[app.drawer.route.type]));
const paintDrawerError = (app, error) => showDrawer(app, app.drawer.route, drawerFailed(app.drawer.route, error));
const fetchDrawer = async (app, drawer, route, signal) => drawer.load ? drawer.load(route.id, contextOf(app), signal) : undefined;

function restartDrawer(app, route) {
  app.drawer.controller?.abort();
  const controller = new AbortController();
  app.drawer = { route, controller, data: undefined };
  return controller;
}

const paintDrawerOutcome = (app, outcome) => outcome.error ? paintDrawerError(app, outcome.error) : paintDrawer(app);

function showDrawerOutcome(app, outcome) {
  app.drawer.data = outcome.data;
  paintDrawerOutcome(app, outcome);
}

const showCurrentDrawer = (app, controller, outcome) => app.drawer.controller === controller && showDrawerOutcome(app, outcome);

async function openDrawer(app, route) {
  const controller = restartDrawer(app, route);
  const outcome = await settle(fetchDrawer(app, DRAWERS[route.type], route, controller.signal));
  showCurrentDrawer(app, controller, outcome);
}

async function reload(app) {
  app.snapshot = await app.api.snapshot().catch(orElse(app.snapshot));
  renderChrome(app);
  await loadView(app);
}

function setRefreshing(app, busy) {
  const button = $(app.doc, '#refresh');
  button.disabled = busy;
  button.textContent = busy ? 'Refreshing…' : 'Refresh';
}

const reloadAll = app => () => Promise.all([reload(app), loadBrush(app)]);
const refreshFailed = app => error => app.dialogs.toast(`Refresh failed: ${error.message}`);

async function runRefresh(app) {
  setRefreshing(app, true);
  await app.api.refresh().then(reloadAll(app), refreshFailed(app));
  setRefreshing(app, false);
}

const refresh = app => $(app.doc, '#refresh').disabled || runRefresh(app);

const rosterKey = body => JSON.stringify(body?.filter_options?.teammates ?? []);
const liveView = app => viewModule(app).live?.(contextOf(app), $(app.doc, '#view'));
const updateView = (app, rosterMoved) => rosterMoved ? paintView(app) : liveView(app);

function onSnapshot(app, body) {
  const rosterMoved = rosterKey(app.snapshot) !== rosterKey(body);
  app.snapshot = body;
  renderSummary(app);
  renderFilters(app);
  if (app.view.ready) updateView(app, rosterMoved);
}

const nextSort = (current, index) => ({ index, direction: current?.index === index ? -current.direction : 1 });
const sortSelector = (id, index) => `#view [data-sort="${CSS.escape(id)}"][data-index="${index}"]`;

function repaintView(app, id, index) {
  paintView(app);
  app.doc.querySelector(sortSelector(id, index))?.focus({ preventScroll: true });
}

function sortTable(app, element) {
  const id = element.dataset.sort;
  const index = Number(element.dataset.index);
  app.sorts = { ...app.sorts, [id]: nextSort(app.sorts[id], index) };
  repaintSorted(app, element, id, index);
}

const repaintSorted = (app, element, id, index) => element.closest('#drawer') ? paintDrawer(app) : repaintView(app, id, index);

function expandTable(app, element) {
  app.expanded = [...app.expanded, element.dataset.expand];
  paintView(app);
}

const inDrawer = (app, element) => Boolean(element.closest('#drawer') && app.drawer.route);
const actionOwner = (app, element) => inDrawer(app, element) ? DRAWERS[app.drawer.route.type] : viewModule(app);
const runAction = (app, element) => actionOwner(app, element).actions?.[element.dataset.action]?.(element, contextOf(app));
const weekdayPair = element => element.dataset.weekday === undefined ? [] : [['weekday', element.dataset.weekday]];
const filterFrom = (app, element) => crossFilter(app, [...weekdayPair(element), [element.dataset.filter, element.dataset.value]]);
const backFrom = (app, element) => inDrawer(app, element) && app.drawer.route.type === 'teammate' ? app.drawer.route.id : undefined;

const COMMANDS = {
  refresh,
  theme: toggleTheme,
  help: app => app.dialogs.toggleHelp(),
  'retry-view': app => loadView(app),
  'retry-drawer': app => openDrawer(app, app.drawer.route)
};

const HANDLERS = [
  ['action', runAction],
  ['command', (app, element) => COMMANDS[element.dataset.command]?.(app)],
  ['view', (app, element) => commit(app, model.setView(app.state, element.dataset.view), { push: true })],
  ['clear', (app, element) => commit(app, model.removeFilter(app.state, element.dataset.clear, element.dataset.value))],
  ['close', (app, element) => app.doc.getElementById(element.dataset.close)?.close()],
  ['sort', sortTable],
  ['expand', expandTable],
  ['teammateDrawer', (app, element) => openDrawer(app, { type: 'teammate', id: element.dataset.teammateDrawer })],
  ['session', (app, element) => openDrawer(app, { type: 'session', id: element.dataset.session, back: backFrom(app, element) })],
  ['filter', filterFrom]
];

const attributeName = key => `data-${key.replace(/[A-Z]/g, letter => `-${letter.toLowerCase()}`)}`;
const ACTION_SELECTOR = HANDLERS.map(([key]) => `[${attributeName(key)}]`).join(',');
const FIELD_ACTION = `form,${TYPING}`;
const isFieldAction = element => element.matches(FIELD_ACTION) && element.dataset.action !== undefined;
const hasHandlerKey = element => ([key]) => Object.hasOwn(element.dataset, key);
const dispatch = (app, element) => HANDLERS.find(hasHandlerKey(element))?.[1](app, element);
const dispatchable = element => Boolean(element) && !isFieldAction(element);
const onClick = (app, event) => dispatchable(event.target.closest(ACTION_SELECTOR)) && dispatch(app, event.target.closest(ACTION_SELECTOR));

const keepState = state => state;
const FILTER_CHANGES = { range: model.setRange, project: (state, value) => model.setFilter(state, 'project', value), pool: (state, value) => model.setFilter(state, 'pool', value), teammate: (state, value) => model.setFilter(state, 'teammate', value) };
const onFilterChange = (app, target) => commit(app, (FILTER_CHANGES[target.id] ?? keepState)(app.state, target.value));
const onChange = (app, event) => event.target.closest('#filters') && onFilterChange(app, event.target);
const isViewField = target => !target.closest('#filters') && target.dataset?.action !== undefined;
const onInput = (app, event) => isViewField(event.target) && runAction(app, event.target);

function runForm(app, event, form) {
  event.preventDefault();
  runAction(app, form);
}

const submitForm = (app, event, form) => form && runForm(app, event, form);
const onSubmit = (app, event) => submitForm(app, event, event.target.closest('form[data-action]'));

const OPEN_DIALOG_NAMES = { drawer: 'drawer', modal: 'modal', help: 'help' };
const openDialogName = app => OPEN_DIALOG_NAMES[app.dialogs.openDialog()?.id] ?? null;
const isTyping = target => Boolean(target.closest?.(TYPING)) || target.isContentEditable === true;
const inDive = app => app.state.view === 'runs' && app.state.runs.dive.length > 0;
const keyContext = (app, event) => ({ typing: isTyping(event.target), dialog: openDialogName(app), pending: app.pending, dive: inDive(app) });

const SHORTCUT_ACTIONS = {
  view: (app, result) => commit(app, model.setView(app.state, result.view), { push: true }),
  'focus-filters': app => $(app.doc, '#range')?.focus(),
  refresh,
  help: app => app.dialogs.toggleHelp(),
  close: keepState,
  'clear-newest': app => commit(app, model.clearNewest(app.state)),
  'pop-dive': ctxPopDive
};

const PREVENT = new Set(['focus-filters', 'help']);
const preventFor = (event, action) => PREVENT.has(action) && event.preventDefault();

function performShortcut(app, event, result) {
  preventFor(event, result.action);
  SHORTCUT_ACTIONS[result.action](app, result);
}

function runShortcut(app, event) {
  const result = model.shortcut(event, keyContext(app, event));
  app.pending = result.pending;
  return result.action && performShortcut(app, event, result);
}

const isMarkKey = event => event.key === 'Enter' && !event.target.matches(NATIVE) && event.target.matches(ACTION_SELECTOR);

function activateMark(app, event) {
  event.preventDefault();
  dispatch(app, event.target);
}

const onKey = (app, event) => isMarkKey(event) ? activateMark(app, event) : runShortcut(app, event);

function tipBox(app, host) {
  const tip = app.doc.getElementById('tip') ?? Object.assign(app.doc.createElement('div'), { id: 'tip' });
  tip.setAttribute('role', 'tooltip');
  if (tip.parentElement !== host) host.append(tip);
  return tip;
}

const within = (value, size, limit) => `${Math.max(4, Math.min(value + 14, limit - size - 12))}px`;

function placeTip(app, element, point, label) {
  const tip = tipBox(app, element.closest('dialog') ?? app.doc.body);
  tip.textContent = label;
  tip.style.left = within(point.x, tip.offsetWidth, app.win.innerWidth);
  tip.style.top = within(point.y, tip.offsetHeight, app.win.innerHeight);
}

const hideTip = app => app.doc.getElementById('tip')?.remove();

function streamTip(element, clientX) {
  const chart = element.ownerSVGElement;
  const bounds = chart.getBoundingClientRect();
  const width = chart.viewBox.baseVal.width;
  const tips = JSON.parse(element.dataset.streamTips);
  const index = Math.floor(((clientX - bounds.left) / bounds.width * width - 12) / (width - 24) * tips.length);
  return tips[Math.max(0, Math.min(index, tips.length - 1))];
}

const tipText = (element, clientX) => element.dataset.streamTips ? streamTip(element, clientX) : element.dataset.tip;
const pointOf = event => ({ x: event.clientX, y: event.clientY });
const showTipAt = (app, element, event) => element ? placeTip(app, element, pointOf(event), tipText(element, event.clientX)) : hideTip(app);
const onPointer = (app, event) => showTipAt(app, event.target.closest?.('[data-tip]'), event);
const focusPoint = element => ({ x: element.getBoundingClientRect().left, y: element.getBoundingClientRect().bottom });
const focusTip = (app, element) => placeTip(app, element, focusPoint(element), element.dataset.tip);
const focusTipOf = (app, element) => element && focusTip(app, element);
const onFocusTip = (app, event) => focusTipOf(app, event.target.closest?.('[data-tip]'));

function takeKey(win) {
  const { hash, pathname, search } = win.location;
  const key = hash.startsWith(KEY_HASH) ? hash.slice(KEY_HASH.length) : '';
  if (key) win.history.replaceState(null, '', `${pathname}${search}`);
  return key;
}

const linkRefused = app => () => app.dialogs.toast(LINK_REFUSED);
const unlockWith = (app, key) => key && app.api.unlock(key).catch(linkRefused(app));
const unlockPage = app => unlockWith(app, takeKey(app.win));

function stayAndAsk(app, next) {
  writeUrl(app, true);
  askToLeave(app, next, true);
}

function onPopState(app) {
  const next = model.decode(app.win.location.search);
  return holdsUnsaved(app, next) ? stayAndAsk(app, next) : showPopped(app, next);
}

function showPopped(app, next) {
  const viewChanged = next.view !== app.state.view;
  app.state = next;
  renderChrome(app);
  loadView(app, viewChanged);
}

const EVENT_BINDINGS = [
  [app => app.doc, { click: onClick, change: onChange, input: onInput, submit: onSubmit, keydown: onKey, pointermove: onPointer, focusin: onFocusTip, focusout: hideTip }],
  [app => app.win, { popstate: onPopState, hashchange: unlockPage }],
  [app => $(app.doc, '#brush'), { pointerdown: beginBrush, pointermove: moveBrush, pointerup: finishBrush, pointercancel: finishBrush, keydown: shiftBrush }]
];
const bindEvent = (target, app) => ([type, handle]) => target.addEventListener(type, event => handle(app, event));
const bindAll = app => ([target, events]) => Object.entries(events).forEach(bindEvent(target(app), app));
const listen = app => EVENT_BINDINGS.forEach(bindAll(app));

const browserTimers = win => ({ set: (run, delay) => win.setTimeout(run, delay), clear: id => win.clearTimeout(id) });
const statusHandler = app => status => renderStatus(app, status);
const snapshotHandler = app => body => onSnapshot(app, body);
const streamOptions = app => ({ EventSource: app.win.EventSource, timers: browserTimers(app.win), onStatus: statusHandler(app), onSnapshot: snapshotHandler(app) });

function startLiveUpdates(app) {
  app.win.setInterval(renderSummary.bind(null, app), 1000);
  connectStream(streamOptions(app));
}

const services = (doc, win) => ({ api: createApi({ fetch: win.fetch.bind(win) }), dialogs: new Dialogs(doc) });
const freshState = win => ({ state: model.decode(win.location.search), snapshot: null, sorts: {}, expanded: [], pending: false, filtersMarkup: '', focusHeading: false });
const loaders = () => ({ brush: { series: null, anchor: null, preview: null }, view: { controller: null, data: undefined, ready: false }, drawer: { route: null, controller: null, data: undefined } });
const createApp = (doc, win) => ({ doc, win, ...services(doc, win), ...freshState(win), ...loaders() });

const viewWidth = chart => chart.viewBox?.baseVal?.width ?? 0;
const inScroller = chart => Boolean(chart.parentElement?.classList.contains('chart-scroll'));
const boxOf = node => node.getBoundingClientRect();
const byLeft = (a, b) => a.box.left - b.box.left;
const labelEntry = node => ({ node, box: boxOf(node) });
const rowKey = node => node.getAttribute('y');

const fitsBox = chart => Boolean(chart.parentElement?.classList.contains('fit'));
const minWidthOf = chart => inScroller(chart) && !fitsBox(chart) ? `${minChartWidth(viewWidth(chart))}px` : '';

function setMinWidth(chart) {
  chart.style.minWidth = minWidthOf(chart);
}

const entryBox = entry => entry.box;
const hideCrowded = sorted => i => sorted[i].node.classList.add('crowded');

function thinRow(entries) {
  const sorted = entries.sort(byLeft);
  crowdedIndexes(sorted.map(entryBox)).forEach(hideCrowded(sorted));
}

const addToRow = (rows, node) => rows.set(rowKey(node), [...(rows.get(rowKey(node)) ?? []), labelEntry(node)]);
const showLabel = node => node.classList.remove('crowded');
const labelRows = labels => [...labels.reduce(addToRow, new Map()).values()];

const chartLabels = chart => [...chart.querySelectorAll('text')];
const showLabels = chart => chartLabels(chart).forEach(showLabel);
const isFlat = node => !node.hasAttribute('transform');
const thinLabels = chart => labelRows(chartLabels(chart).filter(isFlat)).forEach(thinRow);

const MIN_SHARE = 0.5;
const insideShare = edge => node => Math.max(MIN_SHARE, Math.min(1, (boxOf(node).right - edge) / Math.max(1, boxOf(node).width)));
const fittingShare = chart => Math.min(1, ...[...chart.querySelectorAll('text[text-anchor="end"]')].map(insideShare(boxOf(chart).left)));
const setScale = (chart, scale) => chart.style.setProperty('--text-scale', String(scale));

function fitChart(chart) {
  setMinWidth(chart);
  showLabels(chart);
  const scale = textScale(viewWidth(chart), boxOf(chart).width);
  setScale(chart, scale);
  setScale(chart, scale * fittingShare(chart));
  thinLabels(chart);
}

const fitCharts = app => () => {
  app.fitQueued = false;
  app.doc.querySelectorAll('svg.chart[viewBox]').forEach(fitChart);
};

function scheduleFit(app) {
  app.fitQueued = true;
  app.win.requestAnimationFrame(fitCharts(app));
}

const queueFit = app => app.fitQueued || scheduleFit(app);
const fitLater = app => () => queueFit(app);
const TREE_CHANGES = { childList: true, subtree: true };

function watchCharts(app) {
  new app.win.MutationObserver(fitLater(app)).observe(app.doc.body, TREE_CHANGES);
  app.win.addEventListener('resize', fitLater(app));
}

function showServer(node, url) {
  node.textContent = portLabel(url);
  node.dataset.tip = `Collector at ${url}`;
  node.setAttribute('aria-label', `Collector at ${url}`);
}

function openShell(doc, win) {
  const app = createApp(doc, win);
  applyTheme(doc, readTheme(win));
  showServer($(doc, '#server-url'), metaContent(doc, 'horch-url') || win.location.origin);
  listen(app);
  watchCharts(app);
  return app;
}

async function start(doc, win) {
  const key = takeKey(win);
  const app = openShell(doc, win);
  await unlockWith(app, key);
  app.snapshot = await app.api.snapshot().catch(orElse(null));
  renderChrome(app);
  loadView(app, true);
  loadBrush(app);
  startLiveUpdates(app);
}

start(document, window);
