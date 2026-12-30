import assert from 'node:assert/strict';
import { test } from 'node:test';
import * as state from '../ui/state.js';
import { createRunsView } from '../ui/views/runs.js';
import checkin from '../ui/views/runs/checkin.js';
import strip from '../ui/views/runs/strip.js';
import { assertCleanRender, fixture } from './runs-real-shape.test.mjs';

const HOSTILE = '<img src=x onerror=alert(1)>';
const HEADLINE_TEXT = '62 % done by work time (11/18 tasks) · 7 tasks left, about 9 worker-hours · lands in 2 h 10 to 3 h 40 · waits on you: 2';

const HEADLINE_TARGETS = ['checkin-card-3', 'checkin-card-3', 'checkin-time-to-land', 'checkin-card-1'];
const HEADLINE_KEYS = ['done_by_work_time', 'left', 'lands_in', 'waits_on_you'];
const headlinePartOf = texts => (key, index) => [key, { text: texts[index], target: HEADLINE_TARGETS[index] }];
const headlineOf = text => ({ text, ...Object.fromEntries(HEADLINE_KEYS.map(headlinePartOf(text.split(' · ')))) });

const fact = value => ({ recorded: true, value });
const unrecorded = reason => ({ recorded: false, reason });
const range = (p25, p50, p75) => ({ status: 'range', p25, p50, p75 });
const stage = (name, state) => ({ name, state });
const STAGES_BUILD = {
  current: 'build', is_pre_build: false,
  stages: [stage('brief', 'present'), stage('spec', 'present'), stage('tickets', 'present'), stage('build', 'active'), stage('PR', 'pending'), stage('merged', 'pending')]
};

const task = (id, state, extra = {}) => ({ id, label: id, seq: Number(id.slice(2)), title: `task ${id}`, kind: 'work', state, batch: 0, column: 'W1', group: null, ...extra });
const TASKS = [
  task('T-1', 'done'), task('T-2', 'done'), task('T-3', 'running', { column: 'W2', created_at: '2026-12-01T11:00:00Z' }),
  task('T-4', 'held', { column: 'W2', created_at: '2026-12-01T11:00:00Z' }), task('T-5', 'queued', { column: 'W3', group: 'G1', created_at: '2026-12-01T12:00:00Z' }),
  task('T-6', 'running', { column: 'W3', group: 'G1', created_at: '2026-12-01T12:00:00Z' })
];

const worker = (id, extra = {}) => ({ id, label: id, command: `horch ledger show ${id}`, title: `task ${id}`, state: 'running', role: 'frontend-developer-2', record_id: `rec-${id}`, worktree: `/repo/.worktrees/${id}`, note: `progress of ${id}`, note_age_s: 300, ...extra });
const stuckRow = (unblocker, ids, extra = {}) => ({ kind: 'blocked_by', unblocker, text: `waits on ${ids.join(', ')}`, tasks: ids, age_s: 1800, ...extra });

const CHECKIN = {
  needs_you: {
    held: [{ id: 'T-4', label: 'T-4', title: 'task T-4', held_kind: 'unlanded', reason: 'land conflict in CHANGELOG.md', age_s: 7500 }],
    open_operator_questions: unrecorded('QUESTION and answer events with mail_id are not recorded yet'),
    operator_gates: unrecorded('review gates are not recorded yet')
  },
  stuck: { rows: [stuckRow('operator', ['T-5'])], more_rows: 0, more_tasks: 0 },
  next_milestone: 'wave 2 landed · 3 of 4 done',
  actual_against_estimate: unrecorded('no Estimate line in tickets'),
  who_works: [worker('T-3'), { ...worker('G1', { title: 'fan-out G1' }), members: [worker('T-6')] }]
};

const TIME_TO_LAND = {
  target: 'pr_merged',
  task_work: fact(range(3600, 5400, 7200)),
  finish_tail: { run_gate: fact(range(600, 900, 1200)), ci: unrecorded('CI run duration is not recorded in the task ledger yet'), merge_wait: unrecorded('PR merge timestamp is not recorded in the task ledger yet') },
  expected_waiting: fact({ live_workers: 3, wait_reasons_recorded: false, source_label: 'from past runs', estimate: range(1200, 1800, 2400) }),
  total: { status: 'at_least', low_s: 7800, high_s: 13200 },
  text: {
    task_work: '1 h to 2 h', finish_tail: 'at least 10 m to 20 m', run_gate: '10 m to 20 m', ci: 'not recorded yet',
    merge_wait: 'not recorded yet', expected_waiting: '20 m to 40 m', total: 'at least 2 h 10 to 3 h 40'
  }
};

