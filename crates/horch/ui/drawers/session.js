import { contextSize, cumulativeCost, turnTokens } from '../charts.js';
import { colorClass, dateTime, duration, emptyState, esc, integer, money, projectNames, tipAttrs, title } from '../format.js';
import { badge } from '../tables.js';
import { taskDive } from '../views/agents.js';

const DASH = '—';
const NO_INVOCATION = 'No invocation row recorded (predates invocation logging)';

const load = (id, ctx, signal) => ctx.api.session(id, signal);

const rosterOf = ctx => ctx.snapshot?.filter_options?.teammates ?? [];
const knownProjects = ctx => ctx.snapshot?.filter_options?.projects ?? [];
const projectText = (ctx, path) => path ? projectNames([...knownProjects(ctx), path]).get(path) : null;
const text = value => esc(value || DASH);
const joined = parts => parts.filter(Boolean).join(' · ');

const viaText = s => joined([s.via, s.substitution_reason]);
const taskText = data => joined([taskIdOf(data), data.task?.title]);
const spawnState = invocation => invocation?.pool_state ? badge(invocation.pool_state) : DASH;
const unpricedTip = s => s.unpriced_events > 0 ? tipAttrs(`${integer(s.unpriced_events)} unpriced events are not in this cost`) : '';
const costHtml = s => `<span ${unpricedTip(s)}>${esc(money(s.cost_usd, s.unpriced_events))}</span>`;

const field = name => ({ session }) => text(session[name]);

const runOf = ({ session, task }) => session.run ?? task?.run;
const taskRunOf = ({ session, task }) => task?.run ?? session.run;
const taskIdOf = ({ session, task }) => task?.task_id ?? session.task_id;
const runLink = (attrs, label) => `<button class="text-button fact-link" data-action="open-run" ${attrs}>${esc(label)}</button>`;
const runAttr = run => `data-run="${esc(run)}"`;
const runHtml = data => runOf(data) ? runLink(runAttr(runOf(data)), runOf(data)) : DASH;
const taskLink = (data, label) => runLink(`${runAttr(taskRunOf(data))} data-task="${esc(taskIdOf(data))}"`, label);
const isLinkedTask = data => Boolean(taskRunOf(data) && taskIdOf(data));
const taskHtml = data => isLinkedTask(data) ? taskLink(data, taskText(data)) : text(taskText(data));

const FACTS = [
  ['Teammate', field('teammate')],
  ['Via', ({ session }) => text(viaText(session)), ({ session }) => Boolean(session.via)],
  ['Agent', field('agent')],
  ['Model', field('model')],
  ['Effort', field('effort')],
  ['Phase', field('phase')],
  ['Project', ({ session }, ctx) => text(projectText(ctx, session.project))],
  ['Run', runHtml],
  ['Plan', field('plan')],
  ['Task', taskHtml],
  ['Pool', field('pool')],
  ['Pool state at spawn', ({ invocation }) => spawnState(invocation)]
];

const TILES = [
  ['Status', s => text(title(s.status))],
  ['Total cost', costHtml],
  ['Duration', s => text(duration(s.minutes))],
  ['Started UTC', s => text(dateTime(s.started_at))]
];

const isShown = data => ([, , shown]) => !shown || shown(data);
const fact = (data, ctx) => ([name, html]) => `<div><dt>${esc(name)}</dt><dd>${html(data, ctx)}</dd></div>`;
const identity = (data, ctx) => `<dl class="drawer-facts">${FACTS.filter(isShown(data)).map(fact(data, ctx)).join('')}</dl>`;
const tile = s => ([name, html]) => `<div class="stat"><small>${esc(name)}</small><strong>${html(s)}</strong></div>`;
const summary = s => `<div class="card stats drawer-stats session-stats">${TILES.map(tile(s)).join('')}</div>`;

function head(s, roster) {
  const swatch = `<span class="swatch ${colorClass(s.teammate, roster)}"></span>`;
  const button = `<button class="text-button" data-teammate-drawer="${esc(s.teammate)}" aria-label="Open teammate ${esc(s.teammate)}">${swatch}${esc(s.role)}</button>`;
  return `<div class="drawer-head"><div><small class="drawer-eyebrow">Session detail</small><h2 id="drawer-title">${button}</h2></div><button data-close="drawer">Close</button></div>`;
}

const modeText = (value, row) => row.backfilled ? `${value} · backfilled` : value;

const invocationColumns = ctx => [
  { label: 'Time (UTC)', value: row => row.ts, format: dateTime },
  { label: 'Requested', value: row => row.requested },
  { label: 'Outcome', value: row => row.outcome, format: title },
  { label: 'Reason', value: row => row.reason },
  { label: 'Pool', value: row => row.pool },
  { label: 'Pool state', value: row => row.pool_state, html: badge },
  { label: 'Mode', value: row => row.mode, format: modeText },
  { label: 'Invoked by', value: row => row.by },
  { label: 'Project', value: row => projectText(ctx, row.project) },
  { label: 'Run', value: row => row.run },
  { label: 'Task', value: row => row.task },
  { label: 'Launch ms', value: row => row.launch_ms, format: integer }
];

const isBlank = value => value === null || value === undefined || value === '';
const plain = (column, value, row) => column.format ? column.format(value, row) : value;
const shownValue = (column, value, row) => isBlank(value) ? DASH : plain(column, value, row);
const recordValue = (column, row) => column.html ? column.html(column.value(row)) : esc(shownValue(column, column.value(row), row));
const recordEntry = row => column => `<div><dt>${esc(column.label)}</dt><dd>${recordValue(column, row)}</dd></div>`;
const recordList = (row, ctx) => `<dl class="kv invocation-record">${invocationColumns(ctx).map(recordEntry(row)).join('')}</dl>`;

const invocationRecord = (invocation, ctx) => invocation ? recordList(invocation, ctx) : emptyState(NO_INVOCATION);

const section = (name, content, aside = '') =>
  `<section class="card"><div class="section-head"><div><h2>${esc(name)}</h2></div>${aside}</div>${content}</section>`;

const costFigure = s => `<strong class="hero-figure">${costHtml(s)}</strong>`;
const isPlotted = turn => !turn.subagent && Number.isFinite(turn.context_tokens);
const lastPlotted = turns => turns.findLast(isPlotted)?.context_tokens ?? null;
const currentOf = (context, turns) => Number.isFinite(context?.current_tokens) ? context.current_tokens : lastPlotted(turns);
const thresholdText = context => Number.isFinite(context?.threshold) ? ` / ${integer(context.threshold)}` : '';
const readText = (current, context) => `${integer(current)}${thresholdText(context)} tokens`;
const contextText = (context, turns) => Number.isFinite(currentOf(context, turns)) ? readText(currentOf(context, turns), context) : 'Context unreadable';
const contextNote = (context, turns) => `<span class="note">${esc(contextText(context, turns))}</span>`;

function parts(data, ctx) {
  const turns = data.turns ?? [];
  return [
    head(data.session, rosterOf(ctx)),
    summary(data.session),
    identity(data, ctx),
    section('Tokens per turn', turnTokens(turns)),
    section('Cumulative cost', cumulativeCost(turns), costFigure(data.session)),
    section('Context size', contextSize(turns, data.context), contextNote(data.context, turns)),
    section('Invocation record', invocationRecord(data.invocation, ctx))
  ];
}

const render = (data, ctx) => parts(data, ctx).join('');

const openRun = (element, ctx) => ctx.navigateToRun({ run: element.dataset.run, dive: taskDive(element.dataset) });

export default { load, render, actions: { 'open-run': openRun } };
