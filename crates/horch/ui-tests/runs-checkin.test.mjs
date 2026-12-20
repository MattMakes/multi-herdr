import assert from 'node:assert/strict';
import { test } from 'node:test';
import checkin from '../ui/views/runs/checkin.js';
import strip from '../ui/views/runs/strip.js';

const HOSTILE = '<img src=x onerror=alert(1)>';
const HEADLINE_TEXT = '62 % done by work time (11/18 tasks) · 7 tasks left, about 9 worker-hours · lands in 2 h 10 to 3 h 40 · waits on you: 2';

const fact = value => ({ recorded: true, value });
const unrecorded = reason => ({ recorded: false, reason });
const range = (p25, p50, p75) => ({ status: 'range', p25, p50, p75 });
const stage = (name, state) => ({ name, state });
const STAGES_BUILD = {
  current: 'build', is_pre_build: false,
  stages: [stage('brief', 'present'), stage('spec', 'present'), stage('tickets', 'present'), stage('build', 'active'), stage('PR', 'pending'), stage('merged', 'pending')]
};

const task = (id, state, extra = {}) => ({ id, seq: Number(id.slice(2)), title: `task ${id}`, kind: 'work', state, batch: 0, column: 'W1', group: null, created_at: '2026-12-01T10:00:00Z', ...extra });
const TASKS = [
  task('T-1', 'done'), task('T-2', 'done'), task('T-3', 'running', { column: 'W2', created_at: '2026-12-01T11:00:00Z' }),
  task('T-4', 'held', { column: 'W2', created_at: '2026-12-01T11:00:00Z' }), task('T-5', 'queued', { column: 'W3', group: 'G1', created_at: '2026-12-01T12:00:00Z' }),
  task('T-6', 'running', { column: 'W3', group: 'G1', created_at: '2026-12-01T12:00:00Z' })
];

const worker = (id, extra = {}) => ({ id, title: `task ${id}`, state: 'running', role: 'frontend-developer-2', record_id: `rec-${id}`, worktree: `/repo/.worktrees/${id}`, note: `progress of ${id}`, note_age_s: 300, ...extra });
const stuckRow = (unblocker, ids, extra = {}) => ({ kind: 'blocked_by', unblocker, text: `waits on ${ids.join(', ')}`, tasks: ids, age_s: 1800, ...extra });