const BASE_BOARD = {
  generated_at: '2026-12-01T18:00:00Z', as_of: null,
  run: { slug: 'alpha', status: 'active', branch: 'fleet/alpha', started_at: '2026-12-01T10:00:00Z', ended_at: null },
  headline: headlineOf(HEADLINE_TEXT),
  stage_line: STAGES_BUILD, time_to_land: TIME_TO_LAND,
  milestones: [{ at: '2026-12-01T11:30:00Z', label: 'wave 1 landed' }],
  batches: [{ index: 0, label: '6 tasks queued', burst: true, tasks: TASKS.map(item => item.id) }],
  groups: [{ id: 'G1', title_pattern: 'fan-out G1', tasks: ['T-5', 'T-6'], column: 'W3' }],
  tasks: TASKS,
  verdicts: { checkin: CHECKIN }
};
const board = (extra = {}) => ({ ...BASE_BOARD, ...extra });

const AGENTS = [{ record_id: 'rec-T-3', pane_id: 'w2:p3', reachable: true }, { record_id: 'rec-T-6', pane_id: 'w2:p6', reachable: false }];
const part = (boardValue = board(), state = {}) => ({ board: boardValue, agents: AGENTS, state: { mode: 'checkin', board: 'verdict', as_of: '', dive: [], ...state } });
const rendered = (boardValue, state) => checkin.render(part(boardValue, state));

const PRE_BUILD = board({
  headline: headlineOf('not estimated · not estimated · not estimated · waits on you: 0'),
  stage_line: { current: 'tickets', is_pre_build: true, stages: [stage('brief', 'present'), stage('spec', 'present'), stage('tickets', 'present'), stage('build', 'pending'), stage('PR', 'pending'), stage('merged', 'pending')] },
  time_to_land: { ...TIME_TO_LAND, total: { status: 'not_estimated' }, text: { ...TIME_TO_LAND.text, total: 'not estimated' } },
  tasks: [], batches: [], groups: [], milestones: [],
  verdicts: { checkin: { ...CHECKIN, needs_you: { ...CHECKIN.needs_you, held: [] }, stuck: { rows: [], more_rows: 0, more_tasks: 0 }, who_works: [] } }
});

const LOCAL_CLOSED = board({
  run: { slug: 'solo', status: 'done', branch: null, started_at: '2026-12-01T10:00:00Z', ended_at: '2026-12-01T16:00:00Z' },
  headline: headlineOf('100 % done by work time (6/6 tasks) · 0 tasks left · closed · waits on you: 0'),
  stage_line: { current: 'closed', is_pre_build: false, stages: [stage('brief', 'not_found'), stage('spec', 'not_found'), stage('tickets', 'not_found'), stage('build', 'done'), stage('PR', 'not_applicable'), stage('closed', 'done')] },
  time_to_land: { ...TIME_TO_LAND, target: 'run_closed', finish_tail: { run_gate: fact(range(0, 0, 0)), ci: fact({ status: 'not_applicable' }), merge_wait: fact({ status: 'no_estimate', samples: 1 }) }, total: { status: 'landed' },
    text: { ...TIME_TO_LAND.text, run_gate: '0 s', ci: 'not applicable', merge_wait: 'no estimate', total: 'closed' } }
});

const HEADLINE_PART =/<button class="rb-headline-part" data-action="run-focus" data-target="([^"]+)">([^<]+)<\/button>/g;
const headlineParts = markup => [...markup.matchAll(HEADLINE_PART)].map(([, target, text]) => ({ target, text }));
const isFocusableIn = markup => id => new RegExp(`id="${id}"[^>]*tabindex="-1"`).test(markup);
const bannerOrder = markup => ['class="rb-stages"', 'id="checkin-headline"', 'id="checkin-card-1"'].map(needle => markup.indexOf(needle));
const renderedState = value => rendered(value, { as_of: value.as_of ?? '' });
const CHECKIN_STATES = [board(), PRE_BUILD, LOCAL_CLOSED, board({ as_of: '2026-12-01T14:00:00Z' })];
const targetOf = item => item.target;
const textOf = item => item.text;
const isBannerFirst = ([stages, headline, card]) => stages >= 0 && stages < headline && headline < card;

test('the headline renders 4 parts in order, each a button that focuses the card behind it', () => {
  const markup = rendered();
  assert.deepEqual(headlineParts(markup).map(targetOf), HEADLINE_TARGETS);
  assert.deepEqual(headlineParts(markup).map(textOf), HEADLINE_TEXT.split(' · '));
  assert.ok(HEADLINE_TARGETS.every(isFocusableIn(markup)));
});

test('the stage line and headline come before Card 1 in every Check-in state', () => {
  assert.deepEqual(CHECKIN_STATES.map(renderedState).map(bannerOrder).map(isBannerFirst), [true, true, true, true]);
});

test('the Map tab banner holds the stage line, the headline and the as-of slider', () => {
  const markup = checkin.banner(part(board(), { board: 'map' }));
  assert.match(markup, /class="rb-stages"/);
  assert.match(markup, /id="checkin-headline"/);
  assert.match(markup, /id="rb-asof"/);
  assert.doesNotMatch(markup, /id="checkin-card-1"/);
});

