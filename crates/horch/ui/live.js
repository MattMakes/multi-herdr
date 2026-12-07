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
  return `<button class="text-button" data-session="${esc(row.record_id)}">${swatch}<span class="clip" data-tip="${esc(row.role)}">${esc(row.role)}</span></button>${viaBadge(row.via)}`;
}

const runOrPlan = row => row.run ?? row.plan ?? null;
const runPlanTip = row => `Run ${row.run ?? '—'} · plan ${row.plan ?? '—'}`;
const wideClip = (text, tip) => `<span class="clip clip-wide" data-tip="${esc(tip)}">${esc(text)}</span>`;
const runPlanCell = row => runOrPlan(row) === null ? '—' : wideClip(runOrPlan(row), runPlanTip(row));
const projectCell = name => name === null ? '—' : wideClip(name, name);
const poolCell = row => `<span class="state state-${stateName(row.pool_state)}">${esc(row.pool)}:${esc(row.pool_state || 'unknown')}</span>`;
const liveState = row => row.idle ? 'Idle' : 'Live';

const metric = (label, field, value) => ({ label, live: field, value, format: (_, row) => LIVE_TEXT[field](row) });
const roleOf = row => row.role;
const modelOf = row => row.model;
const phaseOf = row => row.phase ?? null;
const poolStateOf = row => `${row.pool}:${row.pool_state}`;
const projectOf = names => row => names.get(row.project) ?? row.project ?? null;
const roleHtml = roster => (_, row) => roleCell(row, roster);
const runPlanHtml = (_, row) => runPlanCell(row);
const poolHtml = (_, row) => poolCell(row);
const cacheReadOf = row => row.tokens.cache_read;
const outputOf = row => row.tokens.output;
const costOf = row => row.cost_usd;
const rateOf = row => row.rate_tokens_per_min;

const TAIL_COLUMNS = [
  { label: 'Model', value: modelOf, clip: true },
  { label: 'Phase', value: phaseOf, clip: true },
  { label: 'Run / Plan', value: runOrPlan, html: runPlanHtml },
  metric('Fresh', 'fresh', freshOf),
  metric('Cache read', 'cache_read', cacheReadOf),
  metric('Output', 'output', outputOf),
  metric('Cost', 'cost', costOf),
  metric('Tokens/min', 'tpm', rateOf),
  { label: 'Pool state', value: poolStateOf, html: poolHtml },
  { label: 'State', value: liveState }
];

const roleColumn = roster => ({ label: 'Role', value: roleOf, html: roleHtml(roster) });
const projectColumn = names => ({ label: 'Project', value: projectOf(names), html: projectCell, tip: 'Project base name' });
const columnList = (names, roster) => [roleColumn(roster), projectColumn(names), ...TAIL_COLUMNS];

const columns = ({ projects = [], roster = [] }) => columnList(projectNames(projects), roster);

const rowAttrs = row => `${rowSession(row.record_id)}${row.idle ? ' class="dim"' : ''}`;

export function liveTable(rows, options = {}) {
  return table(options.id ?? 'live', columns(options), rows, {
    sort: options.sort,
    rowId: row => row.record_id,
    rowAttrs,
    limit: options.limit,
    expandable: options.expandable,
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

const liveNodes = root => [...root.querySelectorAll('[data-live]')];
const writeEach = texts => (count, node) => count + writeCell(node, texts);
export const applyPlan = (root, plan) => liveNodes(root).reduce(writeEach(textByCell(plan)), 0);

const isRowCell = node => LIVE_FIELD_SET.has(node.dataset.field);
const shownIds = root => new Set(liveNodes(root).filter(isRowCell).map(node => node.dataset.live));
const sameSet = (left, right) => left.size === right.size && [...right].every(id => left.has(id));
export const sameRows = (root, rows) => sameSet(shownIds(root), new Set(rows.map(row => row.record_id)));

const groupValue = (groups, [key, value]) => groups.set(key, [...(groups.get(key) ?? []), value]);
const valuesByKey = filters => filters.reduce(groupValue, new Map());
const keyMatches = row => ([key, values]) => !(key in row) || values.includes(String(row[key]));
export const matchesFilters = (row, filters) => [...valuesByKey(filters)].every(keyMatches(row));
