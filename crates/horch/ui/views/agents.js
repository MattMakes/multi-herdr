import { clock, colorClass, duration, esc, knownTime, money, pageHeading, projectNames } from '../format.js';
import { matchesFilters } from '../live.js';
import { table } from '../tables.js';

const HEAD = { title: 'Agents', intro: 'Every live pane, grouped by what it needs from you. Jump to one in Herdr.' };
const MINUTE = 60000;
const DASH = '—';
const GROUPS = [
  ['needs_input', 'Needs input', 'tight', 'need input'],
  ['working', 'Working', 'cooling', 'working'],
  ['idle', 'Idle', 'muted', 'idle'],
  ['finished', 'Finished', 'ok', 'finished']
];
const STATUS_TEXT = {
  blocked: 'Waiting at an approval or a question',
  working: 'Working',
  idle: 'At the prompt',
  done: 'At the prompt, not seen yet'
};
const NO_PANE = 'This session recorded no pane';
const EMPTY = 'No live panes. A pane shows here while its agent runs.';

const rosterOf = ctx => ctx.snapshot?.filter_options?.teammates ?? [];
const knownProjects = ctx => ctx.snapshot?.filter_options?.projects ?? [];
const rowsOf = (data, ctx) => (data?.rows ?? []).filter(row => matchesFilters(row, ctx.state.filters));
const inState = (rows, state) => rows.filter(row => row.state === state);

const minutesSince = (text, now) => (now - knownTime(text)) / MINUTE;
const ageText = (text, now) => duration(minutesSince(text, now));
const lastEventText = (text, now) => text ? `${ageText(text, now)} ago` : DASH;

const viaBadge = via => via ? ` <span class="badge" data-tip="Ran as ${esc(via)}">&gt;${esc(via)}</span>` : '';
const swatch = (name, roster) => `<span class="swatch ${colorClass(name, roster)}"></span>`;
const roleTip = row => [row.role, row.teammate, row.kind].filter(Boolean).join(' · ');
const roleCell = roster => (_, row) =>
  `<button class="text-button" data-session="${esc(row.record_id)}" aria-label="Open session ${esc(row.role)}">${swatch(row.teammate, roster)}<span class="clip clip-wide" data-tip="${esc(roleTip(row))}">${esc(row.role)}</span></button>${viaBadge(row.via)}`;

const statusText = row => STATUS_TEXT[row.agent_status] ?? '';
const statusLine = row => statusText(row) ? `<small class="agent-status">${esc(statusText(row))}</small>` : '';
const taskChip = row =>
  `<button class="run-chip" data-action="open-run" data-run="${esc(row.run)}" data-task="${esc(row.task_id)}" aria-label="Open task ${esc(row.task_id)} of run ${esc(row.run)} on Runs">${esc(row.task_id)}</button>`;
const runChip = row =>
  `<button class="run-chip" data-action="open-run" data-run="${esc(row.run)}" aria-label="Open run ${esc(row.run)} on Runs">${esc(row.run)}</button>`;
const isOrchestratorOfRun = row => row.kind === 'orchestrator' && Boolean(row.run);
const otherChip = row => isOrchestratorOfRun(row) ? runChip(row) : '';
const chipOf = row => row.run && row.task_id ? taskChip(row) : otherChip(row);
const taskCell = (_, row) =>
  `<span class="agent-task-line">${chipOf(row)}<span class="agent-task" data-tip="${esc(row.task_head)}">${esc(row.task_head || DASH)}</span></span>${statusLine(row)}`;

const unreachable = row => `Pane ${row.pane_id} is not open in the Herdr session of the collector`;
const noJumpTip = row => row.pane_id ? unreachable(row) : NO_PANE;
const noJump = row => `<span class="meta" data-tip="${esc(noJumpTip(row))}" tabindex="0">${esc(row.pane_id ?? DASH)}</span>`;
const jumpButton = row =>
  `<button class="jump" data-action="jump" data-record="${esc(row.record_id)}" aria-label="Jump to pane ${esc(row.pane_id)} in Herdr">${esc(row.pane_id)} ↗</button>`;
const jumpCell = (_, row) => row.reachable && row.pane_id ? jumpButton(row) : noJump(row);

const projectOf = names => row => names.get(row.project) ?? row.project ?? null;
const costText = (value, row) => money(value, row.unpriced_events);

const columns = (names, roster, now) => [
  { label: 'Session', value: row => row.role, html: roleCell(roster) },
  { label: 'Task', value: row => row.task_head, html: taskCell },
  { label: 'Project', value: projectOf(names), clip: true, tip: 'Project base name' },
  { label: 'Model', value: row => row.model, clip: true },
  { label: 'Cost', value: row => row.cost_usd, format: costText },
  { label: 'Age', value: row => minutesSince(row.started_at, now), format: duration, tip: 'Time since the session started' },
  { label: 'Last event', value: row => row.last_event_at, format: text => lastEventText(text, now) },
  { label: 'Pane', value: row => row.pane_id, html: jumpCell, tip: 'Focus this pane in Herdr' }
];

const tableId = state => `agents ${state}`;

