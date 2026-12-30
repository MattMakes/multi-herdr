import assert from 'node:assert/strict';
import { test } from 'node:test';
import * as state from '../ui/state.js';
import runs from '../ui/views/runs.js';
import dives from '../ui/views/runs/dives.js';
import fileViewer from '../ui/views/runs/file-viewer.js';
import { ApiError } from '../ui/api.js';
import { assertCleanRender, fixture, partOf as realShapePart } from './runs-real-shape.test.mjs';

const HOSTILE = '<img src=x onerror=alert(1)>';
const ESCAPED = '&lt;img src=x onerror=alert(1)&gt;';
const RUN = { slug: 'run-board', status: 'active' };
const recorded = value => ({ recorded: true, value });
const notRecorded = reason => ({ recorded: false, reason });

const boardTask = (id, extra = {}) => ({ id, seq: Number(id.slice(2)), title: `Task ${id}`, kind: 'work', state: 'done', persona: 'frontend-developer', own: [], reviews: [], blocked_by: [], attempts: 1, record_id: null, group: null, ...extra });

const BOARD = {
  run: RUN,
  tasks: [boardTask('T-4', { group: 'G1', state: 'running' }), boardTask('T-5', { group: 'G1' }), boardTask('T-6', { group: 'G1', state: 'queued' })],
  groups: [{ id: 'G1', title_pattern: 'Add tests', persona: 'frontend-developer', blocked_by: ['T-1'], column: 'd1', tasks: ['T-6', 'T-4', 'T-5'] }]
};

const TASK_DIVE = {
  run: RUN,
  task: boardTask('T-9', { title: `Fix ${HOSTILE}`, state: 'running', persona: 'frontend-developer', attempts: 2, own: ['crates/horch/ui', 'docs/unused.md'], reviews: ['T-10'], review_labels: ['T-10'], record_id: 'rec-9' }),
  summary: `All done ${HOSTILE}`,
  worktree: { path: `/repo/.worktrees/${HOSTILE}`, branch: 'fleet/t9', status: 'active' },
  timing: { wait_s: 600, work_s: 1800, landing_s: 600 },
  trail: [
    { at: '2026-12-01T10:00:00Z', kind: 'ticket', text: 'tickets/09.md' },
    { at: '2026-12-01T10:05:00Z', kind: 'claimed', text: `claimed by ${HOSTILE}` },
    { at: '2026-12-01T11:00:00Z', kind: 'done', text: 'finished' }
  ],
  workers: [{ worker_id: 'w1', role: 'frontend-developer-3', attempt: 1, status: 'active', record_id: 'rec-9', claimed_at: '2026-12-01T10:05:00Z', ended_at: null }],
  steps: [{ name: 'check', status: 'failed', started_at: '2026-12-01T10:50:00Z', ended_at: '2026-12-01T10:52:00Z' }, { name: 'check', status: 'passed', started_at: null, ended_at: null }],
  waits: recorded({ segments: [{ kind: 'blocked_by', start: '2026-12-01T09:50:00Z', end: '2026-12-01T10:00:00Z', duration_s: 600, holders: ['T-3'] }], ready_cause: notRecorded('ready cause is not recorded yet') }),
  changed_files: recorded(['crates/horch/ui/app.js', `src/${HOSTILE}.rs`]),
  conflicts: notRecorded('conflict files are not recorded yet'),
  compactions: notRecorded('compactions are not recorded in the task ledger yet'),
  recorded_waits: notRecorded('waits are not recorded'),
  holds: notRecorded('holds are not recorded'),
  questions: notRecorded('questions are not recorded'),
  estimate: notRecorded('no Estimate line'),
  files: [
    { path: 'ai_docs/plans/run-board/tickets/09.md', kind: 'ticket', task: 'T-9', label: 'Ticket', has_snapshot: true },
    { path: `reports/${HOSTILE}.md`, kind: 'report', task: 'T-9', label: `Check ${HOSTILE}`, has_snapshot: false }
  ]
};

