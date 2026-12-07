import { tickTiming } from '../charts.js';
import { clock, dateTime, duration, emptyState, esc, integer, milliseconds, pageHeading, render as join, shortDate, tipAttrs } from '../format.js';
import { matchesFilters } from '../live.js';
import { shownRows, table } from '../tables.js';

const KIB = 1024;
const MIB = KIB * KIB;
const COVERAGE_KEYS = {
  'events-*.jsonl': 'events_since',
  'invocations-*.jsonl': 'invocations_since',
  'quota-history-*.jsonl': 'quota_history_since'
};
const COMPLETE_TIP = 'Refusals and launch failures are in the log only from this time. Earlier invocation rows are backfilled from the ledger.';

const mix = (value, char) => Math.imul(value ^ char.codePointAt(0), 16777619) >>> 0;
const signature = text => [...text].reduce(mix, 2166136261).toString(36);

const stat = ([label, value, tip]) => `<div class="stat" ${tipAttrs(tip)}><small>${esc(label)}</small><strong>${esc(value)}</strong></div>`;
const plain = value => value ?? '—';
const startedText = at => at ? `${shortDate(at)} ${clock(at)}` : '—';
const plainTime = at => at ? dateTime(at) : '—';

const statRows = server => [
  ['Collector PID', plain(server.pid), 'Process id of the collector that serves this page'],
  ['Version', plain(server.version), 'horch version of the collector'],
  ['Uptime', duration(server.uptime_sec / 60), 'Time since the collector started'],
  ['Tick count', integer(server.tick_count), 'Collector ticks since start'],
  ['Last tick', milliseconds(server.last_tick_ms), 'Processing time of the most recent tick'],
  ['Started (UTC)', startedText(server.started_at), `Started ${dateTime(server.started_at)} UTC`]
];

const statsInner = server => join(statRows(server), stat);

const errorAlert = error => error ? `<p class="note form-error" role="alert">Last tick failed: ${esc(error)}</p>` : '';
const statusBadge = error => error ? '<span class="live meta disconnected">collector error</span>' : '';
const tickChart = samples => samples.length ? tickTiming(samples) : emptyState('No collector ticks yet.');

const head = (name, note, extra = '') =>
  `<div class="section-head"><div><h2>${esc(name)}</h2>${note ? `<p>${esc(note)}</p>` : ''}</div>${extra}</div>`;

const ticksInner = server =>
  head('Collector tick timing', 'Recent tick processing times · milliseconds · hover a point for the 9 phases', statusBadge(server.last_error)) +
  errorAlert(server.last_error) + tickChart(server.tick_samples ?? []);

const policyText = value => typeof value === 'object' ? JSON.stringify(value) : String(value);
const policyItem = ([key, value]) => `<div><dt>${esc(key)}</dt><dd>${esc(policyText(value))}</dd></div>`;
const policyList = policy => {
  const entries = Object.entries(policy ?? {});
  return entries.length ? `<dl class="kv">${join(entries, policyItem)}</dl>` : emptyState('The server sent no policy.');
};
const policyInner = server => head('Effective policy', 'Read-only · from policy.json and its defaults') + policyList(server.policy);

const sizeText = bytes => bytes >= MIB ? `${(bytes / MIB).toFixed(1)} MiB` : `${(bytes / KIB).toFixed(1)} KiB`;
const fileSize = (bytes, row) => row.file_count > 0 ? sizeText(bytes) : 'Missing';
const startOf = (file, coverage) => coverage?.[COVERAGE_KEYS[file.name]] ?? file.starts_at;
const fileRow = coverage => file => ({ ...file, starts: startOf(file, coverage) });

const FILE_COLUMNS = [
  { label: 'File', value: row => row.name },
  { label: 'Files', value: row => row.file_count, format: integer },
  { label: 'Size', value: row => row.bytes, format: fileSize },
  { label: 'Starts (UTC)', value: row => row.starts, format: dateTime }
];