function recordCall(calls, name, options) {
  calls.push([name, options]);
}

const fakeCard = calls => ({ scrollIntoView: recordCall.bind(null, calls, 'scroll'), focus: recordCall.bind(null, calls, 'focus') });
const documentWith = (id, element) => ({ getElementById: wanted => wanted === id ? element : null });
const headlineButton = (target, doc) => ({ dataset: { target }, ownerDocument: doc });

test('a headline part click scrolls to and focuses its target card', () => {
  const calls = [];
  checkin.actions['run-focus'](headlineButton('checkin-time-to-land', documentWith('checkin-time-to-land', fakeCard(calls))));
  assert.deepEqual(calls, [['scroll', { block: 'start', behavior: 'smooth' }], ['focus', { preventScroll: true }]]);
});

test('a headline part click on the Map tab switches to the Verdict tab', () => {
  const changes = [];
  checkin.actions['run-focus'](headlineButton('checkin-card-1', documentWith('other', null)), recordingContext(changes));
  assert.deepEqual(changes, [[{ board: 'verdict' }, { push: true }]]);
});

test('the stage line marks the present stage and badges a pre-build run not estimated', () => {
  const active = rendered();
  assert.match(active, /<li class="rb-stage rb-stage-active" aria-current="step">build<\/li>/);
  const prebuild = rendered(PRE_BUILD);
  assert.match(prebuild, /<li class="rb-stage rb-stage-present" aria-current="step">tickets<\/li><li><span class="rb-pill rb-pill-dim">not estimated<\/span><\/li>/);
  assert.match(prebuild, /data-target="checkin-time-to-land">not estimated</);
});

test('a run without a plan folder dims brief, spec and tickets with the reason', () => {
  const markup = rendered(LOCAL_CLOSED);
  for (const name of ['brief', 'spec', 'tickets']) {
    assert.match(markup, new RegExp(`<li class="rb-stage rb-stage-not_found" data-tip="no plan folder found" tabindex="0">${name}</li>`));
  }
});

test('a local-only run ends its stage line with closed and its total with run closed', () => {
  const markup = rendered(LOCAL_CLOSED);
  assert.match(markup, /aria-current="step">closed<\/li>/);
  assert.match(markup, /<td class="rb-wrap">Total to run closed<\/td><td class="rb-num rb-wrap">closed<\/td>/);
  assert.match(markup, /<td class="rb-wrap">close wait<\/td><td class="rb-num rb-wrap">no estimate<\/td>/);
  assert.match(markup, /<td class="rb-wrap">CI<\/td><td class="rb-num rb-wrap">not applicable<\/td>/);
  assert.doesNotMatch(markup, /merge wait/);
});

test('the time in each run state follows the stage line with the text of the server', () => {
  const time_in_state = fact([
    { state: 'working', label: 'working', duration_s: 4200, text: '1 h 10' },
    { state: 'waiting_on_merge', label: 'waiting for the merge', duration_s: 7200, text: '2 h' }
  ]);
  const markup = rendered(board({ time_in_state }));
  assert.match(markup, /<\/ol><p class="note" id="checkin-time-in-state">Time in each run state: working <span class="rb-dur">1 h 10<\/span> · waiting for the merge <span class="rb-dur">2 h<\/span><\/p>/);
});

test('a run without run state records says the time in each run state is not recorded', () => {
  const markup = rendered(board({ time_in_state: unrecorded('run states are not recorded for this run') }));
  assert.match(markup, /Time in each run state: <span class="rb-nr"[^>]*>not recorded yet<\/span>/);
});

test('a stage whose state is not recorded says so', () => {
  const stages = { ...STAGES_BUILD, current: 'PR', stages: [...STAGES_BUILD.stages.slice(0, 5), stage('merged', 'not_recorded')] };
  assert.match(rendered(board({ stage_line: stages })), /<li class="rb-stage rb-stage-not_recorded">merged <span class="rb-nr"[^>]*>not recorded yet<\/span><\/li>/);
});

const plainDurations = html => html.replace(/<span class="rb-dur">([^<]*)<\/span>/g, '$1');