const CHECKIN = {
  needs_you: {
    held: [{ id: 'T-4', title: 'task T-4', held_kind: 'unlanded', reason: 'land conflict in CHANGELOG.md', age_s: 7500 }],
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
  total: { status: 'at_least', low_s: 7800, high_s: 13200 }
};

const board = (extra = {}) => ({
  generated_at: '2026-12-01T18:00:00Z', as_of: null,
  run: { slug: 'alpha', status: 'active', branch: 'fleet/alpha', started_at: '2026-12-01T10:00:00Z', ended_at: null },
  headline: { text: HEADLINE_TEXT, done: 11, total: 18 },
  stage_line: STAGES_BUILD, time_to_land: TIME_TO_LAND,
  milestones: [{ at: '2026-12-01T11:30:00Z', label: 'wave 1 landed' }],
  batches: [{ index: 0, label: '6 tasks queued', burst: true, tasks: TASKS.map(item => item.id) }],
  groups: [{ id: 'G1', title_pattern: 'fan-out G1', tasks: ['T-5', 'T-6'], column: 'W3' }],
  tasks: TASKS,
  verdicts: { checkin: CHECKIN },
  ...extra
});

const AGENTS = [{ record_id: 'rec-T-3', pane_id: 'w2:p3', reachable: true }, { record_id: 'rec-T-6', pane_id: 'w2:p6', reachable: false }];
const part = (boardValue = board(), state = {}) => ({ board: boardValue, agents: AGENTS, state: { mode: 'checkin', board: 'verdict', as_of: '', dive: [], ...state } });
const rendered = (boardValue, state) => checkin.render(part(boardValue, state));

const PRE_BUILD = board({
  headline: { text: 'not estimated · not estimated · not estimated · waits on you: 0', done: 0, total: 0 },
  stage_line: { current: 'tickets', is_pre_build: true, stages: [stage('brief', 'present'), stage('spec', 'present'), stage('tickets', 'present'), stage('build', 'pending'), stage('PR', 'pending'), stage('merged', 'pending')] },
  time_to_land: { ...TIME_TO_LAND, total: { status: 'not_estimated' } },
  tasks: [], batches: [], groups: [], milestones: [],
  verdicts: { checkin: { ...CHECKIN, needs_you: { ...CHECKIN.needs_you, held: [] }, stuck: { rows: [], more_rows: 0, more_tasks: 0 }, who_works: [] } }
});

const LOCAL_CLOSED = board({
  run: { slug: 'solo', status: 'done', branch: null, started_at: '2026-12-01T10:00:00Z', ended_at: '2026-12-01T16:00:00Z' },
  headline: { text: '100 % done by work time (6/6 tasks) · 0 tasks left · closed · waits on you: 0', done: 6, total: 6 },
  stage_line: { current: 'closed', is_pre_build: false, stages: [stage('brief', 'not_found'), stage('spec', 'not_found'), stage('tickets', 'not_found'), stage('build', 'done'), stage('PR', 'not_applicable'), stage('closed', 'done')] },
  time_to_land: { ...TIME_TO_LAND, target: 'run_closed', finish_tail: { run_gate: fact(range(0, 0, 0)), ci: fact({ status: 'not_applicable' }), merge_wait: fact({ status: 'no_estimate', samples: 1 }) }, total: { status: 'landed' } }
});

const HEADLINE_TARGETS = ['checkin-card-3', 'checkin-card-3', 'checkin-time-to-land', 'checkin-card-1'];

test('the headline renders 4 parts in order, each a button that focuses the card behind it', () => {
  const markup = rendered();
  const parts = [...markup.matchAll(/<button class="rb-headline-part" data-action="run-focus" data-target="([^"]+)">([^<]+)<\/button>/g)];
  assert.deepEqual(parts.map(match => match[1]), HEADLINE_TARGETS);
  assert.deepEqual(parts.map(match => match[2]), HEADLINE_TEXT.split(' · '));
  for (const id of new Set(HEADLINE_TARGETS)) assert.match(markup, new RegExp(`id="${id}"[^>]*tabindex="-1"`));
});

test('the stage line and headline come before Card 1 in every Check-in state', () => {
  const states = [board(), PRE_BUILD, LOCAL_CLOSED, board({ as_of: '2026-12-01T14:00:00Z' })];
  for (const value of states) {
    const markup = rendered(value, { as_of: value.as_of ?? '' });
    assert.ok(markup.includes('class="rb-stages"'));
    assert.ok(markup.indexOf('class="rb-stages"') < markup.indexOf('id="checkin-headline"'));
    assert.ok(markup.indexOf('id="checkin-headline"') < markup.indexOf('id="checkin-card-1"'));
  }
});

test('the Map tab banner holds the stage line, the headline and the as-of slider', () => {
  const markup = checkin.banner(part(board(), { board: 'map' }));
  assert.match(markup, /class="rb-stages"/);
  assert.match(markup, /id="checkin-headline"/);
  assert.match(markup, /id="rb-asof"/);
  assert.doesNotMatch(markup, /id="checkin-card-1"/);
});

test('a headline part click scrolls to and focuses its target card', () => {
  const calls = [];
  const card = { scrollIntoView: options => calls.push(['scroll', options]), focus: options => calls.push(['focus', options]) };
  const doc = { getElementById: id => id === 'checkin-time-to-land' ? card : null };
  checkin.actions['run-focus']({ dataset: { target: 'checkin-time-to-land' }, ownerDocument: doc });
  assert.deepEqual(calls, [['scroll', { block: 'start', behavior: 'smooth' }], ['focus', { preventScroll: true }]]);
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
  assert.match(markup, /<td class="rb-wrap">Total to run closed<\/td><td class="rb-num rb-wrap">landed<\/td>/);
  assert.match(markup, /<td class="rb-wrap">close wait<\/td><td class="rb-num rb-wrap">no estimate<\/td>/);
  assert.match(markup, /<td class="rb-wrap">CI<\/td><td class="rb-num rb-wrap">n\/a<\/td>/);
  assert.doesNotMatch(markup, /merge wait/);
});

test('a stage whose state is not recorded says so', () => {
  const stages = { ...STAGES_BUILD, current: 'PR', stages: [...STAGES_BUILD.stages.slice(0, 5), stage('merged', 'not_recorded')] };
  assert.match(rendered(board({ stage_line: stages })), /<li class="rb-stage rb-stage-not_recorded">merged <span class="rb-nr"[^>]*>not recorded yet<\/span><\/li>/);
});

test('the time-to-land table shows 3 parts, the finish tail sub-rows and a partial total', () => {
  const markup = rendered();
  assert.match(markup, /<table class="rb-table rb-ttl" id="checkin-time-to-land" tabindex="-1"/);
  assert.match(markup, /<td class="rb-wrap">1\. Task work \(critical path\)<\/td><td class="rb-num rb-wrap">1 h to 2 h<\/td>/);
  assert.match(markup, /<td class="rb-wrap">2\. Finish tail<\/td>/);
  assert.match(markup, /<td class="rb-wrap">run gate<\/td><td class="rb-num rb-wrap">10 min to 20 min<\/td>/);
  assert.match(markup, /<td class="rb-wrap">CI<\/td><td class="rb-num rb-wrap"><span class="rb-nr" data-tip="CI run duration is not recorded in the task ledger yet" tabindex="0">not recorded yet<\/span><\/td>/);
  assert.match(markup, /<td class="rb-wrap">merge wait<\/td>/);
  assert.match(markup, /<td class="rb-wrap">Total to PR merged<\/td><td class="rb-num rb-wrap">at least 2 h 10 to 3 h 40<\/td>/);
});

test('expected waiting names the live workers and carries from past runs while wait reasons are not recorded', () => {
  const markup = rendered();
  assert.match(markup, /<td class="rb-wrap">3\. Expected waiting \(3 live workers\) <span class="rb-pill rb-pill-past"[^>]*>from past runs<\/span><\/td><td class="rb-num rb-wrap">20 min to 40 min<\/td>/);
  const recorded = { ...TIME_TO_LAND, expected_waiting: fact({ ...TIME_TO_LAND.expected_waiting.value, wait_reasons_recorded: true }) };
  assert.doesNotMatch(rendered(board({ time_to_land: recorded })), /from past runs/);
});

test('a time-to-land total with no known part says no estimate', () => {
  const none = { ...TIME_TO_LAND, total: { status: 'no_estimate' } };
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
  assert.match(markup, /<span class="rb-why">\/<wbr>repo\/<wbr>\.worktrees\/<wbr>T-3<\/span>/);
  assert.match(markup, /T-3 task T-3<\/button><span class="rb-why">frontend-developer-2<\/span>/);
  assert.match(markup, /progress of T-3 <span class="meta">5 min ago<\/span>/);
});

test('expanding a fan-out shows its members now and after the next render', () => {
  const rows = [{ hidden: true, dataset: { memberOf: 'G1' } }, { hidden: true, dataset: { memberOf: 'G2' } }];
  const glyph = { textContent: '▸' };
  const button = { dataset: { group: 'G1' }, attributes: {}, firstElementChild: glyph, setAttribute(name, value) { this.attributes[name] = value; }, closest: () => ({ querySelectorAll: () => rows }) };
  checkin.actions['run-fanout'](button);
  assert.equal(rows[0].hidden, false);
  assert.equal(glyph.textContent, '▾');
  assert.equal(rows[1].hidden, true);
  assert.equal(button.attributes['aria-expanded'], 'true');
  assert.match(rendered(), /aria-expanded="true"><span aria-hidden="true">▾<\/span> G1 · 1 task/);
  assert.match(rendered(), /<tr class="rb-member" data-member-of="G1">/);
  checkin.actions['run-fanout'](button);
  assert.equal(rows[0].hidden, true);
});

test('Card 4 offers Jump only for a reachable pane and Copy for every task', () => {
  const markup = rendered();
  assert.match(markup, /data-action="run-jump" data-record="rec-T-3" aria-label="Jump to pane w2:p3 in Herdr">Jump w2:p3<\/button>/);
  assert.doesNotMatch(markup, /data-record="rec-T-6"/);
  assert.match(markup, /data-tip="Pane w2:p6 is not open in the Herdr session of the collector"/);
  assert.match(markup, /data-copy="horch ledger show T-3"/);
  assert.match(markup, /data-copy="horch ledger show T-6"/);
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

test('scrubbing the as-of slider sets the URL once after a 120 ms pause', t => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const changes = [];
  const ctx = { setRuns: (...args) => changes.push(args) };
  const output = { textContent: '' };
  const slider = value => ({ value: String(value), parentElement: { querySelector: () => output } });
  checkin.actions['run-asof'](slider(1796126400), ctx);
  t.mock.timers.tick(60);
  checkin.actions['run-asof'](slider(1796133600), ctx);
  assert.equal(output.textContent, '2026-12-01 14:00 UTC');
  t.mock.timers.tick(119);
  assert.deepEqual(changes, []);
  t.mock.timers.tick(1);
  assert.deepEqual(changes, [[{ as_of: '2026-12-01T14:00:00Z' }]]);
});

test('Live clears the replay time', () => {
  const changes = [];
  checkin.actions['run-live']({}, { setRuns: (...args) => changes.push(args) });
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
  assert.doesNotMatch(strip.render(part()), /rb-asof-line/);
  assert.doesNotMatch(strip.render(part()), /rb-ms-chip rb-dim/);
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

test('hostile text from the task ledger is escaped everywhere', () => {
  const hostileTask = task('T-9', 'running', { title: HOSTILE, column: HOSTILE });
  const hostile = board({
    headline: { text: `${HOSTILE} · b · c · d` },
    stage_line: { ...STAGES_BUILD, current: HOSTILE, stages: [stage(HOSTILE, 'present')] },
    tasks: [hostileTask], batches: [{ index: 0, label: HOSTILE, tasks: ['T-9'] }], groups: [],
    milestones: [{ at: '2026-12-01T11:30:00Z', label: HOSTILE }],
    time_to_land: { ...TIME_TO_LAND, finish_tail: { ...TIME_TO_LAND.finish_tail, ci: unrecorded(HOSTILE) } },
    verdicts: { checkin: {
      needs_you: { held: [{ id: 'T-9', title: HOSTILE, held_kind: 'operator_hold', reason: HOSTILE, age_s: 60 }], open_operator_questions: fact([{ text: HOSTILE, age_s: 60 }]), operator_gates: unrecorded(HOSTILE) },
      stuck: { rows: [stuckRow(HOSTILE, ['T-9'], { text: HOSTILE })], more_rows: 0, more_tasks: 0 },
      next_milestone: HOSTILE, actual_against_estimate: unrecorded(HOSTILE),
      who_works: [worker('T-9', { title: HOSTILE, role: HOSTILE, note: HOSTILE, worktree: HOSTILE })]
    } }
  });
  const markup = rendered(hostile) + strip.render(part(hostile));
  assert.doesNotMatch(markup, /<img/);
  assert.match(markup, /&lt;img src=x onerror=alert\(1\)&gt;/);
});