const completeText = since => since ? `Invocations complete since ${dateTime(since)} UTC` : 'Invocations complete since: not known';
const completeNote = coverage => `<p class="note coverage-note" ${tipAttrs(COMPLETE_TIP)}>${esc(completeText(coverage?.invocations_complete_since))}</p>`;
const fileRows = server => (server.files ?? []).map(fileRow(server.data_coverage));
const filesTable = (server, sorts) => table('files', FILE_COLUMNS, fileRows(server), { sort: sorts?.files, empty: 'The server listed no files.' });

const filesInner = (server, snapshot, ctx) =>
  head('Data files & coverage', 'Telemetry files on disk and the earliest data in each') +
  completeNote(server.data_coverage) + filesTable(server, ctx.state?.sorts);

const ID_CHARS = 8;
const recordId = id => `<span class="record-id" data-tip="${esc(id)}">${esc(String(id).slice(0, ID_CHARS))}</span>`;
const roleText = row => row.role === row.record_id ? null : row.role;

const UNREAD_COLUMNS = [
  { label: 'Role', value: roleText },
  { label: 'Agent', value: row => row.agent },
  { label: 'Reason', value: row => row.reason },
  { label: 'Last event (UTC)', value: row => row.last_event_at ?? null, format: plainTime },
  { label: 'Record ID', value: row => row.record_id, html: recordId }
];

const UNREAD_LIMIT = 20;
const UNREAD_FILTER_KEYS = new Set(['project', 'teammate', 'pool']);
const isUnreadFilter = ([key]) => UNREAD_FILTER_KEYS.has(key);
const unreadMatcher = filters => row => matchesFilters(row, filters.filter(isUnreadFilter));
const shownUnread = (rows, state) => (rows ?? []).filter(unreadMatcher(state?.filters ?? []));
const unreadOptions = state => ({ sort: state?.sorts?.unread, empty: 'No unread sessions.', ...shownRows(state, 'unread', UNREAD_LIMIT) });
const unreadTable = (rows, state) => table('unread', UNREAD_COLUMNS, shownUnread(rows, state), unreadOptions(state));
const unreadInner = (server, snapshot, ctx) =>
  head('Unread sessions', 'Sessions the collector could not read') + unreadTable(snapshot.snapshot?.unread, ctx.state);

const PARTS = [
  { name: 'stats', tag: 'div', classes: 'card stats', inner: statsInner },
  { name: 'ticks', tag: 'section', classes: 'card', inner: ticksInner },
  { name: 'policy', tag: 'section', classes: 'card', inner: policyInner },
  { name: 'files', tag: 'section', classes: 'card', inner: filesInner },
  { name: 'unread', tag: 'section', classes: 'card', inner: unreadInner }
];

const partInner = (part, ctx) => part.inner(ctx.snapshot.server, ctx.snapshot, ctx);
const wrapPart = ({ name, tag, classes }, content) =>
  `<${tag} data-part="${name}" data-sig="${signature(content)}" class="${classes}">${content}</${tag}>`;
const partMarkup = (part, i, ctx) => wrapPart(part, partInner(part, ctx));

const HEAD = { title: 'System', intro: 'Collector health, tick timing, data files and the effective policy.' };
const heading = pageHeading(HEAD.title, HEAD.intro);
const waiting = () => `${heading}${emptyState('Waiting for the collector.')}`;
const hasServer = snapshot => Boolean(snapshot?.server);
const partMarkupFor = ctx => (part, i) => partMarkup(part, i, ctx);

function body(ctx) {
  const [stats, ticks, policy, files, unread] = PARTS.map(partMarkupFor(ctx));
  return `${heading}<div class="stack">${stats}${ticks}<div class="two-up pair-wide">${policy}${files}</div>${unread}</div>`;
}

const render = (data, ctx) => hasServer(ctx.snapshot) ? body(ctx) : waiting();

function writePart(node, content) {
  node.innerHTML = content;
  node.dataset.sig = signature(content);
}

const isStale = (node, content) => Boolean(node) && node.dataset.sig !== signature(content);
const writeStale = (node, content) => isStale(node, content) && writePart(node, content);
const refreshPart = (part, ctx, root) => writeStale(root.querySelector(`[data-part="${part.name}"]`), partInner(part, ctx));

const live = (ctx, root) => hasServer(ctx.snapshot) && PARTS.forEach(part => refreshPart(part, ctx, root));

export default { ...HEAD, render, live };