test('the time-to-land table shows 3 parts, the finish tail sub-rows and a partial total', () => {
  const markup = plainDurations(rendered());
  assert.match(markup, /<table class="rb-table rb-ttl" id="checkin-time-to-land" tabindex="-1"/);
  assert.match(markup, /<td class="rb-wrap">1\. Task work \(critical path\)<\/td><td class="rb-num rb-wrap">1 h to 2 h<\/td>/);
  assert.match(markup, /<td class="rb-wrap">2\. Finish tail<\/td>/);
  assert.match(markup, /<td class="rb-wrap">run gate<\/td><td class="rb-num rb-wrap">10 m to 20 m<\/td>/);
  assert.match(markup, /<td class="rb-wrap">CI<\/td><td class="rb-num rb-wrap"><span class="rb-nr" data-tip="CI run duration is not recorded in the task ledger yet" tabindex="0">not recorded yet<\/span><\/td>/);
  assert.match(markup, /<td class="rb-wrap">merge wait<\/td>/);
  assert.match(markup, /<td class="rb-wrap">Total to PR merged<\/td><td class="rb-num rb-wrap">at least 2 h 10 to 3 h 40<\/td>/);
});

test('expected waiting names the live workers and carries from past runs while wait reasons are not recorded', () => {
  const markup = plainDurations(rendered());
  assert.match(markup, /<td class="rb-wrap">3\. Expected waiting \(3 live workers\) <span class="rb-pill rb-pill-past"[^>]*>from past runs<\/span><\/td><td class="rb-num rb-wrap">20 m to 40 m<\/td>/);
  const recorded = { ...TIME_TO_LAND, expected_waiting: fact({ ...TIME_TO_LAND.expected_waiting.value, wait_reasons_recorded: true }) };
  assert.doesNotMatch(rendered(board({ time_to_land: recorded })), /from past runs/);
});

test('a time-to-land total with no known part says no estimate', () => {
  const none = { ...TIME_TO_LAND, total: { status: 'no_estimate' }, text: { ...TIME_TO_LAND.text, total: 'no estimate' } };
  assert.match(rendered(board({ time_to_land: none })), /<td class="rb-wrap">Total to PR merged<\/td><td class="rb-num rb-wrap">no estimate<\/td>/);
});

test('Card 1 lists held tasks with age and shows unrecorded questions and gates with their reasons', () => {
  const markup = rendered();
  assert.match(markup, /<button class="rb-linkable" data-action="run-dive" data-dive="task:T-4"><span class="rb-what">T-4 task T-4<span class="rb-why">unlanded · land conflict in CHANGELOG\.md<\/span><\/span><span class="rb-v">2 h 05<\/span><\/button>/);
  assert.match(markup, /Questions<span class="rb-why">open questions to you<\/span><\/span><span class="rb-nr" data-tip="QUESTION and answer events with mail_id are not recorded yet" tabindex="0">not recorded yet<\/span>/);
  assert.match(markup, /Gates<span class="rb-why">review, PR merge and install approvals<\/span><\/span><span class="rb-nr" data-tip="review gates are not recorded yet" tabindex="0">not recorded yet<\/span>/);
});

test('Card 2 shows its rows with the blameless unblocker and the overflow line', () => {
  const rows = ['operator', 'orchestrator', 'capacity', 'dependency', 'capacity or orchestrator'].map((who, index) => stuckRow(who, [`T-${index + 10}`]));
  const markup = rendered(board({ verdicts: { checkin: { ...CHECKIN, stuck: { rows, more_rows: 3, more_tasks: 7 } } } }));
  assert.match(markup, /<span class="rb-who rb-who-capacity-or-orchestrator">capacity or orchestrator<\/span>/);
  assert.match(markup, /<span class="rb-who rb-who-operator">operator<\/span>/);
  assert.match(markup, /<p class="rb-more">\+3 more rows, 7 tasks<\/p>/);
  assert.match(markup, /data-dive="task:T-10"/);
});

test('Card 2 says nothing is stuck when it has no rows', () => {
  assert.match(rendered(PRE_BUILD), /Nothing is stuck or blocked\./);
  assert.doesNotMatch(rendered(PRE_BUILD), /rb-more/);
});

test('Card 3 counts tasks, keeps worker-hours apart from wall time and shows the next milestone', () => {
  const markup = rendered();
  assert.match(markup, /<strong>2<\/strong><small>done<\/small>/);
  assert.match(markup, /<strong>2<\/strong><small>running<\/small>/);
  assert.match(markup, /<strong>1<\/strong><small>queued<\/small>/);
  assert.match(markup, /<strong>1<\/strong><small>held<\/small>/);
  assert.match(markup, /Worker-hours left \(effort, not wall time\)<\/dt><dd>7 tasks left, about 9 worker-hours<\/dd>/);
  assert.match(markup, /Next milestone<\/dt><dd>wave 2 landed · 3 of 4 done<\/dd>/);
  assert.match(markup, /Actual against estimate<\/dt><dd><span class="rb-nr" data-tip="no Estimate line in tickets" tabindex="0">not recorded yet<\/span><\/dd>/);
});

