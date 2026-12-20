import assert from 'node:assert/strict';
import { test } from 'node:test';
import triage from '../ui/views/runs/triage.js';
import lanes from '../ui/views/runs/lanes.js';

const HOSTILE = '<img src=x onerror=alert(1)>';
const HOUR = 3600;
const at = hours => new Date(Date.UTC(2026, 11, 1, 8) + hours * HOUR * 1000).toISOString().replace('.000Z', 'Z');
const notRecorded = reason => ({ recorded: false, reason });

const HOURS = {
  working: 6 * HOUR,
  waiting_on_operator: HOUR,
  waiting_on_orchestrator: notRecorded('Orchestrator waits are not recorded yet'),
  waiting_on_capacity: notRecorded('Capacity waits are not recorded yet'),
  waiting_on_dependency: 2 * HOUR,
  finished_but_not_closed: HOUR / 2,
  cause_not_recorded: HOUR / 2
};

const PROBLEMS = [
  { key: 'idle', title: 'Run idle: no worker held a claim for over 1 h', duration_s: 3 * HOUR, unit: 'wall-h', evidence: '1 gap; the longest 3 h', preventable_by: ['operator', 'orchestrator'], target: null },
  { key: 'blocked_by', title: 'Real blocked-by waits', duration_s: 2 * HOUR, unit: 'task-h', evidence: '4 tasks waited for a blocker', preventable_by: ['dependency'], target: 'chain:longest' },
  { key: 'false_waits', title: `False waits on ${HOSTILE}`, duration_s: 1.5 * HOUR, unit: 'task-h', evidence: `2 tasks on ${HOSTILE}`, preventable_by: ['dependency', 'ticket-writer'], target: 'file:crates/horch/ui/app.js' },
  { key: 'dead_workers', title: 'Dead or reaped workers', duration_s: HOUR, unit: 'worker-h', evidence: '2 workers ended dead', preventable_by: ['orchestrator', 'capacity'], target: 'task:T-4' }
];

const WENT_WELL = {
  done: 8,
  one_attempt: 6,
  no_failed_step: 7,
  parallel_waves: { full: 2, total: 3, widest: { wave: 2, tasks: 4 } },
  best_clean_fanout: { id: 'G1', members: 4, title_pattern: 'Import book', persona: 'sonnet' },
  on_or_under_estimate: notRecorded('Tickets carry no Estimate yet')
};

const ENDED_ROWS = [
  { task: 'T-4', not_done: 'Not done: the Map tab colours.', gotcha: 'Gotcha: idle gaps hide milestones.', check_first_pass: false },
  { task: 'T-2', not_done: null, gotcha: 'Gotcha: the ledger is read-only.', check_first_pass: true },
  { task: 'T-1', not_done: null, gotcha: null, check_first_pass: null }
];
const ENDED = { total: 3, not_done: 1, gotcha: 2, check_first_pass: 1, checked: 2, rows: ENDED_ROWS };
const TASKS = [
  { id: 'id-4', seq: 4, summary_preview: `Built the lanes. ${HOSTILE}` },
  { id: 'id-2', seq: 2, summary_preview: 'Added the loader.' },
  { id: 'id-1', seq: 1, summary_preview: 'Wrote the contract.' }
];

const segment = (kind, start, end, cause) => ({ kind, cause, start: at(start), end: at(end) });
const LANES = {
  start: at(0),
  end: at(12),
  idle_gaps: [{ start: at(4), end: at(7), duration_s: 3 * HOUR }, { start: at(8), end: at(8.5), duration_s: HOUR / 2 }],
  lanes: [
    {
      resource: `crates/${HOSTILE}/app.js`,
      wait_s: 1.5 * HOUR,
      units: [
        { id: 'T-1', label: 'Write the contract', segments: [segment('work', 0, 2), segment('land', 2, 2.5)] },
        { id: 'T-2', label: 'Add the loader', segments: [segment('wait', 0, 2.5, 'blocked_by'), segment('wait', 2.5, 3, 'own_overlap'), segment('work', 3, 3.8), segment('land', 3.8, 4)] },
        { id: 'G1', kind: 'group', label: `G1 ×4 ${HOSTILE}`, segments: [segment('wait', 0, 1, 'no_worker'), segment('work', 1, 9)] }
      ]
    },
    {
      resource: null,
      label: 'no contention',
      wait_s: 0,
      units: [
        { id: 'T-4', label: 'Build the lanes', segments: [segment('wait', 4, 7.5, 'exclusive'), segment('wait', 7.5, 8, 'shared_checkout'), segment('work', 8, 11), segment('land', 11, 12)] }
      ]
    }
  ],
  chain: ['T-1', 'T-2', 'T-4']
};

