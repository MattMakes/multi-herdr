import { colorVar, emptyState, esc, filterAttrs } from './format.js';

const STATES = new Set(['ok', 'tight', 'exhausted', 'cooling', 'broken', 'unknown']);
const DIRECTIONS = { 1: ['ascending', ' ↑'], '-1': ['descending', ' ↓'] };
const collator = new Intl.Collator('en', { numeric: true });

export const stateName = state => STATES.has(state) ? state : 'unknown';
export const badge = state => `<span class="state state-${stateName(state)}">${esc(state || 'unknown')}</span>`;
export const rowFilter = (key, value) =>
  `data-row="filter" ${filterAttrs(key, value)} tabindex="0" aria-label="${esc(`Filter by ${key} ${value}`)}"`;
export const rowSession = recordId =>
  `data-row="session" data-session="${esc(recordId)}" tabindex="0" aria-label="${esc(`Open session ${recordId}`)}"`;

export function cellTrack(value, ceiling, color) {
  const share = ceiling > 0 ? Math.max(0, Math.min(100, 100 * value / ceiling)) : 0;
  return `<svg class="cell-track" width="100%" height="4" viewBox="0 0 100 4" preserveAspectRatio="none" aria-hidden="true">` +
    `<rect width="${Number(share.toFixed(2))}" height="4" fill="${esc(colorVar(color))}"/></svg>`;
}

const isMissing = value => value === null || value === undefined || (typeof value === 'number' && !Number.isFinite(value));

function compareValues(left, right, direction) {
  if (isMissing(left) || isMissing(right)) return Number(isMissing(left)) - Number(isMissing(right));
  const order = typeof left === 'number' && typeof right === 'number' ? left - right : collator.compare(String(left), String(right));
  return order * direction;
}

export function sortRows(rows, columns, sort) {
  const value = columns[sort?.index]?.value;
  return value ? rows.toSorted((a, b) => compareValues(value(a), value(b), sort.direction)) : rows;
}

function header(column, id, index, sort) {
  const [aria, arrow] = sort?.index === index ? DIRECTIONS[sort.direction] ?? [] : [];
  const tip = column.tip ? ` data-tip="${esc(column.tip)}"` : '';
  return `<th scope="col"${aria ? ` aria-sort="${aria}"` : ''}><button data-sort="${esc(id)}" data-index="${index}"${tip}>${esc(column.label)}${arrow ?? ''}</button></th>`;
}

function ceilingOf(column, rows) {
  return rows.reduce((max, row) => {
    const value = column.value(row);
    return Number.isFinite(value) ? Math.max(max, value) : max;
  }, 0);
}

function cellContent(column, value, row) {
  if (column.html) return column.html(value, row);
  if (column.format) return esc(column.format(value, row));
  return isMissing(value) ? '—' : esc(value);
}

function cellLive(column, content, row, rowId) {
  if (!column.live || !rowId) return content;
  return `<span data-live="${esc(rowId(row))}" data-field="${esc(column.live)}">${content}</span>`;
}

function cell(column, row, ceiling, { rowId, barColor }) {
  const value = column.value(row);
  const content = cellLive(column, cellContent(column, value, row), row, rowId);
  const track = barColor && column.bar && Number.isFinite(value) ? cellTrack(value, ceiling, barColor(row)) : '';
  return `<td${typeof value === 'number' ? ' class="number"' : ''}>${content}${track}</td>`;
}

export function table(id, columns, rows, { sort, serverSorted = false, limit, rowAttrs = () => '', rowId, barColor, empty } = {}) {
  if (!rows.length) return emptyState(empty);
  const visible = (serverSorted ? rows : sortRows(rows, columns, sort)).slice(0, limit);
  const ceilings = columns.map(column => column.bar ? ceilingOf(column, visible) : 0);
  const headings = columns.map((column, index) => header(column, id, index, sort)).join('');
  const body = visible.map(row => {
    const attrs = rowAttrs(row);
    return `<tr${attrs ? ` ${attrs}` : ''}>${columns.map((column, index) => cell(column, row, ceilings[index], { rowId, barColor })).join('')}</tr>`;
  }).join('');
  return `<div class="table-scroll" tabindex="0" role="region" aria-label="${esc(id)} table"><table><thead><tr>${headings}</tr></thead><tbody>${body}</tbody></table></div>`;
}