const rowProject = row => row.project;
const namesOf = (rows, ctx) => projectNames([...knownProjects(ctx), ...rows.map(rowProject).filter(Boolean)]);
const sortOf = (state, ctx) => ({ sort: ctx.state.sorts?.[tableId(state)] });
const groupTable = (state, rows, ctx, now) => table(tableId(state), columns(namesOf(rows, ctx), rosterOf(ctx), now), rows, sortOf(state, ctx));
const groupHead = (title, tone, count) =>
  `<div class="section-head"><h2><span class="swatch swatch-${tone}"></span>${esc(title)} · ${count}</h2></div>`;

function group([state, title, tone], rows, ctx, now) {
  return `<section class="card agent-group" data-group="${state}">${groupHead(title, tone, rows.length)}${groupTable(state, rows, ctx, now)}</section>`;
}

const groupOf = (rows, ctx, now) => entry => inState(rows, entry[0]).length ? group(entry, inState(rows, entry[0]), ctx, now) : '';
const countText = rows => ([state, , tone, words]) => `<span class="swatch-${tone}">${inState(rows, state).length} ${words}</span>`;
const summary = rows => `<p class="agent-summary" role="status">${GROUPS.map(countText(rows)).join(' · ')}</p>`;
const hiddenText = count => `The filters hide ${count} live pane${count === 1 ? '' : 's'}.`;
const emptyText = data => data?.rows?.length ? hiddenText(data.rows.length) : EMPTY;
const emptyCard = text => `<section class="card"><p class="note">${esc(text)}</p></section>`;
const groups = (data, ctx, now) => rowsOf(data, ctx).length ? GROUPS.map(groupOf(rowsOf(data, ctx), ctx, now)).join('') : emptyCard(emptyText(data));

const rowsPart = (data, ctx, now) => `${summary(rowsOf(data, ctx))}<div class="stack">${groups(data, ctx, now)}</div>`;
const staleNote = readAt => `<p class="form-error" role="status">Could not refresh: the present state is not known. Last read at ${clock(readAt)}Z.</p>`;
const staleRows = (data, ctx, now) => rowsOf(data, ctx).length ? `<div>${rowsPart(data, ctx, now)}</div>` : '';
const staleBody = (store, data, ctx, now) => `<div class="stack">${staleNote(store.readAt)}${staleRows(data, ctx, now)}</div>`;
const body = (store, data, ctx, now) => store.stale ? staleBody(store, data, ctx, now) : rowsPart(data, ctx, now);

const keepRead = (store, data) => Object.assign(store, { data, readAt: Date.now(), stale: false });

async function load(store, { api }, signal) {
  store.seq += 1;
  keepRead(store, await api.agents(signal));
  return store.data;
}

function render(store, data, ctx) {
  store.markup = body(store, store.data ?? data, ctx, Date.now());
  return `${pageHeading(HEAD.title, HEAD.intro)}<div data-part="agents">${store.markup}</div>`;
}

const focusedRecord = box => box.ownerDocument?.activeElement?.closest?.('[data-part="agents"] [data-record]')?.dataset.record;
const refocus = (box, record) => record && box.querySelector(`[data-record="${CSS.escape(record)}"]`)?.focus({ preventScroll: true });

const changed = (store, box, markup) => box && markup !== store.markup;

function rewrite(store, box, markup) {
  if (!changed(store, box, markup)) return;
  const record = focusedRecord(box);
  store.markup = markup;
  box.innerHTML = markup;
  refocus(box, record);
}

function repaint(store, ctx, root) {
  const box = root.querySelector('[data-part="agents"]');
  rewrite(store, box, body(store, store.data, ctx, Date.now()));
}

function show(store, seq, ctx, root, data) {
  if (seq !== store.seq) return;
  keepRead(store, data);
  repaint(store, ctx, root);
}

function showFailed(store, seq, ctx, root) {
  if (seq !== store.seq) return;
  store.stale = true;
  repaint(store, ctx, root);
}

function live(store, ctx, root) {
  store.seq += 1;
  return ctx.api.agents().then(show.bind(null, store, store.seq, ctx, root), showFailed.bind(null, store, store.seq, ctx, root));
}

const jumped = (ctx, answer) => ctx.toast(`Herdr focused pane ${answer.pane_id}. Switch to your terminal window.`);
const jumpFailed = (ctx, error) => ctx.toast(`Jump failed: ${error.message}`);
const jump = (element, ctx) =>
  ctx.api.focus({ record_id: element.dataset.record }).then(jumped.bind(null, ctx), jumpFailed.bind(null, ctx));

const diveOf = dataset => dataset.task ? [`task:${dataset.task}`] : [];
const openRun = (element, ctx) => ctx.navigateToRun({ run: element.dataset.run, mode: 'checkin', dive: diveOf(element.dataset) });

export function createAgentsView() {
  const store = { data: null, markup: '', seq: 0, readAt: null, stale: false };
  return {
    ...HEAD,
    load: load.bind(null, store),
    render: render.bind(null, store),
    live: live.bind(null, store),
    actions: { jump, 'open-run': openRun }
  };
}

export default createAgentsView();