test('Card 4 folds a fan-out into an expandable group row and hides its members', () => {
  const markup = rendered();
  assert.match(markup, /<tr class="rb-group"><td><button class="rb-link" data-action="run-fanout" data-group="G1" aria-expanded="false"><span aria-hidden="true">▸<\/span> G1 · 1 task<\/button>/);
  assert.match(markup, /<tr class="rb-member" data-member-of="G1" hidden>/);
  assert.match(markup, /<span class="rb-why"><span class="rb-seg">\/<\/span><wbr><span class="rb-seg">repo\/<\/span><wbr><span class="rb-seg">\.worktrees\/<\/span><wbr><span class="rb-seg">T-3<\/span><\/span>/);
  assert.match(markup, /T-3 task T-3<\/button><span class="rb-why">frontend-developer-2<\/span>/);
  assert.match(markup, /progress of T-3 <span class="meta">5 m ago<\/span>/);
});

const memberRow = group => ({ hidden: true, dataset: { memberOf: group } });

function setAttributeOn(target, name, value) {
  target.attributes[name] = value;
}

const returnValue = value => value;
const tableBodyOf = rows => ({ querySelectorAll: returnValue.bind(null, rows) });

function fanOutButton(group, rows) {
  const button = { dataset: { group }, attributes: {}, firstElementChild: { textContent: '▸' }, closest: returnValue.bind(null, tableBodyOf(rows)) };
  button.setAttribute = setAttributeOn.bind(null, button);
  return button;
}

const fanOutState = (button, rows) => ({ expanded: button.attributes['aria-expanded'], glyph: button.firstElementChild.textContent, hidden: rows.map(row => row.hidden) });

test('expanding a fan-out shows only its own members and keeps them open on the next render', () => {
  const rows = [memberRow('G1'), memberRow('G2')];
  const button = fanOutButton('G1', rows);
  checkin.actions['run-fanout'](button);
  assert.deepEqual(fanOutState(button, rows), { expanded: 'true', glyph: '▾', hidden: [false, true] });
  assert.match(rendered(), /aria-expanded="true"><span aria-hidden="true">▾<\/span> G1 · 1 task/);
  assert.match(rendered(), /<tr class="rb-member" data-member-of="G1">/);
  checkin.actions['run-fanout'](button);
});

test('collapsing a fan-out hides its members again', () => {
  const rows = [memberRow('G1')];
  const button = fanOutButton('G1', rows);
  checkin.actions['run-fanout'](button);
  checkin.actions['run-fanout'](button);
  assert.deepEqual(fanOutState(button, rows), { expanded: 'false', glyph: '▸', hidden: [true] });
});

test('Card 4 offers Jump only for a reachable pane and Copy for every task', () => {
  const markup = rendered();
  assert.match(markup, /data-action="run-jump" data-record="rec-T-3" aria-label="Jump to pane w2:p3 in Herdr">Jump w2:p3<\/button>/);
  assert.doesNotMatch(markup, /data-record="rec-T-6"/);
  assert.match(markup, /data-tip="Pane w2:p6 is not open in the Herdr session of the collector"/);
  assert.match(markup, /data-copy="horch ledger show T-3"/);
  assert.match(markup, /data-copy="horch ledger show T-6"/);
});

const answerWith = value => () => Promise.resolve(value);
const noStorage = () => ({ getItem: () => null, setItem: () => undefined });
const liveBoardContext = agents => ({
  api: { runsList: answerWith(fixture('runs.json')), runBoard: answerWith(fixture('board-active.json')), runWorkflow: answerWith({ workflows: [], nodes: [], edges: [] }), agents },
  storage: noStorage(), state: state.decode('?view=runs'), navigateToRun: () => undefined, setRuns: () => undefined
});

async function liveMarkup(agents) {
  const view = createRunsView();
  const ctx = liveBoardContext(agents);
  return view.render(await view.load(ctx), ctx);
}

const panesDown = () => Promise.reject(new Error('the collector did not answer'));

test('a failed request for the live panes says not known, never that a worker has no pane', async () => {
  const markup = await liveMarkup(panesDown);
  assert.match(markup, /data-tip="The request for the live panes failed" tabindex="0">not known</);
  assert.doesNotMatch(markup, /No live pane/);
});

test('an answered request with no pane for a worker still says it has no live pane', async () => {
  assert.match(await liveMarkup(answerWith({ rows: [] })), /No live pane for this worker/);
});

const sharing = (id, group, count) =>worker(id, { worktree_group: group, group_worker_count: count });
const rowsOf = markup => sectionFrom(markup, 'checkin-card-4').split('<tr').slice(2);
const sectionFrom = (markup, id) => markup.slice(markup.indexOf(`id="${id}"`));
const groupBadges = row => [...row.matchAll(/<span class="rb-pill"[^>]*>([^<]*)<\/span>/g)].map(([, text]) => text);
const sharedBoard = rows => board({ verdicts: { checkin: { ...CHECKIN, who_works: rows } } });

