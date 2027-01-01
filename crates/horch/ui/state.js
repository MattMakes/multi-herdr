const MINUTE = 60000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;
const BRUSH_DAYS = 35;
const MIN_SELECTION = 15 * MINUTE;

export const VIEWS = [
  ['overview', 'Overview', 'o'],
  ['journal', 'Journal', 'j'],
  ['agents', 'Agents', 'a'],
  ['runs', 'Runs', 'r'],
  ['pools', 'Pools', 'p'],
  ['teammates', 'Teammates', 't'],
  ['sessions', 'Sessions', 's'],
  ['explore', 'Explore', 'e'],
  ['system', 'System', 'y', 'S'],
  ['skill-graph', 'Skill Graph', 'k'],
  ['workflows', 'Workflows', 'w']
];
const VIEW_IDS = new Set(VIEWS.map(([id]) => id));

export const RANGES = [['5h', '5h'], ['today', 'Today'], ['7d', '7d'], ['30d', '30d']];
const RANGE_IDS = new Set(RANGES.map(([id]) => id));

const TIME_KEYS = ['date', 'hour', 'weekday'];
export const EVENT_KEYS = new Set(['teammate', 'via', 'phase', 'agent', 'model', 'effort', 'project', 'plan', 'run', 'kind', 'pool', 'role', 'record', ...TIME_KEYS]);
export const INVOCATION_KEYS = new Set(['requested', 'ran_as', 'outcome', 'by', 'mode', 'project', 'run', 'task', 'pool', 'ran_pool', 'pool_state', 'teammate', 'agent', 'model', 'phase', 'role', 'record', ...TIME_KEYS]);
export const FILTER_KEYS = new Set([...EVENT_KEYS, ...INVOCATION_KEYS]);

const GRAPH_SETTINGS = { mode: 'teammate', teammate: '', skill: '', severity: '', gap: '', q: '' };
const SETTINGS = { stack: 'teammate', metric: 'cost', rows: 'teammate', cols: 'project', bucket: 'all', plot: 'table', ...GRAPH_SETTINGS };
const SETTING_KEYS = Object.keys(SETTINGS);
const SETTING_CHOICES = { mode: new Set(['teammate', 'skill', 'gaps']), severity: new Set(['high', 'medium', 'low']) };
const GRAPH_KEYS = new Set(Object.keys(GRAPH_SETTINGS));

const RUN_MODES = new Set(['checkin', 'triage', 'plan']);
const RUN_BOARDS = new Set(['verdict', 'map', 'workflow']);
const RUN_SCOPES = new Set(['run', 'project']);
const RUN_LANES = new Set(['worktree', 'resource']);
const DIVE_KINDS = new Set(['task', 'file', 'chain', 'group']);
const BOARD_KEY = 'horch.telemetry.runBoard.view';
const RUN_DEFAULTS = Object.freeze({ run: '', mode: '', board: '', scope: '', as_of: '', lanes: '', chain: false, unfold: [], dive: [] });

export const DEFAULTS = Object.freeze({ view: 'overview', range: '30d', custom: null, filters: [], ...SETTINGS, runs: RUN_DEFAULTS, workflow: '' });

const utcMidnight = now => Math.floor(now / DAY) * DAY;
const RANGE_STARTS = {
  '5h': now => now - 5 * HOUR,
  today: utcMidnight,
  '7d': now => utcMidnight(now) - 6 * DAY,
  '30d': now => utcMidnight(now) - 29 * DAY
};

export const rangeWindow = (range, now) => [RANGE_STARTS[range](now), now];
export const timeWindow = (value, now) => value.custom ?? rangeWindow(value.range, now);
export const iso = time => new Date(time).toISOString();

const pairKey = ([key, value]) => `${key}\u0000${value}`;
const distinctPairs = pairs => [...new Map(pairs.map(pair => [pairKey(pair), pair])).values()];
const isFilterPair = ([key, value]) => FILTER_KEYS.has(key) && value !== '';

function splitPair(text) {
  const at = text.indexOf(':');
  return at < 0 ? null : [text.slice(0, at), text.slice(at + 1)];
}

const readFilters = params => distinctPairs(params.getAll('filter').map(splitPair).filter(Boolean).filter(isFilterPair));
const parseTime = text => text === null ? Number.NaN : Date.parse(text);
const isRange = ([from, to]) => Number.isFinite(from) && Number.isFinite(to) && from < to;

function readCustom(params) {
  const custom = [parseTime(params.get('from')), parseTime(params.get('to'))];
  return isRange(custom) ? custom : null;
}

const pick = (value, allowed, fallback) => allowed.has(value) ? value : fallback;
const isChoice = (key, value) => SETTING_CHOICES[key]?.has(value) ?? true;
const validSetting = (key, value) => value && isChoice(key, value) ? value : SETTINGS[key];
const readSetting = (params, key) => validSetting(key, params.get(key));
const isForeignGraphKey = (key, view) => GRAPH_KEYS.has(key) && view !== 'skill-graph';
const settingIn = (params, view) => key => [key, isForeignGraphKey(key, view) ? SETTINGS[key] : readSetting(params, key)];
const readSettings = (params, view) => Object.fromEntries(SETTING_KEYS.map(settingIn(params, view)));

