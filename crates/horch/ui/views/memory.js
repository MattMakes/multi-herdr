import { esc, integer, pageHeading, projectNames, tipAttrs, title, utcDate } from '../format.js';
import { shownRows, table } from '../tables.js';

export const BOOK_SEED = 'from a book, no evidence from us yet';
const HEAD = { title: 'Memory', intro: 'What the fleet remembers, the evidence behind each memory and how recalls turned out. Read-only: change memories with horch memory.' };
const KINDS = [['', 'All kinds'], ['lesson', 'Lesson'], ['principle', 'Principle'], ['tried-failed', 'Tried, failed'], ['not-tried', 'Not tried']];
const STATUSES = [['all', 'All statuses'], ['active', 'Active'], ['needs_recheck', 'Needs re-check'], ['never_recalled', 'Never recalled'], ['proposed', 'Proposed'], ['seed_pending', 'Seed pending'], ['retired', 'Retired']];
const SERVER_STATUS = { all: '', never_recalled: '' };
const ALL_SECTIONS = ['recheck', 'never', 'active', 'proposals', 'retired'];
const SECTIONS_FOR = { active: ['active'], needs_recheck: ['recheck'], never_recalled: ['never'], proposed: ['proposals'], seed_pending: ['proposals'], retired: ['retired'] };
const CITATIONS_SHOWN = 2;
const PROPOSAL_LIMIT = 10;
const ACTIVE_LIMIT = 25;
const COUNT_KEYS = ['active_count', 'needs_recheck_count', 'proposed_count', 'seed_pending_count', 'retired_count', 'memory_on_runs', 'memory_off_runs'];
const EMPTY_TEXT = 'Memory is off unless a fleet session turns it on with horch fleet --memory or HORCH_MEMORY=1. Memories that workers propose in those sessions appear here.';

const freshQuery = () => ({ project: '', kind: '', status: 'all' });
const serverStatus = status => SERVER_STATUS[status] ?? status;
const requestOf = query => ({ project: query.project, kind: query.kind, status: serverStatus(query.status) });

async function load(store, ctx, signal) {
  const body = await ctx.api.memory(requestOf(store.query), signal);
  return { ...body, query: { ...store.query } };
}

export const idButton = id => `<button class="text-button memory-id" data-memory-drawer="${esc(id)}" aria-label="Open memory ${esc(id)}">#${esc(id)}</button>`;
const idCell = (value, row) => idButton(row.memory_id);
export const kindText = kind => KINDS.find(([id]) => id === kind)?.[1] ?? title(kind);
const isBookSeed =marker => marker === BOOK_SEED;
export const markerBadge = marker => isBookSeed(marker) ? `<span class="badge memory-seed">${esc(marker)}</span>` : esc(marker);
const citationText = citation => `${citation.kind} ${citation.reference}`;
const moreText = count => count > 0 ? ` +${count} more` : '';
const citationTip = citations => citations.map(citationText).join('\n');

function citationsCell(citations) {
  const list = citations ?? [];
  const shown = list.slice(0, CITATIONS_SHOWN).map(citationText).join(', ');
  return list.length ? `<span class="clip clip-wide" ${tipAttrs(citationTip(list))}>${esc(shown + moreText(list.length - CITATIONS_SHOWN))}</span>` : '—';
}

const firstCitation = row => row.citations?.[0] ? citationText(row.citations[0]) : '';
const citationsColumn = { label: 'Citations', value: firstCitation, html: (value, row) => citationsCell(row.citations) };
const idColumn = { label: 'ID', value: row => `#${row.memory_id}`, html: idCell };
const kindColumn = { label: 'Kind', value: row => row.kind, format: kindText };
const summaryColumn = { label: 'Summary', value: row => row.summary, html: value => `<span class="memory-summary">${esc(value)}</span>` };
const ageColumn = { label: 'Age (days)', value: row => row.age_days, format: integer };