const MILESTONES = [{ at: at(0), label: 'run created' }, { at: at(4), label: 'wave 1 landed' }, { at: at(12), label: `run gate ${HOSTILE}` }];

const FULL_VERDICT = { hours_by_state: { recorded: true, value: HOURS }, problems: PROBLEMS, went_well: WENT_WELL, how_tasks_ended: ENDED, lanes: LANES };
const triageVerdict = overrides => ({ ...FULL_VERDICT, ...overrides });
const partWith = (overrides = {}, state = {}) => ({
  board: { run: { slug: 'run-board', status: 'done' }, milestones: MILESTONES, tasks: TASKS, verdicts: { triage: triageVerdict(overrides) } },
  state: { run: 'run-board', mode: 'triage', board: 'verdict', chain: false, dive: [], ...state }
});
const page = (overrides, state) => triage.render(partWith(overrides, state), {});

const sectionOf = (markup, id) => markup.slice(markup.indexOf(`id="${id}"`), markup.indexOf('</section>', markup.indexOf(`id="${id}"`)));
const count = (text, needle) => text.split(needle).length - 1;
const missing = (text, needles) => needles.filter(needle => !text.includes(needle));
const positionIn = markup => text => markup.indexOf(text);
const ascending = (a, b) => a - b;
const sumOf = values => values.reduce((sum, value) => sum + value, 0);
const sixProblems = () => Array.from({ length: 6 }, (_, index) => ({ ...PROBLEMS[3], key: `p${index}`, title: `Problem ${index}` }));
const CARD_TITLES = ['1 · Hours by state', '2 · The 5 costliest problems', '3 · What went well', '4 · How tasks ended', 'Timeline lanes'];
const attributeValues = (markup, name) => [...markup.matchAll(new RegExp(`${name}="([^"]*)"`, 'g'))].map(match => match[1]);
const numberAttributes = (markup, tag, name) => [...markup.matchAll(new RegExp(`<${tag}[^>]*\\b${name}="([\\d.]+)"`, 'g'))].map(match => Number(match[1]));

test('the Triage verdict shows the 4 cards in order, then the timeline lanes', () => {
  const order = CARD_TITLES.map(positionIn(page()));
  assert.ok(!order.includes(-1), String(order));
  assert.deepEqual([...order].sort(ascending), order);
});

test('card 1 draws an SVG bar whose segments share the full width by hours, with exact totals', () => {
  const card = sectionOf(page(), 'rb-triage-hours');
  assert.match(card, /<svg[^>]*role="img"/);
  const widths = numberAttributes(card, 'rect', 'width');
  assert.equal(widths.length, 5);
  assert.ok(Math.abs(sumOf(widths) - 1000) < 0.01);
  assert.ok(Math.abs(widths[0] - 600) < 0.01);
  assert.match(card, /10\.0 h elapsed/);
  assert.deepEqual(missing(card, ['working', 'waiting on the operator', 'waiting on the orchestrator', 'waiting on capacity', 'waiting on a dependency', 'finished but not closed', 'cause not recorded yet', '6.0 h', '2.0 h', '0.5 h']), []);
});