const isDive = entry => DIVE_KINDS.has(splitPair(entry)?.[0]) && Boolean(splitPair(entry)[1]);
const textIf = accepts => value => typeof value === 'string' && accepts(value) ? value : '';
const RUN_TEXT = {
  run: textIf(Boolean),
  mode: textIf(value => RUN_MODES.has(value)),
  board: textIf(value => RUN_BOARDS.has(value)),
  scope: textIf(value => RUN_SCOPES.has(value)),
  as_of: textIf(value => Number.isFinite(Date.parse(value))),
  lanes: textIf(value => RUN_LANES.has(value))
};
const RUN_TEXT_KEYS = Object.keys(RUN_TEXT);
const RUN_LISTS = { unfold: textIf(Boolean), dive: textIf(isDive) };

const cleanText = raw => Object.fromEntries(RUN_TEXT_KEYS.map(key => [key, RUN_TEXT[key](raw[key])]));
const cleanList = (raw, key) => (raw[key] ?? []).filter(RUN_LISTS[key]);
const cleanRuns = raw => ({ ...cleanText(raw), chain: raw.chain === true, unfold: cleanList(raw, 'unfold'), dive: cleanList(raw, 'dive') });

const runTextParams = params => Object.fromEntries(RUN_TEXT_KEYS.map(key => [key, params.get(key)]));
const runParams = params => ({ ...runTextParams(params), chain: params.get('chain') === '1', unfold: params.getAll('unfold'), dive: params.getAll('dive') });
const readRuns = (params, view) => view === 'runs' ? cleanRuns(runParams(params)) : RUN_DEFAULTS;

const readWorkflow = (params, view) => view === 'workflows' ? params.get('workflow') ?? '' : '';

export function decode(search) {
  const params = new URLSearchParams(search);
  const view = pick(params.get('view'), VIEW_IDS, DEFAULTS.view);
  return {
    view,
    range: pick(params.get('range'), RANGE_IDS, DEFAULTS.range),
    custom: readCustom(params),
    filters: readFilters(params),
    ...readSettings(params, view),
    runs: readRuns(params, view),
    workflow: readWorkflow(params, view)
  };
}

const timeEntries = value => value.custom ? [['from', iso(value.custom[0])], ['to', iso(value.custom[1])]] : [['range', value.range]];
const filterEntry = ([key, value]) => ['filter', `${key}:${value}`];
const isChanged = ([key, value]) => DEFAULTS[key] !== value;
const settingEntries = value => SETTING_KEYS.map(key => [key, value[key]]);
const runTextEntries = runs => RUN_TEXT_KEYS.filter(key => runs[key]).map(key => [key, runs[key]]);
const chainEntries = runs => runs.chain ? [['chain', '1']] : [];
const listEntries = (runs, key) => runs[key].map(item => [key, item]);
const allRunEntries = runs => [...runTextEntries(runs), ...chainEntries(runs), ...listEntries(runs, 'unfold'), ...listEntries(runs, 'dive')];
const runEntries = value => value.view === 'runs' ? allRunEntries(value.runs) : [];

export function encode(value) {
  const entries = [['view', value.view], ...timeEntries(value), ...value.filters.map(filterEntry), ...settingEntries(value), ...runEntries(value), ['workflow', value.workflow]];
  const query = new URLSearchParams(entries.filter(isChanged)).toString();
  return query ? `?${query}` : '';
}

const withoutKey = (filters, key) => filters.filter(([name]) => name !== key);
const withoutPair = (filters, key, value) => filters.filter(([name, text]) => name !== key || text !== value);
const addPair = (filters, key, value) => value === '' ? filters : [...filters, [key, String(value)]];

const replaceKey = (value, key, text) => ({ ...value, filters: addPair(withoutKey(value.filters, key), key, text ?? '') });
export const setFilter = (value, key, text) => FILTER_KEYS.has(key) ? replaceKey(value, key, text) : value;

const dropFilter = (value, key, text) => text === undefined ? withoutKey(value.filters, key) : withoutPair(value.filters, key, text);
const clearTime = value => ({ ...value, custom: null });
export const removeFilter = (value, key, text) => key === 'time' ? clearTime(value) : { ...value, filters: dropFilter(value, key, text) };

const dropNewest = value => ({ ...value, filters: value.filters.slice(0, -1) });
const dropCustom = value => value.custom ? clearTime(value) : value;
export const clearNewest = value => value.filters.length ? dropNewest(value) : dropCustom(value);

export const setRange = (value, range) => RANGE_IDS.has(range) ? { ...value, range, custom: null } : value;
export const setCustom = (value, custom) => custom ? { ...value, custom } : value;
const LEAVE_RESETS = { 'skill-graph': GRAPH_SETTINGS, runs: { runs: RUN_DEFAULTS }, workflows: { workflow: '' } };
const switchView = (value, view) => ({ ...value, ...LEAVE_RESETS[value.view], view });
export const setView = (value, view) => VIEW_IDS.has(view) && view !== value.view ? switchView(value, view) : value;
export const setSetting = (value, key, text) => SETTING_KEYS.includes(key) ? { ...value, [key]: validSetting(key, text) } : value;

