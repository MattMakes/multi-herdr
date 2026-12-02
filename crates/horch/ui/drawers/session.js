import { contextSize, cumulativeCost, turnTokens } from '../charts.js';
import { colorClass, dateTime, duration, emptyState, esc, integer, money, projectNames, tipAttrs, title } from '../format.js';
import { badge, table } from '../tables.js';

const DASH = '—';
const NO_INVOCATION = 'No invocation row recorded (predates invocation logging)';

const load = (id, ctx, signal) => ctx.api.session(id, signal);

const rosterOf = ctx => ctx.snapshot?.filter_options?.teammates ?? [];
const knownProjects = ctx => ctx.snapshot?.filter_options?.projects ?? [];
const projectText = (ctx, path) => path ? projectNames([...knownProjects(ctx), path]).get(path) : null;
const text = value => esc(value || DASH);
const joined = parts => parts.filter(Boolean).join(' · ');

const viaText = s => joined([s.via, s.substitution_reason]);
const taskText = (s, task) => joined([task?.task_id ?? s.task_id, task?.title]);
const spawnState = invocation => invocation?.pool_state ? badge(invocation.pool_state) : DASH;
const unpricedTip = s => s.unpriced_events > 0 ? tipAttrs(`${integer(s.unpriced_events)} unpriced events are not in this cost`) : '';
const costHtml = s => `<span ${unpricedTip(s)}>${esc(money(s.cost_usd, s.unpriced_events))}</span>`;

function facts(data, ctx) {
  const s = data.session;
  return [
    ['Teammate', text(s.teammate)],
    ...(s.via ? [['Via', text(viaText(s))]] : []),
    ['Agent', text(s.agent)],
    ['Model', text(s.model)],
    ['Effort', text(s.effort)],
    ['Phase', text(s.phase)],
    ['Project', text(projectText(ctx, s.project))],
    ['Run', text(s.run)],
    ['Plan', text(s.plan)],
    ['Task', text(taskText(s, data.task))],
    ['Pool', text(s.pool)],
    ['Pool state at spawn', spawnState(data.invocation)],
    ['Status', text(title(s.status))],
    ['Total cost', costHtml(s)],
    ['Started UTC', text(dateTime(s.started_at))],
    ['Duration', text(duration(s.minutes))]
  ];
}

const fact = ([name, html]) => `<div><dt>${esc(name)}</dt><dd>${html}</dd></div>`;
const identity = (data, ctx) => `<dl class="drawer-facts">${facts(data, ctx).map(fact).join('')}</dl>`;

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

const invocationRecord = (invocation, ctx) =>
  invocation ? table('invocation record', invocationColumns(ctx), [invocation]) : emptyState(NO_INVOCATION);

const section = (name, content, aside = '') =>
  `<section class="card"><div class="section-head"><div><h2>${esc(name)}</h2></div>${aside}</div>${content}</section>`;

const costFigure = s => `<strong class="hero-figure">${costHtml(s)}</strong>`;
const hasContext = context => Number.isFinite(context?.current_tokens);
const thresholdText = context => Number.isFinite(context.threshold) ? ` / ${integer(context.threshold)}` : '';
const contextText = context => hasContext(context) ? `${integer(context.current_tokens)}${thresholdText(context)} tokens` : 'Context unreadable';
const contextNote = context => `<span class="note">${esc(contextText(context))}</span>`;

function parts(data, ctx) {
  const turns = data.turns ?? [];
  return [
    head(data.session, rosterOf(ctx)),
    identity(data, ctx),
    section('Invocation record', invocationRecord(data.invocation, ctx)),
    section('Tokens per turn', turnTokens(turns)),
    section('Cumulative cost', cumulativeCost(turns), costFigure(data.session)),
    section('Context size', contextSize(turns, data.context), contextNote(data.context))
  ];
}

const render = (data, ctx) => parts(data, ctx).join('');

export default { load, render };
