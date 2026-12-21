import assert from 'node:assert/strict';
import { test } from 'node:test';
import triage from '../ui/views/runs/triage.js';
import lanes from '../ui/views/runs/lanes.js';
import { assertCleanRender, fixture, partOf } from './runs-real-shape.test.mjs';

const HOSTILE = '<img src=x onerror=alert(1)>';
const HOUR = 3600;
const at = hours => new Date(Date.UTC(2026, 11, 1, 8) + hours * HOUR * 1000).toISOString().replace('.000Z', 'Z');
const notRecorded = reason => ({ recorded: false, reason });
const recorded = value => ({ recorded: true, value });

const HOURS = {
  source: 'sweep',
  window_s: 10 * HOUR,
  states: {
    working: recorded(6 * HOUR),
    waiting_on_operator: recorded(HOUR),
    waiting_on_orchestrator: notRecorded('Orchestrator waits are not recorded yet'),
    waiting_on_capacity: notRecorded('Capacity waits are not recorded yet'),
    waiting_on_dependency: recorded(2 * HOUR),
    finished_but_not_closed: recorded(HOUR / 2),
    cause_not_recorded: recorded(HOUR / 2)
  }
};

const PROBLEMS = [
  { kind: 'idle', duration_s: 3 * HOUR, unit: 'wall-h', evidence: '1 gaps with no worker over 1 h, longest 3 h', preventable_by: ['operator', 'orchestrator'], link: null },
  { kind: 'blocked_by', duration_s: 2 * HOUR, unit: 'task-h', evidence: '4 tasks, worst T-2 at 2 h 30', preventable_by: ['dependency'], link: 'chain:longest' },
  { kind: 'false_waits', duration_s: 1.5 * HOUR, unit: 'task-h', evidence: `2 tasks on ${HOSTILE}`, preventable_by: ['dependency', 'ticket-writer'], link: 'file:crates/horch/ui/app.js' },
  { kind: 'dead_workers', duration_s: HOUR, unit: 'worker-h', evidence: '2 tasks lost a worker, worst T-4 at 40 min', preventable_by: ['orchestrator', 'capacity'], link: 'task:T-4' }
];

const share = (count, total, percent) => ({ count, total, percent });
const WENT_WELL = {
  one_attempt: share(6, 8, 75),
  no_failed_step: share(7, 8, 88),
  parallel_waves: { full: 2, total: 3, widest: { batch: 0, wave: 2, tasks: 4 } },
  best_clean_fanout: { group: 'G1', members: 4 },
  on_or_under_estimate: notRecorded('Tickets carry no Estimate yet')
};
const GROUPS = [{ id: 'G1', title_pattern: 'Import book', persona: 'sonnet', tasks: [], members: [] }];

const ENDED_ROWS = [
  { task: 'T-4', summary_preview: `Built the lanes. ${HOSTILE}`, not_done: 'Not done: the Map tab colours.', gotcha: 'Gotcha: idle gaps hide milestones.', check_first_pass: false },
  { task: 'T-2', summary_preview: 'Added the loader.', not_done: null, gotcha: 'Gotcha: the ledger is read-only.', check_first_pass: true },
  { task: 'T-1', summary_preview: 'Wrote the contract.', not_done: null, gotcha: null, check_first_pass: null }
];
const ENDED = { total: 3, not_done: 1, gotcha: 2, check_first_pass: 1, checked: 2, rows: ENDED_ROWS };
const TASKS = [
  { id: 'id-4', seq: 4 },
  { id: 'id-2', seq: 2 },
  { id: 'id-1', seq: 1 }
];

const span = (start, end) => ({ start: at(start), end: at(end), duration_s: (end - start) * HOUR });
const wait = (kind, start, end) => ({ kind, ...span(start, end) });
const item = (id, label, link, parts) => ({ id, label, link, count: 1, folded_waits: 0, waits: [], work: null, landing: null, ...parts });
const LANES = {
  window: span(0, 12),
  idle_gaps: [span(4, 7), span(8, 8.5)],
  lanes: [
    {
      resource: `crates/${HOSTILE}/app.js`,
      wait_s: 1.5 * HOUR,
      items: [
        item('id-1', 'T-1', 'task:T-1', { work: span(0, 2), landing: span(2, 2.5) }),
        item('id-2', 'T-2', 'task:T-2', { waits: [wait('blocked_by', 0, 2.5), wait('own_overlap', 2.5, 3)], work: span(3, 3.8), landing: span(3.8, 4) }),
        item('G1', `G1 x4 ${HOSTILE}`, 'group:G1', { count: 4, folded_waits: 3, waits: [wait('no_worker', 0, 1)], work: span(1, 9) })
      ]
    },
    {
      resource: null,
      wait_s: 0,
      items: [
        item('id-4', 'T-4', 'task:T-4', { waits: [wait('exclusive', 4, 7.5), wait('shared_checkout', 7.5, 8)], work: span(8, 11), landing: span(11, 12) })
      ]
    }
  ],
  milestones: [],
  longest_chain: ['id-1', 'id-2', 'id-4']
};