test('card 1 marks unrecorded states with a not recorded yet badge that carries its reason', () => {
  const card = sectionOf(page(), 'rb-triage-hours');
  assert.equal(count(card, '>not recorded yet</span>'), 2);
  assert.ok(card.includes('data-tip="Orchestrator waits are not recorded yet"'));
  assert.ok(card.includes('data-tip="Capacity waits are not recorded yet"'));
  assert.match(card, /class="[^"]*rb-unrecorded/);
});

test('card 1 shows 1 not recorded yet badge when the hours are not recorded at all', () => {
  const card = sectionOf(page({ hours_by_state: notRecorded('No run spans yet') }), 'rb-triage-hours');
  assert.ok(card.includes('data-tip="No run spans yet"'));
  assert.doesNotMatch(card, /<svg/);
});

test('card 2 ranks each problem with its unit, evidence, prevention tags and deep-dive link', () => {
  const card = sectionOf(page(), 'rb-triage-problems');
  assert.deepEqual(missing(card, ['3.0 wall-h', '2.0 task-h', '1.5 task-h', '1.0 worker-h', '4 tasks waited for a blocker']), []);
  assert.deepEqual(missing(card, ['>operator</span>', '>orchestrator</span>', '>capacity</span>', '>dependency</span>', '>ticket-writer</span>']), []);
  assert.deepEqual(attributeValues(card, 'data-dive'), ['chain:longest', 'file:crates/horch/ui/app.js', 'task:T-4']);
});

test('card 2 lists at most 5 problems', () => {
  assert.equal(count(sectionOf(page({ problems: sixProblems() }), 'rb-triage-problems'), '<li'), 5);
});

test('card 2 says so when no problem cost time', () => {
  assert.match(sectionOf(page({ problems: [] }), 'rb-triage-problems'), /No problem cost time in this run/);
});

test('card 3 shows the 5 went-well rows with counts, the best fan-out link and the estimate fact', () => {
  const card = sectionOf(page(), 'rb-triage-well');
  assert.deepEqual(missing(card, ['6 of 8', '75%', '7 of 8', '88%', '2 of 3', 'wave 2, 4 tasks', 'G1 ×4', 'Import book']), []);
  assert.ok(card.includes('data-dive="group:G1"'));
  assert.ok(card.includes('data-tip="Tickets carry no Estimate yet"'));
});

test('card 3 omits the fan-out row when there is none and shows no percent when 0 tasks finished', () => {
  const none = { ...WENT_WELL, done: 0, one_attempt: 0, no_failed_step: 0, parallel_waves: { full: 0, total: 0, widest: null }, best_clean_fanout: null, on_or_under_estimate: { recorded: true, value: 0 } };
  const card = sectionOf(page({ went_well: none }), 'rb-triage-well');
  assert.ok(card.includes('0 of 0'));
  assert.doesNotMatch(card, /%|NaN|Infinity|undefined|group:/);
  assert.equal(count(card, '<li'), 4);
});

test('card 4 lists every DONE summary, highlights not done and gotcha sentences and the round-1 check', () => {
  const card = sectionOf(page(), 'rb-triage-ended');
  assert.deepEqual(attributeValues(card, 'data-dive'), ['task:T-4', 'task:T-2', 'task:T-1']);
  assert.equal(count(card, 'data-flag="not-done"'), 1);
  assert.equal(count(card, 'data-flag="gotcha"'), 2);
  assert.ok(card.includes('Not done: the Map tab colours.'));
  assert.match(card, />no</);
  assert.match(card, />yes</);
  assert.match(card, />no check</);
  assert.match(card, /3<\/strong> DONE summaries/);
});

test('card 4 takes each summary preview from the board tasks and folds nothing when every row is shown', () => {
  const card = sectionOf(page(), 'rb-triage-ended');
  assert.ok(card.includes('Added the loader.'));
  assert.doesNotMatch(card, /more tasks/);
});