const RESOURCE_DIVE = {
  run: RUN,
  path: `crates/${HOSTILE}`,
  scope: 'run',
  tasks: [{ id: 'T-2', title: 'First', persona: 'rust-developer', changed_in_path: 4, waited_on: [] }, { id: 'T-7', title: `Later ${HOSTILE}`, persona: 'rust-developer', changed_in_path: 1, waited_on: ['T-2'] }],
  causes: [{ name: 'wide Own', evidence: `3 tasks changed a median of 2 files ${HOSTILE}`, remedy: 'Narrow Own to the files' }, { name: 'serial chain', evidence: '1 chain passes it', remedy: 'Split the file' }],
  remedy: 'Narrow Own to the files',
  waited_on: [{ waiting: 'T-7', holding: 'T-2', wait_s: 1200, overlaps: 1 }, { waiting: 'G1', holding: 'T-2', wait_s: 300, overlaps: 3 }],
  hotspot: recorded({ runs: 4, runs_touching: 3, tasks: 11, wait_s: 7200 })
};

const CHAIN_DIVE = {
  run: RUN,
  id: '0',
  items: [{ id: 'T-1', title: 'Contract' }, { id: 'G1', title: 'Add tests', count: 3 }, { id: 'T-8', title: `End ${HOSTILE}` }],
  links: [{ wait_s: 900, shared: ['CHANGELOG.md'] }, { wait_s: 120, shared: [] }],
  total_wait_s: 1020,
  shared: ['CHANGELOG.md', `crates/${HOSTILE}`]
};

const partOf = (dive, diveData, extra = {}) => ({ board: BOARD, agents: [], state: { run: 'run-board', mode: 'plan', scope: 'run', dive }, diveData, ...extra });

function recordCall(calls, answers, name, ...args) {
  calls.push([name, ...args]);
  return answers[name]?.(...args);
}

function fakeContext(answers = {}) {
  const calls = [];
  const record = name => recordCall.bind(null, calls, answers, name);
  const api = { runTask: record('runTask'), runResource: record('runResource'), runChain: record('runChain'), runFile: record('runFile'), focus: record('focus') };
  return { calls, api, state: { runs: { run: 'run-board', dive: [] } }, openTeammate: record('openTeammate'), setRuns: record('setRuns'), popDive: record('popDive'), toast: record('toast') };
}

const fakePanel = innerHTML => ({ innerHTML, focus: () => undefined });
const fakeElement = (dataset, panel = fakePanel('')) => ({ dataset, panel, closest: () => ({ querySelector: () => panel }) });

