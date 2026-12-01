const DASH = '—';
const ENTITIES = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' };
const PALETTE_SIZE = 21;
const MINUTES_PER_DAY = 1440;
const DOLLARS = new Intl.NumberFormat('en-US', { style: 'currency', currency: 'USD' });
const SHORT_DOLLARS = new Intl.NumberFormat('en-US', { style: 'currency', currency: 'USD', notation: 'compact', maximumFractionDigits: 1 });
const WHOLE = new Intl.NumberFormat('en-US', { maximumFractionDigits: 0 });
const COMPACT = new Intl.NumberFormat('en-US', { notation: 'compact', maximumFractionDigits: 1 });
const MONTH_DAY = new Intl.DateTimeFormat('en-US', { month: 'short', day: 'numeric', timeZone: 'UTC' });

export const esc = value => String(value ?? '').replace(/[&<>"']/g, char => ENTITIES[char]);

const numeric = write => value => Number.isFinite(value) ? write(value) : DASH;
export const integer = numeric(value => WHOLE.format(value));
export const compact = numeric(value => COMPACT.format(value));
export const percent = numeric(value => `${(100 * value).toFixed(1)}%`);
export const milliseconds = numeric(value => `${value.toFixed(1)} ms`);
export const axisMoney = numeric(value => Math.abs(value) < 1000 ? DOLLARS.format(value) : SHORT_DOLLARS.format(value));
export const money = (value, unpricedEvents = 0) =>
  Number.isFinite(value) ? DOLLARS.format(value) + (unpricedEvents > 0 ? '*' : '') : DASH;

export const duration = numeric(minutes => {
  const total = Math.max(0, Math.round(minutes));
  if (total >= MINUTES_PER_DAY) return `${Math.floor(total / MINUTES_PER_DAY)}d ${Math.floor(total % MINUTES_PER_DAY / 60)}h`;
  return `${Math.floor(total / 60)}h ${total % 60}m`;
});

const dated = write => value => {
  const date = new Date(value ?? Number.NaN);
  return Number.isNaN(date.getTime()) ? DASH : write(date);
};
export const utcDate = dated(date => date.toISOString().slice(0, 10));
export const clock = dated(date => date.toISOString().slice(11, 16));
export const dateTime = dated(date => date.toISOString().slice(0, 16).replace('T', ' '));
export const shortDate = dated(date => MONTH_DAY.format(date));

export function title(value) {
  const text = String(value ?? '').replaceAll('_', ' ');
  return text.charAt(0).toUpperCase() + text.slice(1);
}

function suffixOf(path, depth) {
  const parts = path.split('/').filter(Boolean);
  return depth > parts.length ? path : parts.slice(-depth).join('/');
}

function projectName(path, paths) {
  const depths = path.split('/').length;
  for (let depth = 1; depth <= depths; depth++) {
    const name = suffixOf(path, depth);
    if (paths.every(other => other === path || suffixOf(other, depth) !== name)) return name;
  }
  return path;
}

export function projectNames(paths) {
  const distinct = [...new Set(paths.map(String))];
  return new Map(distinct.map(path => [path, projectName(path, distinct) || path]));
}

function hash(text) {
  let value = 2166136261;
  for (const char of text) value = Math.imul(value ^ char.codePointAt(0), 16777619) >>> 0;
  return value;
}

export function colorIndex(name, roster = []) {
  const position = [...new Set(roster)].sort().indexOf(name);
  return (position < 0 ? hash(String(name)) : position) % PALETTE_SIZE;
}

export const colorClass = (name, roster) => `c${colorIndex(name, roster)}`;
export const colorVar = name => `var(--${name})`;

export const filterAttrs = (key, value) => `data-filter="${esc(key)}" data-value="${esc(value)}"`;
export const tipAttrs = text => `data-tip="${esc(text)}" aria-label="${esc(text)}"`;
export const mark = (text, attrs = '') => `${tipAttrs(text)} ${attrs} tabindex="0"`;
export const emptyState = (text = 'No records in this selection.') => `<p class="note">${esc(text)}</p>`;
