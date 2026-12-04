const DASH = '—';
const ENTITIES = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' };
const PALETTE_SIZE = 21;
const MINUTES_PER_DAY = 1440;
const DOLLARS = new Intl.NumberFormat('en-US', { style: 'currency', currency: 'USD' });
const SHORT_DOLLARS = new Intl.NumberFormat('en-US', { style: 'currency', currency: 'USD', notation: 'compact', maximumFractionDigits: 1 });
const WHOLE = new Intl.NumberFormat('en-US', { maximumFractionDigits: 0 });
const COMPACT = new Intl.NumberFormat('en-US', { notation: 'compact', maximumFractionDigits: 1 });
const MONTH_DAY = new Intl.DateTimeFormat('en-US', { month: 'short', day: 'numeric', timeZone: 'UTC' });

export const range = length => Array.from({ length }, (_, i) => i);
export const project = (items, make, context) => items.map((item, i) => make(item, i, context));
export const render = (items, draw, context) => project(items, draw, context).join('');

export const esc = value => String(value ?? '').replace(/[&<>"']/g, char => ENTITIES[char]);

const numeric = write => value => Number.isFinite(value) ? write(value) : DASH;
export const integer = numeric(value => WHOLE.format(value));
export const compact = numeric(value => COMPACT.format(value));
export const percent = numeric(value => `${(100 * value).toFixed(1)}%`);
export const milliseconds = numeric(value => `${value.toFixed(1)} ms`);
export const axisMoney = numeric(value => Math.abs(value) < 1000 ? DOLLARS.format(value) : SHORT_DOLLARS.format(value));
const dollars = numeric(value => DOLLARS.format(value));
const unpricedMark = (value, events) => Number.isFinite(value) && events > 0 ? '*' : '';
export const money = (value, unpricedEvents = 0) => dollars(value) + unpricedMark(value, unpricedEvents);

const daysAndHours = total => `${Math.floor(total / MINUTES_PER_DAY)}d ${Math.floor(total % MINUTES_PER_DAY / 60)}h`;
const hoursAndMinutes = total => `${Math.floor(total / 60)}h ${total % 60}m`;
const durationText = total => total >= MINUTES_PER_DAY ? daysAndHours(total) : hoursAndMinutes(total);
export const duration = numeric(minutes => durationText(Math.max(0, Math.round(minutes))));

const isDate = date => !Number.isNaN(date.getTime());
const writeDate = (date, write) => isDate(date) ? write(date) : DASH;
const dated = write => value => writeDate(new Date(value ?? Number.NaN), write);
export const utcDate = dated(date => date.toISOString().slice(0, 10));
export const clock = dated(date => date.toISOString().slice(11, 16));
export const clockSeconds = dated(date => date.toISOString().slice(11, 19));
export const dateTime = dated(date => date.toISOString().slice(0, 16).replace('T', ' '));
export const shortDate = dated(date => MONTH_DAY.format(date));

export function title(value) {
  const text = String(value ?? '').replaceAll('_', ' ');
  return text.charAt(0).toUpperCase() + text.slice(1);
}

const lastParts = (path, depth) => path.split('/').filter(Boolean).slice(-depth).join('/');
const partCount = path => path.split('/').filter(Boolean).length;
const suffixOf = (path, depth) => depth > partCount(path) ? path : lastParts(path, depth);
const isShared = (path, depth, paths) => paths.some(other => other !== path && suffixOf(other, depth) === suffixOf(path, depth));
const suffixDepth = (path, paths) => range(partCount(path) + 1).findIndex(i => !isShared(path, i + 1, paths)) + 1;
const projectName = (path, paths) => suffixOf(path, suffixDepth(path, paths) || partCount(path) + 1) || path;
const namedProject = (path, i, paths) => [path, projectName(path, paths)];
const distinctText = values => [...new Set(values.map(String))];
const namedProjects = paths => new Map(project(paths, namedProject, paths));
export const projectNames = paths => namedProjects(distinctText(paths));

const mix = (value, char) => Math.imul(value ^ char.codePointAt(0), 16777619) >>> 0;
const hash = text => [...text].reduce(mix, 2166136261);

const fallbackColors = new Map();
const rosterColors = roster => range(Math.min(roster.length, PALETTE_SIZE));
const probe = start => range(PALETTE_SIZE).map(i => (start + i) % PALETTE_SIZE);
const freeColor = (start, taken) => probe(start).find(i => !taken.has(i)) ?? start;

const takenColors = roster => new Set([...rosterColors(roster), ...fallbackColors.values()]);
const assignFallback = (key, roster) => fallbackColors.set(key, freeColor(hash(key) % PALETTE_SIZE, takenColors(roster))).get(key);
const fallbackIndex = (name, roster) => fallbackColors.get(String(name)) ?? assignFallback(String(name), roster);

export function colorIndex(name, roster = []) {
  const names = [...new Set(roster)].sort();
  const position = names.indexOf(name);
  return position < 0 ? fallbackIndex(name, names) : position % PALETTE_SIZE;
}

export const colorClass = (name, roster) => `c${colorIndex(name, roster)}`;
export const colorVar = name => `var(--${name})`;

export const filterAttrs = (key, value) => `data-filter="${esc(key)}" data-value="${esc(value)}"`;
export const tipAttrs = text => `data-tip="${esc(text)}" aria-label="${esc(text)}"`;
export const mark = (text, attrs = '') => `${tipAttrs(text)} ${attrs} tabindex="0"`;
const NO_RECORDS = 'No records in this selection.';
export const emptyState = (text = NO_RECORDS) => `<p class="note">${esc(text)}</p>`;
export const emptyChart = () => `<p class="note empty-chart">${esc(NO_RECORDS)}</p>`;

export const pageHeading = (name, intro, extra = '') =>
  `<div class="page-heading"><div><h1>${esc(name)}</h1><p>${esc(intro)}</p></div>${extra}</div>`;

export const loadFailed = (head, message, command) =>
  `${pageHeading(head.title, head.intro)}<div class="card load-state"><p class="form-error" role="alert">Could not load ${esc(head.title)}: ${esc(message)}</p><button data-command="${esc(command)}">Retry</button></div>`;

export const loadingFrame = head =>
  `${pageHeading(head.title, head.intro)}<div class="card load-state"><p class="note">Loading ${esc(head.title)}…</p></div>`;

const parsedUrl = text => URL.canParse(text) ? new URL(text) : null;
const urlLabel = url => url.port ? `:${url.port}` : url.hostname;
export const portLabel = text => parsedUrl(text) ? urlLabel(parsedUrl(text)) : text;

const positiveTime = time => time > 0 ? time : Number.NaN;
export const knownTime = text => positiveTime(Date.parse(text ?? ''));

export const rangeLabel = ([from, to]) => `<span class="meta">${esc(shortDate(from))} – ${esc(shortDate(to))} · UTC</span>`;