const MILESTONES = [{ at: at(0), label: 'run created' }, { at: at(4), label: 'wave 1 landed' }, { at: at(12), label: `run gate ${HOSTILE}` }];

const FULL_VERDICT = { hours_by_state: HOURS, problems: PROBLEMS, went_well: WENT_WELL, how_tasks_ended: ENDED, lanes: LANES };
const triageVerdict = overrides => ({ ...FULL_VERDICT, ...overrides });
const BASE_BOARD = { run: { slug: 'run-board', status: 'done' }, milestones: MILESTONES, tasks: TASKS, groups: GROUPS };
const partWith = (overrides = {}, state = {}) => ({
  board: { ...BASE_BOARD, verdicts: { triage: triageVerdict(overrides) } },
  state: { run: 'run-board', mode: 'triage', board: 'verdict', chain: false, dive: [], ...state }
});
const page = (overrides, state) => triage.render(partWith(overrides, state), {});

const sectionOf = (markup, id) => markup.slice(markup.indexOf(`id="${id}"`), markup.indexOf('</section>', markup.indexOf(`id="${id}"`)));
const count = (text, needle) => text.split(needle).length - 1;
const missing = (text, needles) => needles.filter(needle => !text.includes(needle));
const positionIn = markup => text => markup.indexOf(text);
const ascending = (a, b) => a - b;
const sumOf = values => values.reduce((sum, value) => sum + value, 0);
const sixProblems = () => Array.from({ length: 6 }, (_, index) => ({ ...PROBLEMS[3], kind: `problem_${index}` }));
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
  assert.match(card, /10 h elapsed/);
  assert.deepEqual(missing(card, ['working', 'waiting on the operator', 'waiting on the orchestrator', 'waiting on capacity', 'waiting on a dependency', 'finished but not closed', 'cause not recorded yet', '<b>6 h</b>', '<b>2 h</b>', '<b>30 m</b>']), []);
});

test('card 1 marks unrecorded states with a not recorded yet badge that carries its reason', () => {
  const card = sectionOf(page(), 'rb-triage-hours');
  assert.equal(count(card, '>not recorded yet</span>'), 2);
  assert.ok(card.includes('data-tip="Orchestrator waits are not recorded yet"'));
  assert.ok(card.includes('data-tip="Capacity waits are not recorded yet"'));
  assert.match(card, /class="[^"]*rb-unrecorded/);
});

test('card 1 shows 1 not recorded yet badge when the board has no hours', () => {
  const card = sectionOf(page({ hours_by_state: undefined }), 'rb-triage-hours');
  assert.equal(count(card, '>not recorded yet</span>'), 1);
  assert.doesNotMatch(card, /<svg/);
});

test('card 2 names each problem by its kind and gives its cost in hours and minutes', () => {
  const card = sectionOf(page(), 'rb-triage-problems');
  assert.deepEqual(missing(card, ['Run idle: no worker held a claim for over 1 h', 'Blocked-by waits', 'False waits on Own overlap', 'Dead or reaped workers']), []);
  assert.deepEqual(missing(card, ['3 h wall-h', '2 h task-h', '1 h 30 task-h', '1 h worker-h']), []);
});

test('card 2 names an unknown problem kind in words', () => {
  const card = sectionOf(page({ problems: [{ ...PROBLEMS[0], kind: 'new_kind_of_cost' }] }), 'rb-triage-problems');
  assert.ok(card.includes('new kind of cost'));
});

