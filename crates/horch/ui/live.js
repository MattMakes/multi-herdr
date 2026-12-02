import { colorClass, esc, integer, money, projectNames } from './format.js';
import { rowSession, stateName, table } from './tables.js';

const freshOf = row => row.tokens.input + row.tokens.cache_write_5m + row.tokens.cache_write_1h;

const LIVE_TEXT = {
  fresh: row => integer(freshOf(row)),
  cache_read: row => integer(row.tokens.cache_read),
  output: row => integer(row.tokens.output),
  cost: row => money(row.cost_usd, row.unpriced_events),
  tpm: row => integer(row.rate_tokens_per_min)
};

export const LIVE_FIELDS = Object.keys(LIVE_TEXT);
const LIVE_FIELD_SET = new Set(LIVE_FIELDS);

const viaBadge = via => via ? ` <span class="badge" data-tip="Ran as ${esc(via)}">&gt;${esc(via)}</span>` : '';

function roleCell(row, roster) {
  const swatch = `<span class="swatch ${colorClass(row.teammate, roster)}"></span>`;
  return `<button class="text-button" data-session="${esc(row.record_id)}">${swatch}${esc(row.role)}</button>${viaBadge(row.via)}`;
}

const runOrPlan = row => row.run ?? row.plan ?? null;
const runPlanTip = row => `Run ${row.run ?? '—'} · plan ${row.plan ?? '—'}`;
const runPlanCell = row => `<span data-tip="${esc(runPlanTip(row))}">${esc(runOrPlan(row) ?? '—')}</span>`;
const poolCell = row => `<span class="state state-${stateName(row.pool_state)}">${esc(row.pool)}:${esc(row.pool_state || 'unknown')}</span>`;
const liveState = row => row.idle ? 'Idle' : 'Live';

const metric = (label, field, value) => ({ label, live: field, value, format: (_, row) => LIVE_TEXT[field](row) });

function columns({ projects = [], roster = [] }) {
  const names = projectNames(projects);
  return [
    { label: 'Role', value: row => row.role, html: (_, row) => roleCell(row, roster) },
    { label: 'Project', value: row => names.get(row.project) ?? row.project ?? null, tip: 'Project base name' },
    { label: 'Model', value: row => row.model },
    { label: 'Phase', value: row => row.phase ?? null },
    { label: 'Run / Plan', value: runOrPlan, html: (_, row) => runPlanCell(row) },
    metric('Fresh', 'fresh', freshOf),
    metric('Cache read', 'cache_read', row => row.tokens.cache_read),
    metric('Output', 'output', row => row.tokens.output),
    metric('Cost', 'cost', row => row.cost_usd),
    metric('Tokens/min', 'tpm', row => row.rate_tokens_per_min),
    { label: 'Pool state', value: row => `${row.pool}:${row.pool_state}`, html: (_, row) => poolCell(row) },
    { label: 'State', value: liveState }
  ];
}

const rowAttrs = row => `${rowSession(row.record_id)}${row.idle ? ' class="dim"' : ''}`;

export function liveTable(rows, options = {}) {
  return table(options.id ?? 'live', columns(options), rows, {
    sort: options.sort,
    rowId: row => row.record_id,
    rowAttrs,
    empty: options.empty ?? 'No live panes in this selection.'
  });
}

const planEntry = row => field => ({ id: row.record_id, field, text: LIVE_TEXT[field](row) });
export const livePlan = rows => rows.flatMap(row => LIVE_FIELDS.map(planEntry(row)));

const cellKey = (id, field) => `${id}\u0000${field}`;
const textByCell = plan => new Map(plan.map(entry => [cellKey(entry.id, entry.field), entry.text]));

function writeCell(node, texts) {
  const text = texts.get(cellKey(node.dataset.live, node.dataset.field));
  if (text === undefined || node.textContent === text) return 0;
  node.textContent = text;
  return 1;
}

export function applyPlan(root, plan) {
  const texts = textByCell(plan);
  return [...root.querySelectorAll('[data-live]')].reduce((count, node) => count + writeCell(node, texts), 0);
}

const isRowCell = node => LIVE_FIELD_SET.has(node.dataset.field);
const shownIds = root => new Set([...root.querySelectorAll('[data-live]')].filter(isRowCell).map(node => node.dataset.live));

export function sameRows(root, rows) {
  const shown = shownIds(root);
  const ids = new Set(rows.map(row => row.record_id));
  return shown.size === ids.size && [...ids].every(id => shown.has(id));
}

function valuesByKey(filters) {
  const groups = new Map();
  for (const [key, value] of filters) groups.set(key, [...(groups.get(key) ?? []), value]);
  return groups;
}

const keyMatches = row => ([key, values]) => !(key in row) || values.includes(String(row[key]));
export const matchesFilters = (row, filters) => [...valuesByKey(filters)].every(keyMatches(row));