test('the crumb bar shows the mode and each dive level, and the last level is the current page', () => {
  const markup = dives.render(partOf(['chain:0', 'file:CHANGELOG.md', 'task:T-9'], { data: TASK_DIVE }), fakeContext());
  const bar = markup.slice(0, markup.indexOf('</nav>'));
  assert.match(bar, /data-action="run-back"[^>]*>← Back</);
  assert.match(bar, /data-action="run-crumb" data-depth="0"[^>]*>Plan</);
  assert.match(bar, /data-action="run-crumb" data-depth="1"[^>]*>Chain #0</);
  assert.match(bar, /data-action="run-crumb" data-depth="2"[^>]*>CHANGELOG.md</);
  assert.match(bar, /<span class="rb-crumb" aria-current="page">T-9<\/span>/);
});

test('a click on an earlier crumb cuts the dive stack to that depth and pushes the URL', () => {
  const ctx = fakeContext();
  ctx.state.runs.dive = ['chain:0', 'file:CHANGELOG.md', 'task:T-9'];
  dives.actions['run-crumb'](fakeElement({ depth: '1' }), ctx);
  dives.actions['run-crumb'](fakeElement({ depth: '0' }), ctx);
  assert.deepEqual(ctx.calls, [['setRuns', { dive: ['chain:0'] }, { push: true }], ['setRuns', { dive: [] }, { push: true }]]);
});

test('load fetches the top dive entry from its route and returns a refusal as an error', async () => {
  const ctx = fakeContext({ runTask: () => Promise.resolve(TASK_DIVE), runChain: () => Promise.reject(new ApiError('no chain `9`', 404)), runResource: () => Promise.resolve(RESOURCE_DIVE) });
  const task = await dives.load(partOf(['chain:0', 'task:T-9']), ctx);
  const chain = await dives.load(partOf(['chain:9']), ctx);
  await dives.load(partOf(['file:crates/horch']), ctx);
  assert.equal(task.data, TASK_DIVE);
  assert.equal(chain.error, 'no chain `9`');
  assert.deepEqual(ctx.calls.map(call => call.slice(0, 3)), [['runTask', 'run-board', 'T-9'], ['runChain', 'run-board', '9'], ['runResource', 'run-board', { path: 'crates/horch', scope: 'run' }]]);
});

test('a dive that failed to load names the error and keeps the Back button', () => {
  const markup = dives.render(partOf(['task:T-99'], { error: `no task ${HOSTILE}` }), fakeContext());
  assert.match(markup, /role="alert"/);
  assert.ok(markup.includes(`no task ${ESCAPED}`));
  assert.match(markup, /data-action="run-back"/);
});

test('the Task deep dive shows the trail in order with not recorded yet markers for conflicts and compactions', () => {
  const markup = dives.render(partOf(['task:T-9'], { data: TASK_DIVE }), fakeContext());
  const trail = markup.slice(markup.indexOf('class="rb-trail"'), markup.indexOf('</ol>'));
  assert.ok(trail.indexOf('tickets/09.md') < trail.indexOf('claimed by') && trail.indexOf('claimed by') < trail.indexOf('finished'));
  assert.ok(trail.includes('conflict files are not recorded yet'));
  assert.ok(trail.includes('compactions are not recorded in the task ledger yet'));
  assert.ok(trail.includes(`claimed by ${ESCAPED}`));
});

test('the Task deep dive shows how it ended: the full DONE summary, the first check result and the attempts', () => {
  const markup = dives.render(partOf(['task:T-9'], { data: TASK_DIVE }), fakeContext());
  assert.ok(markup.includes(`All done ${ESCAPED}`));
  assert.match(markup, /First check: <strong class="rb-bad">failed<\/strong>/);
  assert.match(markup, /Attempts: <strong>2<\/strong>/);
});

test('the Task deep dive offers Jump only for a pane that the Agents list can reach', () => {
  const reachable = dives.render(partOf(['task:T-9'], { data: TASK_DIVE }, { agents: [{ record_id: 'rec-9', pane_id: 'p7', reachable: true }] }), fakeContext());
  const closed = dives.render(partOf(['task:T-9'], { data: TASK_DIVE }, { agents: [{ record_id: 'rec-9', pane_id: 'p7', reachable: false }] }), fakeContext());
  assert.match(reachable, /data-action="run-jump" data-record="rec-9"[^>]*>Jump p7</);
  assert.doesNotMatch(closed, /data-action="run-jump"/);
  assert.match(closed, /Pane p7 is not open/);
});

test('a worker with a record opens its session and a worker without one is plain text', () => {
  const [worker] = TASK_DIVE.workers;
  const workers = [worker, { ...worker, role: 'opus-2', record_id: null }];
  const markup = dives.render(partOf(['task:T-9'], { data: { ...TASK_DIVE, workers } }), fakeContext());
  assert.match(markup, /<button[^>]* data-session="rec-9"[^>]*>frontend-developer-3<\/button>/);
  assert.match(markup, /<td class="meta">opus-2<\/td>/);
});

test('the persona name opens the Teammate drawer', () => {
  const markup = dives.render(partOf(['task:T-9'], { data: TASK_DIVE }), fakeContext());
  assert.match(markup, /data-action="run-teammate" data-name="frontend-developer"/);
  const ctx = fakeContext();
  dives.actions['run-teammate'](fakeElement({ name: 'frontend-developer' }), ctx);
  assert.deepEqual(ctx.calls, [['openTeammate', 'frontend-developer']]);
});

const plainPaths = html => html.replace(/<span class="rb-seg">([^<]*)<\/span>/g, '$1').replaceAll('<wbr>', '');

test('the Task deep dive flags an unused Own path and a change outside Own', () => {
  const markup = plainPaths(dives.render(partOf(['task:T-9'], { data: TASK_DIVE }), fakeContext()));
  const own = markup.slice(markup.indexOf('id="rb-dive-own"'));
  assert.match(own, /crates\/horch\/ui<\/td><td class="rb-num">1<\/td><td><span class="rb-ok">changed<\/span>/);
  assert.match(own, /docs\/unused.md<\/td><td class="rb-num">0<\/td><td><span class="rb-tag rb-tag-warn">not changed<\/span>/);
  assert.match(own, /<span class="rb-tag rb-tag-bad">1 changed outside Own<\/span>/);
  assert.ok(own.includes(`src/${ESCAPED}.rs`));
});

test('the Task deep dive shows not recorded yet when the changed files are unknown', () => {
  const data = { ...TASK_DIVE, changed_files: notRecorded('the task has not landed') };
  const own = dives.render(partOf(['task:T-9'], { data }), fakeContext()).split('id="rb-dive-own"')[1];
  assert.match(own, /data-tip="the task has not landed"/);
  assert.doesNotMatch(own, /changed outside Own/);
});

test('the Task deep dive lists each wait with its cause, the finish steps, the folded reviews and a Copy command', () => {
  const markup = dives.render(partOf(['task:T-9'], { data: TASK_DIVE }), fakeContext());
  assert.match(markup, /blocked by.*T-3/s);
  assert.ok(markup.includes('ready cause is not recorded yet'));
  assert.equal(markup.match(/<td class="meta">check<\/td>/g).length, 2);
  assert.match(markup, /data-action="run-dive" data-dive="task:T-10"/);
  assert.match(markup, /data-action="run-copy" data-copy="horch ledger show T-9"/);
});

test('the Task deep dive draws the wait, work and landing split as an SVG bar', () => {
  const markup = dives.render(partOf(['task:T-9'], { data: TASK_DIVE }), fakeContext());
  const svg = markup.slice(markup.indexOf('<svg'), markup.indexOf('</svg>'));
  assert.match(svg, /class="rb-fill-dep" x="0" y="0" width="20"/);
  assert.match(svg, /class="rb-fill-work" x="20" y="0" width="60"/);
  assert.match(svg, /class="rb-fill-landing-seg" x="80" y="0" width="20"/);
});

test('each readable file gets an Open button, and a ticket with a ledger copy also gets Open snapshot', () => {
  const markup = dives.render(partOf(['task:T-9'], { data: TASK_DIVE }), fakeContext());
  assert.match(markup, /data-action="run-file-open" data-path="ai_docs\/plans\/run-board\/tickets\/09.md" data-task="T-9" data-source="">Open</);
  assert.match(markup, /data-action="run-file-open" data-path="ai_docs\/plans\/run-board\/tickets\/09.md" data-task="T-9" data-source="snapshot">Open snapshot</);
  assert.equal(markup.match(/Open snapshot/g).length, 1);
  assert.ok(markup.includes(`Check ${ESCAPED}`));
});

const resourceMarkup = () => dives.render(partOf(['file:crates/x'], { data: RESOURCE_DIVE }), fakeContext());

test('the File or folder deep dive lists every task that needed it in creation order with its changed count', () => {
  const markup = resourceMarkup();
  assert.ok(markup.indexOf('data-dive="task:T-2"') < markup.indexOf('data-dive="task:T-7"'));
  assert.match(markup, /<td class="rb-num">4<\/td>/);
  assert.ok(markup.includes(`crates/${ESCAPED}`));
});

test('the File or folder deep dive shows every cause with its evidence and the primary remedy', () => {
  const markup = resourceMarkup();
  assert.match(markup, /wide Own.*serial chain/s);
  assert.ok(markup.includes(`3 tasks changed a median of 2 files ${ESCAPED}`));
  assert.match(markup, /Remedy: <strong>Narrow Own to the files<\/strong>/);
});

test('the File or folder deep dive ranks who waited on whom and shows the cross-run hotspot', () => {
  const markup = resourceMarkup();
  assert.ok(markup.indexOf('T-7 waited on T-2') < markup.indexOf('G1 waited on T-2'));
  assert.match(markup, /<dd>11<\/dd>/);
});

test('the File or folder deep dive accepts the bare task ids of the current route', () => {
  const markup = dives.render(partOf(['file:crates/x'], { data: { run: RUN, path: 'crates/x', scope: 'run', tasks: ['T-2', 'T-7'] } }), fakeContext());
  assert.match(markup, /data-dive="task:T-2"/);
  assert.match(markup, /data-dive="task:T-7"/);
  assert.match(markup, /rb-nr/);
});

const chainMarkup = () => dives.render(partOf(['chain:0'], { data: CHAIN_DIVE }), fakeContext());
const chainLineOf = markup => markup.slice(markup.indexOf('class="rb-chainline"'), markup.indexOf('</div>', markup.indexOf('class="rb-chainline"')));

test('the Chain deep dive draws the flow items in order with the wait of each link', () => {
  const line = chainLineOf(chainMarkup());
  assert.ok(line.indexOf('T-1') < line.indexOf('15 m') && line.indexOf('15 m') < line.indexOf('G1 ×3'));
  assert.match(line, /data-dive="group:G1"/);
});

test('the Chain deep dive interleaves the links with their shared paths, the total cost and the resource links', () => {
  const markup = chainMarkup();
  assert.match(markup, /waited 15 m · shares <span class="meta"><span class="rb-seg">CHANGELOG\.md<\/span><\/span>/);
  assert.match(markup, /waited 2 m · shares no resource/);
  assert.match(markup, /The links cost <strong>17 m<\/strong> of blocked-by wait/);
  assert.match(markup, /data-dive="file:CHANGELOG.md"/);
  assert.ok(markup.includes(`End ${ESCAPED}`));
});

test('the Fan-out deep dive lists every member in creation order with its state and opens each Task deep dive', () => {
  const markup = dives.render(partOf(['group:G1'], null), fakeContext());
  assert.ok(markup.indexOf('task:T-4') < markup.indexOf('task:T-5') && markup.indexOf('task:T-5') < markup.indexOf('task:T-6'));
  assert.match(markup, /task:T-4.*running/s);
  assert.match(markup, /3 tasks/);
});

test('the Fan-out deep dive shows the wait and work time of each member when the board carries them', () => {
  const board = { ...BOARD, groups: [{ ...BOARD.groups[0], members: [{}, { state: 'running', wait_s: 120, work_s: 3600 }, {}] }] };
  const markup = dives.render(partOf(['group:G1'], null, { board }), fakeContext());
  assert.match(markup, /<td class="rb-num">2 m<\/td><td class="rb-num">1 h<\/td>/);
});

test('the file viewer shows disk content as escaped text in a pre with a disk badge', () => {
  const markup = fileViewer.render({ path: 'a.md', data: { path: 'a.md', kind: 'ticket', source: 'disk', content: `# T ${HOSTILE}</pre>`, truncated: false, total_bytes: 40 } });
  assert.match(markup, /<pre class="rb-file">/);
  assert.ok(markup.includes(`# T ${ESCAPED}&lt;/pre&gt;</pre>`));
  assert.match(markup, /rb-pill">disk</);
  assert.doesNotMatch(markup, /showing first/i);
});

test('the file viewer marks a ledger snapshot and a truncated file', () => {
  const markup = fileViewer.render({ path: 'a.md', data: { path: 'a.md', kind: 'ticket', source: 'snapshot', content: 'x', truncated: true, total_bytes: 1048576 } });
  assert.match(markup, /rb-pill">snapshot</);
  assert.match(markup, /Showing the first 256 KiB of 1024 KiB/);
});

test('the file viewer explains a 403 and a 404 refusal without a pre', () => {
  const refused = fileViewer.render({ path: 'x', error: { status: 403, message: 'file is not referenced by run `r`' } });
  const missing = fileViewer.render({ path: 'x', error: { status: 404, message: 'recorded file is no longer on disk' } });
  assert.match(refused, /role="alert"/);
  assert.match(refused, /The run board does not show this file\./);
  assert.match(missing, /The file is not on disk, and the task ledger has no copy of it\./);
  assert.doesNotMatch(refused + missing, /<pre/);
});

test('Open fetches the file with its task and source and writes the viewer into the panel', async () => {
  const ctx = fakeContext({ runFile: () => Promise.resolve({ path: 'a.md', kind: 'ticket', source: 'snapshot', content: HOSTILE, truncated: false, total_bytes: 3 }) });
  const element = fakeElement({ path: 'a.md', task: 'T-9', source: 'snapshot' });
  await fileViewer.actions['run-file-open'](element, ctx);
  assert.deepEqual(ctx.calls[0].slice(0, 3), ['runFile', 'run-board', { path: 'a.md', task: 'T-9', source: 'snapshot' }]);
  assert.ok(element.panel.innerHTML.includes(ESCAPED));
  assert.ok(fileViewer.panel('run-board', 'T-9').includes(ESCAPED));
});

test('Open asks for the run on the screen when the URL names no run', async () => {
  const ctx = fakeContext({ runFile: () => Promise.resolve({ path: 'a.md', kind: 'ticket', source: 'disk', content: 'the ticket', truncated: false, total_bytes: 10 }) });
  ctx.state.runs.run = '';
  dives.render(partOf(['task:T-9'], { data: TASK_DIVE }), ctx);
  await fileViewer.actions['run-file-open'](fakeElement({ path: 'a.md', task: 'T-9', source: '' }), ctx);
  assert.deepEqual(ctx.calls[0].slice(0, 2), ['runFile', 'run-board']);
  assert.match(fileViewer.panel('run-board', 'T-9'), /the ticket/);
});

test('Open shows a refusal from the server in the panel', async () => {
  const ctx = fakeContext({ runFile: () => Promise.reject(new ApiError('file kind is not allowed on the run board', 403)) });
  const element = fakeElement({ path: '/etc/passwd', task: 'T-9', source: '' });
  await fileViewer.actions['run-file-open'](element, ctx);
  assert.deepEqual(ctx.calls[0][2], { path: '/etc/passwd', task: 'T-9' });
  assert.match(element.panel.innerHTML, /file kind is not allowed on the run board/);
});

test('Close empties the panel', () => {
  const element = fakeElement({}, fakePanel('old'));
  fileViewer.actions['run-file-close'](element, fakeContext());
  assert.equal(element.panel.innerHTML, '');
  assert.equal(fileViewer.panel('run-board', 'T-9'), '');
});

const UUID = /[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/;
const visible = html => html.replace(/<[^>]*>/g, ' ');
const between = (html, start, end) => html.slice(html.indexOf(start), html.indexOf(end, html.indexOf(start)));
const realBoard = () => fixture('board-active.json');
const realPart = (dive, data) => ({ ...realShapePart(realBoard(), { dive }), diveData: { data } });
const renderReal = (dive, data) => assertCleanRender(() => dives.render(realPart(dive, data), fakeContext()));

test('the Task dive of real JSON names the task and its waits by label, not by UUID', () => {
  const data = fixture('task-T-8.json');
  const html = renderReal([`task:${data.task.id}`], data);
  assert.match(between(html, '<h1>', '</h1>'), /^<h1>T-8 · /);
  assert.doesNotMatch(visible(between(html, '<nav', '</nav>')), UUID);
  const waits = visible(between(html, 'id="rb-dive-waits"', '</section>'));
  assert.match(waits, /a task it depends on · 4 h 10\s+T-7 \(running\)/);
  assert.doesNotMatch(waits, UUID);
});

test('the File dive of real JSON names every task and every waited-on task by label', () => {
  const data = fixture('resource-skills.json');
  const table = visible(between(renderReal(['file:src/skills.rs'], data), 'id="rb-dive-needs"', '</section>'));
  assert.match(table, /T-3[\s\S]*T-4[\s\S]*T-5/);
  assert.doesNotMatch(table, UUID);
});

test('the File dive of real JSON names who waited on whom by label', () => {
  const data = fixture('resource-skills.json');
  const [holder, waiter] = data.tasks;
  const pairs = { ...data, waited_on: [{ waiting: waiter.id, holding: holder.id, overlaps: 1, wait_s: 600 }] };
  const card = visible(between(renderReal(['file:src/skills.rs'], pairs), 'id="rb-dive-waiters"', '</section>'));
  assert.match(card, /T-4 waited on T-3/);
  assert.doesNotMatch(card, UUID);
});

test('the Fan-out dive of real JSON names its blocker and its members by label', () => {
  const html = visible(renderReal(['group:G1'], null));
  assert.match(html, /blocked by T-1/);
  assert.match(html, /T-3[\s\S]*T-4[\s\S]*T-5/);
  assert.doesNotMatch(html, UUID);
});

const RAW_TAG = /\b[a-z]+_[a-z_]+\b/;

test('the File dive of real JSON names each cause in words, not by its raw tag', () => {
  const data = fixture('resource-skills.json');
  const card = visible(between(renderReal(['file:src/skills.rs'], data), 'id="rb-dive-causes"', '</section>'));
  assert.match(card, /shared edit/);
  assert.doesNotMatch(card, RAW_TAG);
});

test('the Task dive names each trail record kind in words, not by its raw tag', () => {
  const data = { ...TASK_DIVE, trail: [{ at: '2026-12-01T10:50:00Z', kind: 'step_failed', text: 'check' }] };
  const trail = visible(between(dives.render(partOf(['task:T-9'], { data }), fakeContext()), 'id="rb-dive-trail"', '</section>'));
  assert.match(trail, /step failed/);
  assert.doesNotMatch(trail, RAW_TAG);
});

const SINGULAR_ERROR = /\b1 (tasks|records)\b/;
const oneTaskResource = () => ({ ...RESOURCE_DIVE, tasks: RESOURCE_DIVE.tasks.slice(0, 1) });
const oneRecordTask = () => ({ ...TASK_DIVE, trail: TASK_DIVE.trail.slice(0, 1) });
const oneMemberBoard = () => ({ ...BOARD, groups: [{ ...BOARD.groups[0], tasks: ['T-4'] }] });
const fileMarkup = data => dives.render(partOf(['file:crates/x'], { data }), fakeContext());
const groupMarkup = board => dives.render(partOf(['group:G1'], null, { board }), fakeContext());

test('the File dive counts 1 task in the singular', () => {
  const html = visible(fileMarkup(oneTaskResource()));
  assert.match(html, /1 task\b/);
  assert.doesNotMatch(html, SINGULAR_ERROR);
});

test('the Task dive counts 1 trail record in the singular', () => {
  const html = visible(dives.render(partOf(['task:T-9'], { data: oneRecordTask() }), fakeContext()));
  assert.match(html, /1 record\b/);
  assert.doesNotMatch(html, SINGULAR_ERROR);
});

test('the Fan-out dive counts 1 member task in the singular', () => {
  const html = visible(groupMarkup(oneMemberBoard()));
  assert.match(html, /fan-out of 1 task\b/);
  assert.doesNotMatch(html, SINGULAR_ERROR);
});

const LONG_TITLE = 'Write the CHANGELOG line of the run board release';
const longTitleResource = () => ({ ...RESOURCE_DIVE, tasks: [{ ...RESOURCE_DIVE.tasks[0], title: LONG_TITLE }] });
const longTitleTask = task => ({ ...task, title: LONG_TITLE });
const longTitleBoard = () => ({ ...BOARD, tasks: BOARD.tasks.map(longTitleTask) });
const assertWrapsTitle = html => {
  assert.ok(html.includes(`<td class="rb-wrap">${LONG_TITLE}</td>`), html);
  assert.doesNotMatch(html, /rb-clip/);
};

test('the File dive wraps a task title in full instead of cutting it', () => {
  assertWrapsTitle(fileMarkup(longTitleResource()));
});

test('the Fan-out dive wraps a member title in full instead of cutting it', () => {
  assertWrapsTitle(groupMarkup(longTitleBoard()));
});

const withFoldedReview = () => {
  const data = fixture('task-T-8.json');
  data.task.reviews = ['95f0febd-e5fc-4e84-8b43-d62404cbf47a'];
  data.task.review_labels = ['T-12'];
  data.steps = [{ name: 'check', status: 'not_applicable', started_at: '2026-12-01T12:00:00Z', ended_at: '2026-12-01T12:00:00Z' }];
  return data;
};

test('the Task dive names a folded review task by its T label and dives to it', () => {
  const data = withFoldedReview();
  const reviews = between(renderReal([`task:${data.task.id}`], data), 'id="rb-dive-reviews"', '</section>');
  assert.match(reviews, /data-dive="task:T-12">T-12<\/button>/);
  assert.doesNotMatch(reviews, UUID);
});

test('the Task dive writes a not applicable step in words, never as a raw tag', () => {
  const data = withFoldedReview();
  const html = renderReal([`task:${data.task.id}`], data);
  assert.doesNotMatch(visible(html), /not_applicable/);
  assert.match(visible(between(html, 'id="rb-dive-ended"', '</section>')), /First check:\s+not applicable/);
  assert.match(visible(between(html, 'id="rb-dive-steps"', '</section>')), /check\s+not applicable/);
});

test('the Own table of the Task dive lets a path wrap only after a slash', () => {
  const data = withFoldedReview();
  data.task.own = ['skills/copied.json'];
  data.changed_files = { recorded: true, value: ['skills/copied.json'] };
  const own = between(renderReal([`task:${data.task.id}`], data), 'id="rb-dive-own"', '</section>');
  assert.match(own, /<td class="rb-path"><span class="rb-seg">skills\/<\/span><wbr><span class="rb-seg">copied\.json<\/span><\/td>/);
});

test('the Task deep dive shows recorded waits, holds, questions, conflicts and compactions of real JSON', () => {
  const markup = dives.render(realPart(['task:T-8'], fixture('task-T-8.json')), fakeContext());
  assert.match(markup, /waited for a task it depends on · 4 h 10<span class="rb-why">T-7 \(running\)<\/span>/);
  assert.match(markup, /waited for a worker · 10 m<span class="rb-why">load 24\.1<\/span>/);
  assert.match(markup, /Holds: none/);
  assert.match(markup, /Use \/runs <span class="meta">after 10 m<\/span>/);
  assert.match(markup, /may I drop the old page\?.*open for 15 m/);
  assert.match(markup, /Landing conflicts: 12-01 14:55 on fleet\/active: /);
  assert.match(markup, /Compactions: 12-01 15:20 · dev-8 · completed · 310000 to 70000 tokens/);
});

test('the Task deep dive marks a wait that still runs and names the hold', () => {
  const markup = dives.render(realPart(['task:T-9'], fixture('task-T-9.json')), fakeContext());
  assert.match(markup, /waited for a hold · 5 h 30 so far/);
  assert.match(markup, /Holds: operator: wait for the release notes · 5 h 30/);
});

test('recorded questions with hostile text stay text', () => {
  const data = { ...TASK_DIVE, questions: recorded([{ from: HOSTILE, asked_at: '2026-12-01T10:00:00Z', question: HOSTILE, answer: HOSTILE, open: false, text: '5 m' }]) };
  const markup = dives.render(partOf(['task:T-9'], { data }), fakeContext());
  assert.ok(!markup.includes(HOSTILE));
});

const GOD_FILE = {
  current_owners: 4, chain_len: 2, sole_chain_len: 0,
  ledger: { window_runs: 20, past_owners: 12, past_runs: 4, past_waits: 5, past_conflicts: 0 },
  git: { git_task_branches: 13, git_runs: 5, lines_added: 38, lines_deleted: 0, git_net_growth_lines: 38, exists_at_head: true, current_lines: 75 },
  git_source: { status: 'available' }
};
const evidenceCard = data => between(dives.render(partOf(['file:src/lib.rs'], { data }), fakeContext()), 'id="rb-dive-evidence"', '</section>');

test('the File deep dive shows the god-file numbers of the map, the past runs and git as input for a judgement', () => {
  const card = evidenceCard({ ...RESOURCE_DIVE, god_file: GOD_FILE });
  assert.match(card, /This map<\/dt><dd>4 tasks own it · longest chain through it: 2 tasks</);
  assert.match(card, /Past runs<\/dt><dd>12 tasks in 4 of the last 20 runs · 5 waits · 0 landing conflicts</);
  assert.match(card, /Git history<\/dt><dd>13 task branches in 5 runs · \+38 −0 lines, net \+38 · 75 lines now</);
  assert.match(card, /judgement/);
  assert.doesNotMatch(card, /error|refused|must/i);
});

test('the File deep dive of a path with no god-file numbers says that the board has no evidence for it', () => {
  assert.match(evidenceCard(RESOURCE_DIVE), /No evidence to break this path down first\./);
});

const manyPaths = count => Array.from({ length: count }, (_, index) => `crates/part_${index}/lib.rs`);

test('a chain link that shares more than 100 paths shows 3 and a count, with the others in a disclosure', () => {
  const data = { ...CHAIN_DIVE, shared: [], links: [{ wait_s: 900, shared: manyPaths(120) }, { wait_s: 120, shared: [] }] };
  const row = between(dives.render(partOf(['chain:0'], { data }), fakeContext()), 'waited 15 m', '</tr>');
  const [shown, hidden] = row.split('<details');
  assert.equal(shown.match(/part_\d+/g).length, 3);
  assert.equal(hidden.match(/part_\d+/g).length, 117);
  assert.match(hidden, /\+117 more<\/summary>/);
});

const firstCheckText = check_first_pass => visible(between(dives.render(partOf(['task:T-9'], { data: { ...TASK_DIVE, check_first_pass, steps: [{ name: 'check', status: 'passed' }] } }), fakeContext()), 'id="rb-dive-ended"', '</section>'));

test('the Task deep dive says that a check which passed on round 2 did not pass on round 1', () => {
  assert.match(firstCheckText(false), /First check:\s+not passed on round 1/);
  assert.match(firstCheckText(true), /First check:\s+passed\s/);
});

const divedState = () => state.pushDive(state.openRun(state.decode('?view=runs'), { run: 'run-board' }), 'task:T-9');

const forgetfulStorage = { setItem: () => undefined };

function clickTab(board) {
  const patches = [];
  const ctx = { storage: forgetfulStorage, setRuns: patches.push.bind(patches) };
  runs.actions['run-tab']({ dataset: { board } }, ctx);
  return state.setRuns(divedState(), patches[0]).runs;
}

for (const board of ['verdict', 'map']) {
  test(`a click on the ${board} tab closes the deep dive and shows that board`, () => {
    const shown = clickTab(board);
    assert.deepEqual([shown.board, shown.dive], [board, []]);
  });
}