test('card 2 ranks each problem with its unit, evidence, prevention tags and deep-dive link', () => {
  const card = sectionOf(page(), 'rb-triage-problems');
  assert.ok(card.includes('4 tasks, worst T-2 at 2 h 30'));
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
  const zero = share(0, 0, null);
  const none = { one_attempt: zero, no_failed_step: zero, parallel_waves: { full: 0, total: 0, widest: null }, best_clean_fanout: null, on_or_under_estimate: recorded(zero) };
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

test('card 4 takes each summary preview from its own row and folds nothing when every row is shown', () => {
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
  assert.ok(markup.includes('no contended file'));
});

test('a folded fan-out lane item names its task count', () => {
  const markup = lanes.render(partWith(), {});
  assert.ok(markup.includes('4 tasks folded'));
  assert.equal(count(markup, 'tasks folded'), 2);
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

const SHARED_LANE = {
  label: 'G-ui (2 tasks, 1 land)', resource: null, wait_s: 0,
  items: [
    item('id-1', 'T-1', 'task:T-1', { work: span(0, 2) }),
    item('id-2', 'T-2', 'task:T-2', { work: span(0.5, 2.5) }),
    item('G-ui', 'recheck, land and cleanup', 'task:T-2', { count: 2, landing: span(2.5, 3) })
  ]
};
const SINGLE_LANE = { label: 'T-4 (1 task)', resource: null, wait_s: 0, items: [item('id-4', 'T-4', 'task:T-4', { work: span(8, 11), landing: span(11, 12) })] };
const WORKTREE_LANES = { ...LANES, lanes_by_worktree: [SHARED_LANE, SINGLE_LANE], worktree_lanes_hidden: 0, default_lanes_mode: 'worktree' };
const lanesPage = (overrides = {}, state) => lanes.render(partWith({ lanes: { ...WORKTREE_LANES, ...overrides } }, state), {});
const pressedLanes = markup => [...markup.matchAll(/data-lanes="(\w+)" aria-pressed="true">([^<]*)</g)].map(([, id, text]) => [id, text]);
const unitMarkupOf = (markup, name) => markup.split('<g').find(piece => piece.includes(`aria-label="${name}`));
const barOf = (markup, name) => {
  const [, x, y, width] = unitMarkupOf(markup, name).match(/<rect class="[^"]*" x="([\d.]+)" y="([\d.]+)" width="([\d.]+)"/).map(Number);
  return { x, y, end: x + width };
};

test('the lanes open By worktree when the board says so, and By resource otherwise', () => {
  assert.deepEqual(pressedLanes(lanesPage()), [['worktree', 'By worktree']]);
  assert.deepEqual(pressedLanes(lanesPage({ default_lanes_mode: 'resource' })), [['resource', 'By resource']]);
  assert.deepEqual(pressedLanes(lanes.render(partWith(), {})), [['resource', 'By resource']]);
});

test('the lanes choice of the URL wins over the default of the board', () => {
  const byResource = lanesPage({}, { lanes: 'resource' });
  assert.deepEqual(pressedLanes(byResource), [['resource', 'By resource']]);
  assert.ok(byResource.includes('no contended file'));
  assert.ok(!byResource.includes('G-ui'));
  assert.deepEqual(pressedLanes(lanesPage({ default_lanes_mode: 'resource' }, { lanes: 'worktree' })), [['worktree', 'By worktree']]);
});

test('By worktree heads each lane with its worktree and its task count', () => {
  const markup = lanesPage();
  assert.deepEqual(missing(markup, ['aria-label="G-ui (2 tasks, 1 land)"', '>G-ui</text>', '>2 tasks, 1 land</text>', '>T-4</text>', '>1 task</text>']), []);
  assert.deepEqual(attributeValues(markup, 'data-dive'), ['task:T-1', 'task:T-2', 'task:T-2', 'task:T-4']);
});

test('By worktree stacks the concurrent work of 2 members and draws 1 landing bar after them', () => {
  const markup = lanesPage({ lanes_by_worktree: [SHARED_LANE] });
  const [first, second, tail] = ['T-1', 'T-2', 'recheck, land and cleanup'].map(name => barOf(markup, name));
  assert.notEqual(first.y, second.y);
  assert.ok(second.x < first.end);
  assert.ok(tail.x >= second.end - 0.02);
  assert.equal(count(markup, 'class="rb-fill-landing-seg" x='), 1);
});

test('the landing bar of a shared worktree says it runs once for its tasks and is not called a fan-out', () => {
  const markup = lanesPage();
  assert.ok(markup.includes('aria-label="recheck, land and cleanup · once for 2 tasks"'));
  assert.ok(!markup.includes('tasks folded'));
});

test('By worktree counts the worktrees that the board left out', () => {
  assert.ok(lanesPage({ worktree_lanes_hidden: 7 }).includes('And 7 more worktrees with 1 task each.'));
  assert.ok(lanesPage({ worktree_lanes_hidden: 1 }).includes('And 1 more worktree with 1 task.'));
  assert.doesNotMatch(lanesPage(), /more worktree/);
  assert.doesNotMatch(lanesPage({ worktree_lanes_hidden: 7 }, { lanes: 'resource' }), /more worktree/);
});

test('By worktree keeps the idle gap columns and the longest chain', () => {
  const markup = lanesPage({}, { chain: true });
  assert.equal(count(markup, '<rect class="rb-idle"'), 1);
  assert.equal(count(markup, 'rb-edge-chain'), 2);
});

test('By worktree says so when the run has no worktree and keeps the toggle', () => {
  const markup = lanesPage({ lanes_by_worktree: undefined });
  assert.match(markup, /No task of this run has a worktree yet/);
  assert.equal(count(markup, 'data-action="run-lanes"'), 2);
});

test('By worktree keeps the start of a long worktree name and its full label for the tooltip', () => {
  const label = 'G-contention-and-god-file-evidence (2 tasks, 1 land)';
  const markup = lanesPage({ lanes_by_worktree: [{ ...SHARED_LANE, label }] });
  assert.deepEqual(missing(markup, ['>G-contention-and-god-file-…</text>', `data-tip="${label}"`]), []);
});

test('a hostile worktree label is escaped', () => {
  assert.ok(!lanesPage({ lanes_by_worktree: [{ ...SHARED_LANE, label: `${HOSTILE} (2 tasks, 1 land)` }] }).includes('<img'));
});

const wellWith = overrides => sectionOf(page({ went_well: { ...WENT_WELL, ...overrides } }), 'rb-triage-well');

test('card 3 shows the workers per worktree and the worktrees used', () => {
  assert.match(wellWith({ worktrees_used: 3, workers_per_worktree: 5 / 3 }), /<strong>1\.7<\/strong> workers per worktree, 3 worktrees used/);
  assert.match(wellWith({ worktrees_used: 1, workers_per_worktree: 1.0 }), /<strong>1<\/strong> worker per worktree, 1 worktree used/);
});

test('card 3 leaves the worktree row out when the board has no worktree count or 0 worktrees', () => {
  assert.doesNotMatch(wellWith({}), /per worktree/);
  assert.doesNotMatch(wellWith({ worktrees_used: 0, workers_per_worktree: 0 }), /per worktree/);
});

test('no hostile text reaches the markup unescaped', () => {
  const markup = page({}, { chain: true });
  assert.ok(!markup.includes(HOSTILE));
  assert.ok(markup.includes(escaped(HOSTILE)));
});

const escaped = text => text.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;');

const triagePart = (name, state = {}) => partOf(fixture(name), { mode: 'triage', chain: true, ...state });
const renderTriage = (name, state) => () => triage.render(triagePart(name, state), {});

test('the Triage verdict renders the real active board JSON clean, with hours, went-well counts and named problems', () => {
  const html = assertCleanRender(renderTriage('board-active.json'));
  const hours = sectionOf(html, 'rb-triage-hours');
  assert.deepEqual(missing(hours, ['5 h 30 elapsed', '<b>5 h 20</b>', '<b>10 m</b>', 'Waited for a hold', 'worst T-8']), []);
  assert.doesNotMatch(hours, />not recorded yet<\/span> *<\/p>/);
  assert.deepEqual(missing(sectionOf(html, 'rb-triage-well'), ['6 of 6', '100%', 'G1 ×3', 'Write skill', 'rust-developer']), []);
  const problems = sectionOf(html, 'rb-triage-problems');
  assert.deepEqual(missing(problems, ['Blocked-by waits', 'worst T-8 at 4 h 20', '9 h 40 task-h']), []);
  assert.deepEqual(attributeValues(problems, 'data-dive'), ['chain:longest', 'task:T-9', 'file:src/skills.rs', 'task:T-8']);
});

test('the Triage lanes draw every real lane item with a dive link and a finite position', () => {
  const html = assertCleanRender(renderTriage('board-active.json', { lanes: 'resource' }));
  const lanesMarkup = html.slice(html.indexOf('id="rb-triage-lanes"'));
  assert.deepEqual(attributeValues(lanesMarkup, 'data-dive').filter(dive => !dive.startsWith('file:')).sort(), ['group:G1', 'task:T-1', 'task:T-6', 'task:T-7', 'task:T-8', 'task:T-9']);
  assert.ok(count(lanesMarkup, 'class="rb-fill-work"') >= 1);
  assert.ok(count(lanesMarkup, 'class="rb-fill-own"') >= 1);
});

test('the real active board opens By worktree with 1 lane per worktree and no inline style', () => {
  const html = assertCleanRender(renderTriage('board-active.json'));
  const lanesMarkup = html.slice(html.indexOf('id="rb-triage-lanes"'));
  assert.deepEqual(pressedLanes(lanesMarkup), [['worktree', 'By worktree']]);
  assert.ok(lanesMarkup.includes('aria-label="G-ui (2 tasks, 1 land)"'));
  assert.equal(count(lanesMarkup, 'class="rb-lane-rule"'), 7);
  assert.match(sectionOf(html, 'rb-triage-well'), /<strong>1<\/strong> worker per worktree, 6 worktrees used/);
  assert.doesNotMatch(html, /\sstyle=/);
});

test('the Triage verdict renders the real closed board JSON clean, with its idle problem and gap column', () => {
  const html = assertCleanRender(renderTriage('board-closed.json'));
  assert.ok(sectionOf(html, 'rb-triage-problems').includes('Run idle: no worker held a claim for over 1 h'));
  assert.ok(html.includes('>15 h</text>'));
});

const CROWDED_MILESTONES = [{ at: at(0), label: 'run created' }, { at: at(0.05), label: 'PR opened' }, { at: at(0.1), label: 'queued 19 tasks' }, { at: at(6), label: 'wave 1 landed' }];
const crowdedPart = () => ({ ...partWith(), board: { ...partWith().board, milestones: CROWDED_MILESTONES } });
const milestoneLabels = markup => [...markup.matchAll(/<text[^>]*y="(?:13|27)" class="rb-label-ink"[^>]*>([^<]*)<\/text>/g)].map(match => match[1]);

test('the lanes leave out a milestone label that would overlap the label before it in both rows, and keep its line', () => {
  const markup = lanes.render(crowdedPart(), {});
  assert.equal(count(markup, 'class="rb-ms-line"'), 4);
  assert.deepEqual(milestoneLabels(markup), ['run created', 'PR opened', 'wave 1 landed']);
  assert.ok(markup.includes('data-tip="queued 19 tasks'));
});

const CLOSE_GAPS = [{ start: at(1), end: at(2.5), duration_s: 1.5 * HOUR }, { start: at(2.6), end: at(4), duration_s: 1.4 * HOUR }];

test('the lanes leave out an idle gap duration that would overlap the one before it', () => {
  const markup = lanes.render(partWith({ lanes: { ...LANES, idle_gaps: CLOSE_GAPS } }), {});
  assert.equal(count(markup, '<rect class="rb-idle"'), 2);
  assert.equal(count(markup, '>1 h 30</text>'), 1);
  assert.equal(count(markup, '>1 h 24</text>'), 0);
});

test('the hours card lists the recorded waits by reason with the worst task to open', () => {
  const waits_by_reason = recorded({ since: at(0), rows: [
    { reason: 'no_worker', label: 'a worker', wait_s: 5400, text: '1 h 30', tasks: 2, worst: 'T-2' },
    { reason: 'gate', label: HOSTILE, wait_s: 300, text: '5 m', tasks: 1, worst: 'T-3' }
  ] });
  const hours = sectionOf(page({ waits_by_reason }), 'rb-triage-hours');
  assert.match(hours, /data-dive="task:T-2"><span class="rb-what">Waited for a worker<span class="rb-why">2 tasks, worst T-2<\/span><\/span><span class="rb-v">1 h 30<\/span>/);
  assert.match(hours, /1 task, worst T-3/);
  assert.ok(!hours.includes(HOSTILE));
});

test('a run without wait records says the wait reasons are not recorded', () => {
  const hours = sectionOf(page({ waits_by_reason: notRecorded('waits are not recorded for this run') }), 'rb-triage-hours');
  assert.match(hours, /Task hours by wait reason: <span class="rb-nr"/);
});

test('an idle gap states its recorded cause', () => {
  const idle_gaps = [{ ...span(1, 4), cause: recorded('waiting for the operator 3 h') }];
  const markup = page({ lanes: { ...LANES, idle_gaps } });
  assert.match(markup, /Cause: waiting for the operator 3 h\./);
  assert.doesNotMatch(markup, /The cause is not recorded yet/);
});