export const setWorkflow = (value, workflow) => value.view === 'workflows' && workflow !== value.workflow ? { ...value, workflow } : value;
export const setRuns = (value, patch) => ({ ...value, runs: cleanRuns({ ...value.runs, ...patch }) });
const withDive = (value, entry) => ({ ...value, runs: { ...value.runs, dive: [...value.runs.dive, entry] } });
export const pushDive = (value, entry) => isDive(entry) ? withDive(value, entry) : value;
export const popDive = value => ({ ...value, runs: { ...value.runs, dive: value.runs.dive.slice(0, -1) } });
export const openRun = (value, params) => ({ ...setView(value, 'runs'), runs: cleanRuns({ ...RUN_DEFAULTS, ...params }) });

const COST_BY_DAY = { metric: 'cost', rows: 'run', cols: 'bucket', bucket: '1d', plot: 'table' };
const endOf = to => to ? Date.parse(to) : Date.now();
export const openRunCost = (value, { run, from, to }) =>
  ({ ...setView(value, 'explore'), ...COST_BY_DAY, custom: [Date.parse(from), endOf(to)], filters: [['run', run]] });

export const boardChoice =(board, storage) => RUN_BOARDS.has(board) ? board : pick(storage?.getItem(BOARD_KEY), RUN_BOARDS, 'verdict');
export const rememberBoard = (storage, board) => RUN_BOARDS.has(board) && storage.setItem(BOARD_KEY, board);

const encodePair = ([key, value]) => `${key}:${encodeURIComponent(value)}`;
export const apiFilter = (filters, keys) => filters.filter(([key]) => keys.has(key)).map(encodePair);

function query(value, now, keys) {
  const [from, to] = timeWindow(value, now);
  return { from: iso(from), to: iso(to), filter: apiFilter(value.filters, keys) };
}

export const eventQuery = (value, now) => query(value, now, EVENT_KEYS);
export const invocationQuery = (value, now) => query(value, now, INVOCATION_KEYS);

export const brushDomain = now => ({ from: utcMidnight(now) - (BRUSH_DAYS - 1) * DAY, to: now });

const clamp = (time, { from, to }) => Math.min(to, Math.max(from, time));

const ordered = (a, b) => [Math.min(a, b), Math.max(a, b)];
const keepLong = pair => pair[1] - pair[0] >= MIN_SELECTION ? pair : null;
export const brushSelect = (anchor, end, domain) => keepLong(ordered(clamp(anchor, domain), clamp(end, domain)));

export function brushShift([from, to], direction, domain) {
  const shift = Math.min(domain.to - to, Math.max(domain.from - from, direction * DAY));
  return [from + shift, to + shift];
}

export const PLAIN_KEYS = [
  ['/', 'focus-filters', 'Focus the filter bar'],
  ['r', 'refresh', 'Refresh the collector'],
  ['?', 'help', 'Show or hide this help']
];
const keysOfView = ([id, , ...keys]) => keys.map(key => [key, id]);
const VIEW_KEYS = Object.fromEntries(VIEWS.flatMap(keysOfView));
const PLAIN_ACTIONS = Object.fromEntries(PLAIN_KEYS);
const NONE = Object.freeze({ action: null, pending: false });

const hasModifier = event => event.ctrlKey || event.metaKey || event.altKey;
const viewAfterG = event => VIEW_KEYS[event.shiftKey ? event.key : event.key.toLowerCase()];
const unDialogEscape = context => context.dive ? 'pop-dive' : 'clear-newest';
const escapeAction = context => context.dialog ? 'close' : unDialogEscape(context);

function goTo(event) {
  const view = viewAfterG(event);
  return view ? { action: 'view', view, pending: false } : NONE;
}

const PENDING = Object.freeze({ action: null, pending: true });
const plainKey = event => event.key === 'g' ? PENDING : { action: PLAIN_ACTIONS[event.key] ?? null, pending: false };
const helpToggle = (event, context) => context.dialog === 'help' && event.key === '?' ? { action: 'help', pending: false } : NONE;
const MODIFIER_KEYS = new Set(['Shift', 'Control', 'Alt', 'Meta', 'CapsLock']);
const keepPending = context => ({ action: null, pending: context.pending });
const afterG = (event, context) => context.pending ? goTo(event) : plainKey(event);
const afterKey = (event, context) => MODIFIER_KEYS.has(event.key) ? keepPending(context) : afterG(event, context);
const unblocked = (event, context) => context.dialog ? helpToggle(event, context) : afterKey(event, context);
const ignored = (event, context) => hasModifier(event) || (context.typing && !context.dialog);
const handled = (event, context) => event.key === 'Escape' ? { action: escapeAction(context), pending: false } : unblocked(event, context);
export const shortcut = (event, context) => ignored(event, context) ? NONE : handled(event, context);