const ACTIVE_COLUMNS = [
  idColumn, kindColumn,
  { label: 'Confidence', value: row => row.marker, html: markerBadge },
  summaryColumn, citationsColumn, ageColumn,
  { label: 'Recalls', value: row => row.verdicts.recall_count, format: integer },
  { label: 'Helpful', value: row => row.verdicts.helpful, format: integer },
  { label: 'Harmless', value: row => row.verdicts.harmless, format: integer },
  { label: 'Harmful', value: row => row.verdicts.harmful, format: integer }
];

const RECHECK_COLUMNS = [
  idColumn, summaryColumn,
  { label: 'Reason', value: row => row.recheck_reason, format: title },
  { label: 'Flagged (UTC)', value: row => row.recheck_at, format: utcDate },
  citationsColumn
];

const NEVER_COLUMNS = [
  { label: 'ID', value: row => `#${row.memory.memory_id}`, html: (value, row) => idButton(row.memory.memory_id) },
  { label: 'Kind', value: row => row.memory.kind, format: kindText },
  { label: 'Summary', value: row => row.memory.summary, html: summaryColumn.html },
  { label: 'Runs since match', value: row => row.runs_since_match, format: integer, tip: 'Memory-on runs since this memory last matched a claim' }
];

const PROPOSAL_COLUMNS = [
  idColumn, kindColumn,
  { label: 'Status', value: row => row.status, format: title },
  summaryColumn, citationsColumn, ageColumn
];

const RETIRED_COLUMNS = [
  idColumn, kindColumn, summaryColumn,
  { label: 'Ended (UTC)', value: row => row.ended_at, format: utcDate },
  { label: 'Reason', value: row => row.end_reason }
];

const stat = ([label, value, tip]) => `<div class="stat" ${tipAttrs(tip)}><small>${esc(label)}</small><strong>${esc(integer(value))}</strong></div>`;

const proofTiles = stats => [
  ['Memory-on runs', stats.memory_on_runs, 'Runs whose fleet session had memory on'],
  ['Memory-off runs', stats.memory_off_runs, 'Runs whose fleet session had memory off'],
  ['Shown', stats.total_shown, 'Times a claim index showed a memory'],
  ['Recalled', stats.total_recalled, 'Times a worker recalled a memory in full'],
  ['Helpful', stats.helpful_count, 'Recalls the operator marked helpful'],
  ['Harmless', stats.harmless_count, 'Recalls the operator marked harmless'],
  ['Harmful', stats.harmful_count, 'Recalls the operator marked harmful']
];

const STATUS_COUNTS = [['active_count', 'active'], ['needs_recheck_count', 'need re-check'], ['never_recalled_count', 'never recalled'], ['proposed_count', 'proposed'], ['seed_pending_count', 'seed pending'], ['retired_count', 'retired']];
const statusCount = stats => ([key, label]) => `${integer(stats[key] ?? 0)} ${label}`;
const statusLine = stats => `<p class="note memory-counts">${esc(STATUS_COUNTS.map(statusCount(stats)).join(' · '))}</p>`;

const proofStrip = stats =>
  `<section class="card memory-proof" aria-label="Proof totals"><div class="stats memory-stats">${proofTiles(stats).map(stat).join('')}</div>${statusLine(stats)}</section>`;

const hint = command => `<p class="note">Act with <code>${esc(command)}</code></p>`;

const section = ({ name, note, command, className = 'card' }, content) =>
  `<section class="${className}"><div class="section-head"><div><h2>${esc(name)}</h2>${note ? `<p>${esc(note)}</p>` : ''}</div>${command ? hint(command) : ''}</div>${content}</section>`;

const sorted = (ctx, id) => ctx.state?.sorts?.[id];
const tableIn = (ctx, id, columns, rows, empty) => table(id, columns, rows, { sort: sorted(ctx, id), empty });
const countNote = (count, one, many) => `${integer(count)} ${count === 1 ? one : many}`;

