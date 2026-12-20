import { colorVar, emptyState, esc, filterAttrs, render } from './format.js';

const STATES = new Set(['ok', 'tight', 'exhausted', 'cooling', 'broken', 'unknown']);
const ARIA_SORT = { 1: ' aria-sort="ascending"', '-1': ' aria-sort="descending"' };
const ARROWS = { 1: ' ↑', '-1': ' ↓' };
const collator = new Intl.Collator('en', { numeric: true });

export const stateName = state => STATES.has(state) ? state : 'unknown';
export const badge = state => `<span class="state state-${stateName(state)}">${esc(state || 'unknown')}</span>`;

const rowAttributes = (kind, attrs, label) => `data-row="${kind}" ${attrs} tabindex="0" aria-label="${esc(label)}"`;
export const rowFilter = (key, value) => rowAttributes('filter', filterAttrs(key, value), `Filter by ${key} ${value}`);
export const rowSession = recordId => rowAttributes('session', `data-session="${esc(recordId)}"`, `Open session ${recordId}`);

const shareOf = (value, ceiling) => ceiling > 0 ? Math.max(0, Math.min(100, 100 * value / ceiling)) : 0;

export function cellTrack(value, ceiling, color) {
  const bar = `<rect width="${Number(shareOf(value, ceiling).toFixed(2))}" height="4" fill="${esc(colorVar(color))}"/>`;
  return `<svg class="cell-track" width="100%" height="4" viewBox="0 0 100 4" preserveAspectRatio="none" aria-hidden="true">${bar}</svg>`;
}

const isNumber = value => typeof value === 'number';
const isMissing = value => value === null || value === undefined || (isNumber(value) && !Number.isFinite(value));
const missingOrder = (left, right) => Number(isMissing(left)) - Number(isMissing(right));
const order = (left, right) => isNumber(left) && isNumber(right) ? left - right : collator.compare(String(left), String(right));
const compareValues = (left, right, direction) =>
  isMissing(left) || isMissing(right) ? missingOrder(left, right) : direction * order(left, right);
const sortBy = (rows, value, direction) => rows.toSorted((a, b) => compareValues(value(a), value(b), direction));

export function sortRows(rows, columns, sort) {
  const value = columns[sort?.index]?.value;
  return value ? sortBy(rows, value, sort.direction) : rows;
}

const tipAttr = tip => tip ? ` data-tip="${esc(tip)}"` : '';

const isNumeric = (column, rows) => rows.some(row => isNumber(column.value(row)));
const numberClass = (column, rows) => isNumeric(column, rows) ? ' class="number"' : '';

function header(column, index, { id, sort, rows }) {
  const direction = sort?.index === index ? sort.direction : 0;
  const button = `<button data-sort="${esc(id)}" data-index="${index}"${tipAttr(column.tip)}>${esc(column.label)}${ARROWS[direction] ?? ''}</button>`;
  return `<th scope="col"${numberClass(column, rows)}${ARIA_SORT[direction] ?? ''}>${button}</th>`;
}

const maxOf = values => values.filter(Number.isFinite).reduce((max, value) => Math.max(max, value), 0);
const withCeiling = rows => column => ({ ...column, numeric: isNumeric(column, rows), ceiling: column.bar ? maxOf(rows.map(column.value)) : 0 });

const isBlank = value => isMissing(value) || value === '';
const plainCell = value => isBlank(value) ? '—' : esc(value);
const formatCell = (format, value, row) => format ? plainCell(format(value, row)) : plainCell(value);
const clipped = text => `<span class="clip" data-tip="${text}">${text}</span>`;
const clipCell = (column, value, row) => isMissing(value) ? '—' : clipped(formatCell(column.format, value, row));
const textCell = (column, value, row) => column.clip ? clipCell(column, value, row) : formatCell(column.format, value, row);
const cellContent = (column, value, row) => column.html ? column.html(value, row) : textCell(column, value, row);
const liveSpan = (id, field, content) => `<span data-live="${esc(id)}" data-field="${esc(field)}">${content}</span>`;
const cellLive = (field, content, row, rowId) => field && rowId ? liveSpan(rowId(row), field, content) : content;
const hasBar = (column, value) => column.bar && Number.isFinite(value) && value !== 0;
const cellBar = (column, value, row, barColor) => barColor && hasBar(column, value) ? cellTrack(value, column.ceiling, barColor(row)) : '';

function cell(column, i, { row, options }) {
  const value = column.value(row);
  const content = cellLive(column.live, cellContent(column, value, row), row, options.rowId);
  return `<td${column.numeric ? ' class="number"' : ''}>${content}${cellBar(column, value, row, options.barColor)}</td>`;
}

const openRow = attrs => attrs ? `<tr ${attrs}>` : '<tr>';
const bodyRow = (row, i, { columns, options }) => `${openRow(options.rowAttrs?.(row))}${render(columns, cell, { row, options })}</tr>`;

const showAll = (id, shown, total) =>
  `<p class="note table-more">Showing ${shown} of ${total} rows <button class="text-button" data-expand="${esc(id)}">Show all ${total}</button></p>`;
const moreNote = (id, options, visible, ordered) => options.expandable && visible.length < ordered.length ? showAll(id, visible.length, ordered.length) : '';

const tableHead = (id, columns, options, visible) => render(columns, header, { id, sort: options.sort, rows: visible });
const tableBody = (columns, options, visible) => render(visible, bodyRow, { columns: columns.map(withCeiling(visible)), options });
const scrollBox = (id, head, body) =>
  `<div class="table-scroll" tabindex="0" role="region" aria-label="${esc(id)} table"><table><thead><tr>${head}</tr></thead><tbody>${body}</tbody></table></div>`;

function drawTable(id, columns, rows, options) {
  const ordered = options.serverSorted ? rows : sortRows(rows, columns, options.sort);
  const visible = ordered.slice(0, options.limit);
  return scrollBox(id, tableHead(id, columns, options, visible), tableBody(columns, options, visible)) + moreNote(id, options, visible, ordered);
}

export const table = (id, columns, rows, options = {}) => rows.length ? drawTable(id, columns, rows, options) : emptyState(options.empty);

const isExpanded = (state, id) => Boolean(state?.expanded?.includes(id));
export const shownRows = (state, id, limit) => isExpanded(state, id) ? { expandable: true } : { expandable: true, limit };