test('Card 4 badges each worker of a shared worktree with its group and worker count, and no other worker', () => {
  const rows = rowsOf(rendered(sharedBoard([sharing('T-3', 'ui', 2), sharing('T-6', 'ui', 2), sharing('T-7', 'docs', 1), worker('T-8')])));
  assert.deepEqual(rows.map(groupBadges), [['G-ui · 2 workers'], ['G-ui · 2 workers'], ['G-docs · 1 worker'], []]);
});

test('a worker of a shared worktree keeps its task link, Jump and Copy', () => {
  const [row] = rowsOf(rendered(sharedBoard([sharing('T-3', 'ui', 2)])));
  assert.match(row, /data-action="run-dive" data-dive="task:T-3"/);
  assert.match(row, /data-action="run-jump" data-record="rec-T-3"/);
  assert.match(row, /data-copy="horch ledger show T-3"/);
});

test('a fan-out member of a shared worktree carries the badge too', () => {
  const fanOut = { ...worker('G1'), members: [sharing('T-6', 'ui', 3)] };
  assert.deepEqual(rowsOf(rendered(sharedBoard([fanOut]))).map(groupBadges), [[], ['G-ui · 3 workers']]);
});

test('Card 4 badges the shared worktree of the real board JSON without an inline style', () => {
  const markup = assertCleanRender(realCheckin);
  assert.deepEqual(rowsOf(markup).flatMap(groupBadges), ['G-ui · 1 worker']);
  assert.doesNotMatch(markup, /\sstyle=/);
});

test('the as-of slider spans the run, reflects the replay time and offers Live', () => {
  const live = rendered();
  assert.match(live, /<input id="rb-asof" type="range" min="1796119200" max="1796148000" step="60" value="1796148000" data-action="run-asof" aria-label="As of"/);
  assert.match(live, /<button class="rb-small" data-action="run-live" disabled>Live<\/button>/);
  const replay = rendered(board({ as_of: '2026-12-01T14:00:00Z' }), { as_of: '2026-12-01T14:00:00Z' });
  assert.match(replay, /value="1796133600"/);
  assert.match(replay, /<output for="rb-asof">2026-12-01 14:00 UTC<\/output>/);
  assert.match(replay, /<button class="rb-small" data-action="run-live">Live<\/button>/);
});

test('a closed run ends the as-of slider at its end time', () => {
  assert.match(rendered(LOCAL_CLOSED), /min="1796119200" max="1796140800"/);
});

function recordChange(changes, ...args) {
  changes.push(args);
}

function recordingContext(changes) {
  return { setRuns: recordChange.bind(null, changes) };
}

const sliderAt = (seconds, output) => ({ value: String(seconds), parentElement: { querySelector: () => output } });

function scrubTwice(timers, ctx, output) {
  checkin.actions['run-asof'](sliderAt(1796126400, output), ctx);
  timers.tick(60);
  checkin.actions['run-asof'](sliderAt(1796133600, output), ctx);
}

test('scrubbing the as-of slider shows the time at once and sets the URL once after a 120 ms pause', t => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const changes = [];
  const output = { textContent: '' };
  scrubTwice(t.mock.timers, recordingContext(changes), output);
  t.mock.timers.tick(119);
  assert.deepEqual({ shown: output.textContent, changes }, { shown: '2026-12-01 14:00 UTC', changes: [] });
  t.mock.timers.tick(1);
  assert.deepEqual(changes, [[{ as_of: '2026-12-01T14:00:00Z' }]]);
});

test('Live clears the replay time', () => {
  const changes = [];
  checkin.actions['run-live']({}, recordingContext(changes));
  assert.deepEqual(changes, [[{ as_of: '' }]]);
});

test('the Verdict tab puts the flow strip above Card 4', () => {
  const markup = rendered();
  assert.ok(markup.indexOf('aria-label="Flow strip of the run"') > 0);
  assert.ok(markup.indexOf('aria-label="Flow strip of the run"') < markup.indexOf('id="checkin-card-4"'));
});

test('the flow strip draws 1 column per batch and wave with 1 clickable mark per task or fan-out', () => {
  const markup = strip.render(part());
  assert.match(markup, /<svg class="rb-svg" viewBox="0 0 960 100" role="group" aria-label="Flow strip of the run">/);
  assert.equal((markup.match(/class="rb-strip-col"/g) ?? []).length, 3);
  assert.match(markup, /<g data-action="run-dive" data-dive="task:T-3" tabindex="0" role="button" aria-label="T-3 task T-3 · running">/);
  assert.match(markup, /<g data-action="run-dive" data-dive="group:G1" tabindex="0" role="button" aria-label="G1 fan-out G1 · 2 tasks · running">/);
  assert.equal((markup.match(/data-dive="task:T-5"/g) ?? []).length, 0);
  assert.match(markup, /class="rb-hit rb-fill-held"/);
});