const SECTIONS = {
  recheck: (data, ctx) => section(
    { name: 'Needs re-check', note: 'A cited file changed or went missing, or recalls turned harmful. Recall skips these until they are confirmed.', command: 'horch memory recheck', className: 'card memory-alert' },
    tableIn(ctx, 'needs re-check', RECHECK_COLUMNS, data.needs_recheck, 'No memory needs a re-check.')),
  never: (data, ctx) => section(
    { name: 'Never recalled', note: 'Active memories with no match in 10 or more memory-on runs.', command: 'horch memory review' },
    tableIn(ctx, 'never recalled', NEVER_COLUMNS, data.never_recalled, 'Every active memory matched a recent run.')),
  active: (data, ctx) => section(
    { name: 'Active memories', note: countNote(data.active.length, 'memory', 'memories') },
    table('active memories', ACTIVE_COLUMNS, data.active, activeOptions(ctx))),
  proposals: (data, ctx) => section(
    { name: 'Pending proposals', note: proposalNote(data), command: 'horch memory review' },
    proposalTable(data, ctx)),
  retired: (data, ctx) => section(
    { name: 'Retired', note: 'Memories the operator or the harm rule ended, newest first.' },
    tableIn(ctx, 'retired', RETIRED_COLUMNS, data.retired, 'No memory is retired.'))
};

const activeOptions = ctx => ({ sort: sorted(ctx, 'active memories'), empty: 'No active memories match these filters.', ...shownRows(ctx.state, 'active memories', ACTIVE_LIMIT) });
const proposalNote = data =>
  `${countNote(data.pending_proposals.length, 'proposal', 'proposals')} from runs · ${countNote(data.seed_pending.length, 'book seed', 'book seeds')} waiting for approval`;
const proposalRows = data => [...data.pending_proposals, ...data.seed_pending];
const proposalOptions = ctx => ({ sort: sorted(ctx, 'pending proposals'), empty: 'No proposals wait for review.', ...shownRows(ctx.state, 'pending proposals', PROPOSAL_LIMIT) });
const proposalTable = (data, ctx) => table('pending proposals', PROPOSAL_COLUMNS, proposalRows(data), proposalOptions(ctx));

const option = selected => ([value, label]) => `<option value="${esc(value)}"${value === selected ? ' selected' : ''}>${esc(label)}</option>`;
const select = (name, label, options, selected) =>
  `<label>${esc(label)}<select id="memory-${name}" name="${name}" data-action="filter">${options.map(option(selected)).join('')}</select></label>`;

const projectOptions = projects => [['', 'All projects'], ...projectNames(projects)];

const filterBar = data =>
  `<div class="lineup memory-filters">${[
    select('project', 'Project', projectOptions(data.projects ?? []), data.query.project),
    select('kind', 'Kind', KINDS, data.query.kind),
    select('status', 'Status', STATUSES, data.query.status)
  ].join('')}</div>`;

const countTotal = stats => COUNT_KEYS.reduce((total, key) => total + (stats?.[key] ?? 0), 0);
const isEmptyStore =data => countTotal(data.stats) === 0;
const emptyCard = () => `<div class="card load-state memory-empty"><h2>No memories yet</h2><p class="note">${esc(EMPTY_TEXT)}</p></div>`;
const sectionsFor = status => SECTIONS_FOR[status] ?? ALL_SECTIONS;
const sectionMarkup = (data, ctx) => name => SECTIONS[name](data, ctx);

function body(data, ctx) {
  const parts = sectionsFor(data.query.status).map(sectionMarkup(data, ctx));
  return `<div class="stack">${proofStrip(data.stats)}${filterBar(data)}${parts.join('')}</div>`;
}

const heading = () => pageHeading(HEAD.title, HEAD.intro);
const render = (data, ctx) => heading() + (isEmptyStore(data) ? emptyCard() : body(data, ctx));

const focusField = element => () => element.ownerDocument?.getElementById(element.id)?.focus();

function filter(store, element, ctx) {
  store.query = { ...store.query, [element.name]: element.value };
  return ctx.refresh().then(focusField(element));
}

export function createMemoryView() {
  const store = { query: freshQuery() };
  return { ...HEAD, load: load.bind(null, store), render, actions: { filter: filter.bind(null, store) } };
}

export default createMemoryView();