test('card 4 counts every ended task and names the rows the board folded away', () => {
  const card = sectionOf(page({ how_tasks_ended: { ...ENDED, total: 250, not_done: 40, gotcha: 90, check_first_pass: 7, checked: 9 } }), 'rb-triage-ended');
  assert.match(card, /250<\/strong> DONE summaries · <strong>40<\/strong> name something not done · <strong>90<\/strong> name a gotcha/);
  assert.match(card, /7 of 9<\/strong>/);
  assert.match(card, /\+247 more tasks/);
});

test('card 4 says so when no task has ended', () => {
  const none = { total: 0, not_done: 0, gotcha: 0, check_first_pass: 0, checked: 0, rows: [] };
  assert.match(sectionOf(page({ how_tasks_ended: none }), 'rb-triage-ended'), /No task has a DONE summary yet/);
});

test('the lanes draw 1 header per lane, a dive link to each contended resource and each unit', () => {
  const markup = lanes.render(partWith(), {});
  assert.match(markup, /<svg[^>]*class="rb-svg"/);
  assert.deepEqual(attributeValues(markup, 'data-dive'), [`file:crates/${escaped(HOSTILE)}/app.js`, 'task:T-1', 'task:T-2', 'group:G1', 'task:T-4']);
  assert.ok(markup.includes('no contention'));
});

test('the lanes colour each wait by cause and hatch the landing segment with an SVG pattern', () => {
  const markup = lanes.render(partWith(), {});
  assert.deepEqual(missing(markup, ['rb-fill-dep', 'rb-fill-own', 'rb-fill-excl', 'rb-fill-checkout', 'rb-fill-noworker', 'rb-fill-work', 'rb-fill-landing-seg']), []);
  assert.match(markup, /<pattern id="rb-hatch"/);
  assert.equal(count(markup, 'fill="url(#rb-hatch)"'), 3 + 1);
});

test('the lanes compress only idle gaps over 1 h into fixed-width hatched columns with their duration', () => {
  const markup = lanes.render(partWith(), {});
  const columns = [...markup.matchAll(/<rect[^>]*class="rb-idle"[^>]*width="([\d.]+)"/g)].map(match => Number(match[1]));
  assert.deepEqual(columns, [24]);
  assert.ok(markup.includes('>3 h</text>'));
  assert.ok(markup.includes('Run idle 3 h'));
});

test('the lanes plot each milestone along the top axis', () => {
  const markup = lanes.render(partWith(), {});
  assert.equal(count(markup, 'class="rb-ms-line"'), 3);
  assert.ok(markup.includes('wave 1 landed'));
});

test('the longest chain overlay is hidden without chain=1', () => {
  const off = lanes.render(partWith(), {});
  assert.match(off, /data-action="run-chain"[^>]*aria-pressed="false"/);
  assert.equal(count(off, 'rb-edge-chain'), 0);
  assert.equal(count(off, 'rb-dim'), 0);
});

test('chain=1 links the chain tasks and dims every other unit', () => {
  const on = lanes.render(partWith({}, { chain: true }), {});
  assert.match(on, /data-action="run-chain"[^>]*aria-pressed="true"/);
  assert.equal(count(on, 'rb-edge-chain'), 2);
  assert.equal(count(on, 'rb-dim'), 1);
});

const recordInto = patches => (patch, options) => patches.push([patch, options]);
const recordingContext = (chain, patches = []) => ({ patches, state: { runs: { chain } }, setRuns: recordInto(patches) });

test('the Longest chain toggle flips chain in the URL state', () => {
  const ctx = recordingContext(true);
  lanes.actions['run-chain']({ dataset: {} }, ctx);
  assert.deepEqual(ctx.patches, [[{ chain: false }, { push: true }]]);
});

test('the lanes say so when the run has no lanes', () => {
  assert.match(lanes.render(partWith({ lanes: { ...LANES, lanes: [] } }), {}), /No task of this run has a lane yet/);
});

test('no hostile text reaches the markup unescaped', () => {
  const markup = page({}, { chain: true });
  assert.ok(!markup.includes(HOSTILE));
  assert.ok(markup.includes(escaped(HOSTILE)));
});

const escaped = text => text.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;');