test('the flow strip plots milestones and the as-of marker, dimming milestones after it', () => {
  const later = board({ as_of: '2026-12-01T11:15:00Z', milestones: [{ at: '2026-12-01T11:30:00Z', label: 'wave 1 landed' }] });
  const markup = strip.render(part(later, { as_of: later.as_of }));
  assert.match(markup, /<g class="rb-ms-chip rb-dim" tabindex="0" role="img" aria-label="wave 1 landed"><title>12-01 11:30 wave 1 landed<\/title>/);
  assert.match(markup, /<line class="rb-asof-line"/);
  assert.match(markup, /as of 11:15/);
  assert.doesNotMatch(strip.render(part()), /rb-ms-chip rb-dim/);
});

test('the live flow strip shows an as-of marker at the generated time', () => {
  assert.match(strip.render(part()), /<line class="rb-asof-line"[^>]*\/><text [^>]*>as of 18:00<\/text>/);
});

const milestoneLineX = markup => [...markup.matchAll(/<line class="rb-ms-line[^"]*" x1="([\d.]+)"/g)].map(([, x]) => Number(x));

test('each wave milestone sits at the right edge of its wave column', () => {
  const waves = board({ milestones: [{ at: '2026-12-01T11:30:00Z', label: 'wave 1 landed' }, { at: '2026-12-01T12:30:00Z', label: 'wave 2 landed' }] });
  assert.deepEqual(milestoneLineX(strip.render(part(waves))), [325.3, 634.7]);
});

test('a milestone that is not a wave sits at the last wave milestone before it', () => {
  const mixed = board({ milestones: [{ at: '2026-12-01T09:00:00Z', label: 'run created' }, { at: '2026-12-01T11:30:00Z', label: 'wave 1 landed' }, { at: '2026-12-01T11:40:00Z', label: 'PR opened' }] });
  assert.deepEqual(milestoneLineX(strip.render(part(mixed))), [16, 325.3]);
});

test('the flow strip is empty for a run with no tasks', () => {
  assert.equal(strip.render(part(PRE_BUILD)), '');
});

test('Check-in survives a board that carries only the run header, headline, stage line and tasks', () => {
  const minimal = { run: { slug: 'alpha', status: 'active' }, headline: { text: 'x' }, stage_line: STAGES_BUILD, tasks: [task('T-1', 'running')] };
  const markup = rendered(minimal);
  assert.match(markup, /id="checkin-card-1"/);
  assert.match(markup, /id="checkin-card-4"/);
});

const HOSTILE_CHECKIN = {
  needs_you: { held: [{ id: 'T-9', title: HOSTILE, held_kind: 'operator_hold', reason: HOSTILE, age_s: 60 }], open_operator_questions: fact([{ text: HOSTILE, age_s: 60, age_text: '1 m' }]), operator_gates: unrecorded(HOSTILE) },
  stuck: { rows: [stuckRow(HOSTILE, ['T-9'], { text: HOSTILE })], more_rows: 0, more_tasks: 0 },
  next_milestone: HOSTILE, actual_against_estimate: unrecorded(HOSTILE),
  who_works: [worker('T-9', { worktree_group: HOSTILE, group_worker_count: 2, title: HOSTILE, role: HOSTILE, note: HOSTILE, worktree: HOSTILE })]
};
const HOSTILE_BOARD = board({
  headline: { text: `${HOSTILE} · b · c · d` },
  stage_line: { ...STAGES_BUILD, current: HOSTILE, stages: [stage(HOSTILE, 'present')] },
  tasks: [task('T-9', 'running', { title: HOSTILE, column: HOSTILE })], batches: [{ index: 0, label: HOSTILE, tasks: ['T-9'] }], groups: [],
  milestones: [{ at: '2026-12-01T11:30:00Z', label: HOSTILE }],
  time_to_land: { ...TIME_TO_LAND, finish_tail: { ...TIME_TO_LAND.finish_tail, ci: unrecorded(HOSTILE) } },
  verdicts: { checkin: HOSTILE_CHECKIN }
});

test('hostile text from the task ledger is escaped everywhere', () => {
  const markup = rendered(HOSTILE_BOARD) + strip.render(part(HOSTILE_BOARD));
  assert.doesNotMatch(markup, /<img/);
  assert.match(markup, /&lt;img src=x onerror=alert\(1\)&gt;/);
});

const REAL_ACTIVE = fixture('board-active.json');
const UUID = /[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/;
const realCheckin = () => checkin.render(part(REAL_ACTIVE));
const visibleText = markup => markup.replace(/<[^>]*>/g, ' ');
const realHeadline = key => REAL_ACTIVE.headline[key];

test('Check-in renders the real board JSON clean', () => {
  assertCleanRender(realCheckin);
});

test('the headline prints the 4 part texts that the server sends, each with its own target', () => {
  const parts = headlineParts(realCheckin());
  assert.deepEqual(parts.map(textOf), HEADLINE_KEYS.map(realHeadline).map(textOf));
  assert.deepEqual(parts.map(targetOf), HEADLINE_KEYS.map(realHeadline).map(targetOf));
});

test('the time-to-land table prints the duration text of the server and does not round again', () => {
  const markup = plainDurations(realCheckin());
  assert.match(markup, new RegExp(`Total to [^<]+</td><td class="rb-num rb-wrap">${REAL_ACTIVE.time_to_land.text.total}</td>`));
  assert.match(markup, new RegExp(`Task work \\(critical path\\)</td><td class="rb-num rb-wrap">${REAL_ACTIVE.time_to_land.text.task_work}</td>`));
});

test('Check-in and the flow strip show task labels, never a task UUID', () => {
  const markup = realCheckin();
  assert.doesNotMatch(visibleText(markup), UUID);
  assert.doesNotMatch(markup, /<title>[^<]*[0-9a-f]{8}-[0-9a-f]{4}-/);
  assert.match(markup, /data-copy="horch ledger show T-8"/);
});

test('the flow strip of the real board places the wave milestones apart and shows the as-of marker', () => {
  const markup = strip.render(part(REAL_ACTIVE));
  assert.ok(new Set(milestoneLineX(markup)).size >= 3, markup);
  assert.match(markup, /as of 15:30/);
});

const asOfLineX = markup => Number(markup.match(/<line class="rb-asof-line" x1="([\d.]+)"/)[1]);

test('the live as-of marker sits at the right end of the flow strip', () => {
  assert.equal(asOfLineX(strip.render(part())), 944);
  assert.equal(asOfLineX(strip.render(part(REAL_ACTIVE))), 944);
});

test('a past as-of marker sits at its time on the flow strip', () => {
  const past = board({ as_of: '2026-12-01T11:45:00Z' });
  assert.equal(asOfLineX(strip.render(part(past, { as_of: past.as_of }))), 325.3);
});

test('the stage line of a run with no plan folder says no plan folder found', () => {
  const noFolder = board({ ...LOCAL_CLOSED, plan_folder: unrecorded('no plan folder found for run `solo`') });
  assert.match(visibleText(rendered(noFolder)), /no plan folder found/);
  assert.doesNotMatch(visibleText(rendered(board({ plan_folder: fact({ plan_dir: '/repo/ai_docs/plans/alpha' }) }))), /no plan folder found/);
});

test('a replay headline says replay and its as-of time, and a live headline does not', () => {
  const replay = rendered(board({ as_of: '2026-12-01T14:00:00Z' }), { as_of: '2026-12-01T14:00:00Z' });
  const headlineOfMarkup = markup => markup.match(/<p class="rb-headline"[\s\S]*?<\/p>/)[0];
  assert.match(headlineOfMarkup(replay), /<span class="rb-pill rb-pill-past" role="status">replay · as of 2026-12-01 14:00 UTC<\/span>/);
  assert.doesNotMatch(headlineOfMarkup(rendered()), /replay/);
});

test('the Stuck card names its still rows in m, never in min', () => {
  const still = stuckRow('orchestrator', ['T-3'], { kind: 'still', text: 'no progress for 12 m' });
  const markup = rendered(board({ verdicts: { checkin: { ...CHECKIN, stuck: { rows: [still], more_rows: 0, more_tasks: 0 } } } }));
  assert.match(markup, /no progress for 10 m or more/);
  assert.doesNotMatch(markup, /\d min\b|min or more/);
});

test('Card 3 keeps each duration of a range on 1 line', () => {
  const ttl = { ...TIME_TO_LAND, text: { ...TIME_TO_LAND.text, total: 'at least 13 m to 1 h 34' } };
  const total = rendered(board({ time_to_land: ttl })).match(/<tr class="rb-total">[\s\S]*?<\/tr>/)[0];
  assert.match(total, /at least <span class="rb-dur">13 m<\/span> to <span class="rb-dur">1 h 34<\/span>/);
});

const runOf = seconds => board({ run: { ...BASE_BOARD.run, started_at: '2026-12-01T17:00:00Z', ended_at: new Date(Date.parse('2026-12-01T17:00:00Z') + seconds * 1000).toISOString() } });
const sliderStep = markup => Number(markup.match(/id="rb-asof"[^>]* step="(\d+)"/)[1]);

const stepOfRun = seconds => sliderStep(rendered(runOf(seconds)));

test('the as-of slider step fits the length of the run, so the live end of a short run is at the right end', () => {
  assert.deepEqual([0, 23, 1500, 28800].map(stepOfRun), [1, 1, 15, 60]);
});

test('the tooltip of a flow strip column with 1 task says 1 task', () => {
  const markup = strip.render(part(board({ tasks: TASKS.slice(0, 1) })));
  assert.match(markup, /column W1: 1 task</);
});
