import assert from 'node:assert/strict';
import { test } from 'node:test';
import { readFileSync } from 'node:fs';
import plan from '../ui/views/runs/plan.js';
import treemap, { squarify } from '../ui/views/runs/treemap.js';
import { formatActions } from '../ui/views/runs/format.js';
import { assertCleanRender } from './runs-real-shape.test.mjs';

const HOSTILE = '<img src=x>';
const VIEW = { x: 0, y: 0, w: 960, h: 360 };

const resource = (path, extra = {}) => ({
  path, kind: 'file', wait_s: 0, tasks: ['T-1', 'T-2'], overlap_pairs: 1, runs: ['run-a'],
  causes: [{ tag: 'shared_edit', evidence: '2 tasks edit it' }], remedy: 'Split the file, or run 1 task first.', break_down_first: false, ...extra
});

const RESOURCES = [
  resource('CHANGELOG.md', {
    wait_s: 9000, tasks: ['T-1', 'T-2', 'T-3', 'T-4'], overlap_pairs: 34, runs: ['run-a', 'run-b', 'run-c'], break_down_first: true,
    causes: [{ tag: 'append_collision', evidence: '4 flow items' }, { tag: 'serial_chain', evidence: 'chain:0' }],
    remedy: 'Use fragments: 1 new file per task, merged at release.'
  }),
  resource('crates/horch/ui/', { wait_s: 1800, causes: [{ tag: 'own_too_wide', evidence: 'median 1 file' }], remedy: 'Narrow Own to the exact files each task changes.' }),
  resource('(exclusive task, parallel=0)', { kind: 'synthetic', wait_s: 600, causes: [{ tag: 'exclusive_task', evidence: 'T-9' }], remedy: 'Drop parallel=0, or give the task a narrow Own list.' }),
  resource('(shared checkout)', { kind: 'synthetic', wait_s: 300, causes: [{ tag: 'shared_checkout', evidence: 'T-7' }], remedy: 'Use isolated task worktrees unless large assets require shared checkout.' })
];

const CHAINS = [
  { id: 'chain:0', items: ['T-1', 'G2', 'T-6'], shared_paths: ['CHANGELOG.md'], cost_s: 5400 },
  { id: 'chain:1', items: ['T-3', 'T-4', 'T-5', 'T-8'], shared_paths: ['crates/horch/ui/'], cost_s: 1800 }
];

const box = (path, extra = {}) => ({
  path, label: path, kind: 'file', weight: 4, wait_s: 0, break_down_first: false, mix: { done: 2, queued: 2 }, friction_share: 0, ...extra
});

const TREEMAP = [
  { key: 'CHANGELOG.md', boxes: [box('CHANGELOG.md', { weight: 9, wait_s: 9000, break_down_first: true, mix: { running: 3, done: 1 }, friction_share: 0.6 })] },
  { key: 'crates/', boxes: [box('crates/horch/ui/app.js', { wait_s: 1200, friction_share: 0.3 }), box('crates/horch/ui/state.js'), box('crates/horch/ui/api.js')] },
  { key: 'docs/', boxes: [box('docs/README.md'), box('docs/adr/README.md')] }
];

const PLAN = {
  verdict: { text: '2 resources and 1 exclusive task caused 3.0 h of false waiting.' },
  project_runs: 7, resources: RESOURCES, chains: CHAINS, plain_chains: 3, treemap: TREEMAP
};

const planVerdict = (extra = {}) => ({ ...PLAN, ...extra });

const partOf = ({ mode = 'plan', board = 'verdict', scope = 'run', unfold = [], verdict = planVerdict() } = {}) => ({
  board: { run: { slug: 'run-a', status: 'done' }, scope, tasks: [], verdicts: { plan: verdict } },
  state: { run: 'run-a', mode, board, scope, unfold, dive: [] },
  agents: []
});

function recordCall(calls, patch, options) {
  calls.push([patch, options]);
}

function fakeContext(unfold = []) {
  const calls = [];
  return { calls, setRuns: recordCall.bind(null, calls), state: { runs: { unfold } } };
}

const fakeElement = (dataset, value) => ({ dataset, value });
const verdictHtml = options => plan.render(partOf(options), {});
const mapHtml = options => treemap.render(partOf({ board: 'map', ...options }), {});
const boxOf = (html, path) => html.match(new RegExp(`<g[^>]*data-dive="file:${path.replaceAll('.', '\\.')}"[\\s\\S]*?</g>`))?.[0] ?? '';
const rectOf = html => html.match(/<rect [^>]*>/)?.[0] ?? '';
const numberAttribute = (tag, name) => Number(tag.match(new RegExp(` ${name}="([^"]+)"`))?.[1]);
const areaOf = tag => numberAttribute(tag, 'width') * numberAttribute(tag, 'height');
const EPSILON = 1e-9;
const boxArea = (sum, item) => sum + item.w * item.h;
const insideView = item => item.x >= -EPSILON && item.y >= -EPSILON && item.x + item.w <= VIEW.w + EPSILON && item.y + item.h <= VIEW.h + EPSILON;
const aspectRatio = item => Math.max(item.w / item.h, item.h / item.w);
const tableRows = html => html.match(/<tbody>[\s\S]*?<\/tbody>/)[0].match(/<tr>[\s\S]*?<\/tr>/g);

test('the scope selector offers this run and the project with its run count, and marks the URL scope', () => {
  const html = verdictHtml({ scope: 'project' });
  assert.match(html, /<select id="rb-scope" data-action="run-scope"[^>]*>/);
  assert.match(html, /<option value="run">this run<\/option>/);
  assert.match(html, /<option value="project" selected>project, 7 runs<\/option>/);
});

test('picking a scope pushes scope into the URL state', () => {
  const ctx = fakeContext();
  plan.actions['run-scope'](fakeElement({}, 'project'), ctx);
  assert.deepEqual(ctx.calls, [[{ scope: 'project', dive: [] }, { push: true }]]);
});

test('card 1 states the verdict sentence of the board', () => {
  const html = verdictHtml();
  assert.match(html, /1 · Verdict[\s\S]*2 resources and 1 exclusive task caused 3\.0 h of false waiting\./);
});

test('card 1 says not recorded yet when the board has no verdict sentence', () => {
  assert.match(verdictHtml({ verdict: planVerdict({ verdict: undefined }) }), /1 · Verdict[\s\S]*not recorded yet/);
});

test('card 2 lists every contended resource with wait, tasks, overlap pairs, runs, causes and the remedy', () => {
  const rows = tableRows(verdictHtml());
  assert.equal(rows.length, 4);
  assert.match(rows[0], /CHANGELOG\.md[\s\S]*2 h 30 false wait[\s\S]*4 tasks[\s\S]*34 open overlaps[\s\S]*3 runs[\s\S]*Use fragments: 1 new file per task, merged at release\.[\s\S]*append collision[\s\S]*serial chain/);
  assert.match(rows[1], /Narrow Own to the exact files each task changes\.[\s\S]*Own too wide/);
  assert.match(rows[2], /Drop parallel=0[\s\S]*exclusive task/);
  assert.match(rows[3], /Use isolated task worktrees[\s\S]*shared checkout/);
});

test('card 2 marks a god-file candidate with a break down first badge and links each resource to its deep dive', () => {
  const rows = tableRows(verdictHtml());
  assert.match(rows[0], /break down first/);
  assert.doesNotMatch(rows[1], /break down first/);
  assert.match(rows[0], /data-action="run-dive" data-dive="file:CHANGELOG\.md"/);
  assert.match(rows[1], /data-dive="file:crates\/horch\/ui\/"/);
});

test('card 2 says that no task waited when the board has no contended resource', () => {
  assert.match(verdictHtml({ verdict: planVerdict({ resources: [] }) }), /2 · Break down first[\s\S]*No task waited for a file that another task held\./);
});

test('card 3 ranks the serial chains with their wait cost and a chain deep dive', () => {
  const html = verdictHtml();
  const first = html.indexOf('data-dive="chain:0"');
  const second = html.indexOf('data-dive="chain:1"');
  assert.ok(first > 0 && second > first);
  assert.match(html, /T-1 → G2 → T-6[\s\S]*1 h 30[\s\S]*shares[\s\S]*CHANGELOG\.md/);
});

test('card 3 counts the plain chains that share no resource', () => {
  assert.match(verdictHtml(), /3 chains of 3 or more tasks share no file\./);
  assert.match(verdictHtml({ verdict: planVerdict({ plain_chains: 1 }) }), /1 chain of 3 or more tasks shares no file\./);
});

test('squarify fills the whole rectangle with boxes that stay inside it', () => {
  const boxes = squarify([9, 4, 4, 2, 1, 1], VIEW);
  const area = boxes.reduce(boxArea, 0);
  assert.ok(Math.abs(area - VIEW.w * VIEW.h) < 1e-6);
  assert.ok(boxes.every(insideView));
});

test('squarify keeps every box close to square', () => {
  const ratios = squarify([6, 6, 4, 3, 2, 2, 1], VIEW).map(aspectRatio);
  assert.ok(Math.max(...ratios) < 3, `worst aspect ratio ${Math.max(...ratios)}`);
});

test('a box area scales with the square root of its weight', () => {
  const groups = [{ key: 'a.md', boxes: [box('a.md', { weight: 1 })] }, { key: 'b.md', boxes: [box('b.md', { weight: 4 })] }];
  const html = mapHtml({ verdict: planVerdict({ treemap: groups }) });
  const ratio = areaOf(rectOf(boxOf(html, 'b.md'))) / areaOf(rectOf(boxOf(html, 'a.md')));
  assert.ok(Math.abs(ratio - 2) < 0.01, `area ratio ${ratio}`);
});

test('the Plan verdict folds a quiet folder into 1 dimmed dashed box at 0.05 of its weight', () => {
  const html = verdictHtml();
  assert.doesNotMatch(html, /data-dive="file:docs\//);
  const folded = html.match(/<g[^>]*data-action="run-unfold" data-key="docs\/"[\s\S]*?<\/g>/)?.[0] ?? '';
  assert.match(folded, /class="[^"]*rb-box-folded[^"]*"/);
  assert.match(folded, /stroke-dasharray=/);
  const quietArea = areaOf(rectOf(folded));
  const changelogArea = areaOf(rectOf(boxOf(html, 'CHANGELOG.md')));
  assert.ok(Math.abs(quietArea / changelogArea - Math.sqrt(0.05 * 8) / 3) < 0.01, `area ratio ${quietArea / changelogArea}`);
});

test('the Plan verdict keeps hot boxes of a mixed folder and folds its quiet boxes into 1 fold box', () => {
  const html = verdictHtml();
  assert.match(html, /data-dive="file:crates\/horch\/ui\/app\.js"/);
  assert.doesNotMatch(html, /data-dive="file:crates\/horch\/ui\/state\.js"/);
  assert.match(html, /<g[^>]*data-action="run-unfold" data-key="crates\/"[\s\S]*?fold · 2 quiet/);
});

test('an unfolded folder shows every box with quiet boxes dimmed, and a fold toggle', () => {
  const html = verdictHtml({ unfold: ['crates/'] });
  assert.match(rectOf(boxOf(html, 'crates/horch/ui/state.js')), /rb-box-folded/);
  assert.doesNotMatch(rectOf(boxOf(html, 'crates/horch/ui/app.js')), /rb-box-folded/);
  assert.match(html, /<button[^>]*data-action="run-refold" data-key="crates\/"[^>]*>fold crates\/<\/button>/);
});

test('clicking a folded box adds its top-level key to unfold in the URL state', () => {
  const ctx = fakeContext(['docs/']);
  treemap.actions['run-unfold'](fakeElement({ key: 'crates/' }), ctx);
  assert.deepEqual(ctx.calls, [[{ unfold: ['docs/', 'crates/'] }, { push: true }]]);
});

test('the fold toggle removes its key from unfold in the URL state', () => {
  const ctx = fakeContext(['docs/', 'crates/']);
  treemap.actions['run-refold'](fakeElement({ key: 'docs/' }), ctx);
  assert.deepEqual(ctx.calls, [[{ unfold: ['crates/'] }, { push: true }]]);
});

test('a god-file candidate box carries the dashed break down first border', () => {
  const changelog = boxOf(verdictHtml(), 'CHANGELOG.md');
  assert.match(rectOf(changelog), /rb-box-god/);
  assert.match(changelog, /break down first/);
  assert.doesNotMatch(rectOf(boxOf(mapHtml(), 'docs/README.md')), /rb-box-god/);
});

test('the Map tab shows every box unfolded, also in a folder that is quiet', () => {
  const html = mapHtml({ unfold: [] });
  assert.doesNotMatch(html, /run-unfold/);
  assert.match(html, /data-dive="file:docs\/README\.md"/);
  assert.match(html, /data-dive="file:docs\/adr\/README\.md"/);
  assert.match(html, /data-dive="file:crates\/horch\/ui\/state\.js"/);
});

test('the Map tab colours boxes by false-wait heat in Plan mode', () => {
  const html = mapHtml({ mode: 'plan' });
  assert.match(rectOf(boxOf(html, 'CHANGELOG.md')), /rb-fill-heat3/);
  assert.match(rectOf(boxOf(html, 'crates/horch/ui/app.js')), /rb-fill-heat1/);
  assert.match(rectOf(boxOf(html, 'docs/README.md')), /rb-fill-heat0/);
});

test('the Map tab colours boxes by friction sign share in Triage mode', () => {
  const html = mapHtml({ mode: 'triage' });
  assert.match(rectOf(boxOf(html, 'CHANGELOG.md')), /rb-fill-heat3/);
  assert.match(rectOf(boxOf(html, 'crates/horch/ui/app.js')), /rb-fill-heat2/);
  assert.match(rectOf(boxOf(html, 'docs/README.md')), /rb-fill-heat0/);
});

test('the Map tab colours boxes by live task state in Check-in mode', () => {
  const html = mapHtml({ mode: 'checkin' });
  assert.match(rectOf(boxOf(html, 'CHANGELOG.md')), /rb-fill-running/);
  assert.match(rectOf(boxOf(html, 'docs/README.md')), /rb-fill-queued/);
});

test('each Map box has a task-mix bar split by task state', () => {
  const changelog = boxOf(mapHtml(), 'CHANGELOG.md');
  const box = rectOf(changelog);
  const running = changelog.match(/<rect [^>]*rb-mix-bar rb-fill-running[^>]*>/)[0];
  const done = changelog.match(/<rect [^>]*rb-mix-bar rb-fill-done[^>]*>/)[0];
  assert.ok(Math.abs(numberAttribute(running, 'width') - 3 * numberAttribute(done, 'width')) < 0.2);
  assert.ok(Math.abs(numberAttribute(running, 'width') + numberAttribute(done, 'width') - numberAttribute(box, 'width')) < 0.2);
});

test('the Plan verdict has no task-mix bar', () => {
  assert.doesNotMatch(verdictHtml(), /rb-mix-bar/);
});

test('hostile text in paths, chains, causes and the verdict is escaped', () => {
  const verdict = planVerdict({
    verdict: { text: HOSTILE },
    resources: [resource(HOSTILE, { causes: [{ tag: HOSTILE, evidence: HOSTILE }], remedy: HOSTILE, runs: [HOSTILE] })],
    chains: [{ id: HOSTILE, items: [HOSTILE, 'T-2', 'T-3'], shared_paths: [HOSTILE], cost_s: 60 }],
    treemap: [{ key: HOSTILE, boxes: [box(HOSTILE, { wait_s: 60 }), box(`${HOSTILE}2`)] }]
  });
  for (const html of [verdictHtml({ verdict, unfold: [HOSTILE] }), mapHtml({ verdict })]) {
    assert.doesNotMatch(html, /<img/);
    assert.match(html, /&lt;img src=x&gt;/);
  }
});

const REAL_BOARD = new URL('./fixtures/run-board/board-active.json', import.meta.url);
const DIRTY_TEXT = ['[object Object]', 'NaN', 'undefined'];
const realBoard = () => JSON.parse(readFileSync(REAL_BOARD, 'utf8'));
const realPart = mode => ({
  board: realBoard(),
  state: { run: 'run-board-demo', mode, board: 'map', scope: 'run', unfold: [], dive: [] },
  agents: []
});
const realMapHtml = mode => treemap.render(realPart(mode), {});
const assertClean = html => DIRTY_TEXT.forEach(dirty => assert.ok(!html.includes(dirty), `renders ${dirty}`));

test('the Check-in Map of the real board colours the box of a running task and draws its task-mix bar', () => {
  const html = realMapHtml('checkin');
  assertClean(html);
  const core = boxOf(html, 'src/core.rs');
  assert.match(rectOf(core), /rb-fill-running/);
  assert.match(core, /rb-mix-bar rb-fill-running/);
  assert.match(core, /rb-mix-bar rb-fill-done/);
  assert.match(rectOf(boxOf(html, 'docs/')), /rb-fill-held/);
});

test('the Triage Map of the real board colours a box by the share of its tasks with a friction sign', () => {
  const html = realMapHtml('triage');
  assertClean(html);
  assert.match(rectOf(boxOf(html, 'src/core.rs')), /rb-fill-heat2/);
  assert.match(rectOf(boxOf(html, 'src/skills.rs')), /rb-fill-heat0/);
});

test('a Map box of the real board shows its short label and keeps the full path in its tooltip', () => {
  const core = boxOf(realMapHtml('plan'), 'src/core.rs');
  assert.match(realMapHtml('plan'), /<text[^>]*>core\.rs<\/text>/);
  assert.match(core, /<title>src\/core\.rs: /);
});

test('card 2 counts every contended resource and says that it shows only the top ones', () => {
  const html = verdictHtml({ verdict: planVerdict({ resources_total: 30 }) });
  assert.match(html, /2 · Break down first <span class="rb-n">30<\/span>/);
  assert.match(html, /Top 4 of 30\. Open a box of the resource map for the rest\./);
});

test('card 2 adds no top note when the board shows every contended resource', () => {
  const html = verdictHtml({ verdict: planVerdict({ resources_total: 4 }) });
  assert.match(html, /2 · Break down first <span class="rb-n">4<\/span>/);
  assert.doesNotMatch(html, /Top 4 of/);
});

const withMap = (part, treemapGroups) => ({ ...part, mapData: { treemap: treemapGroups } });
const FULL_MAP = [
  { key: 'docs/', boxes: [box('docs/README.md'), box('docs/adr/README.md'), box('docs/specs/run-board.md')] },
  { key: '(root)', boxes: [box('CHANGELOG.md'), box('justfile')] }
];

test('the Map tab draws the full map of the map route, not the folded treemap of the board', () => {
  const html = treemap.render(withMap(partOf({ board: 'map' }), FULL_MAP), {});
  assert.match(html, /data-dive="file:docs\/specs\/run-board\.md"/);
  assert.match(html, /data-dive="file:justfile"/);
  assert.doesNotMatch(html, /data-dive="file:crates\//);
});

function recordMapCall(calls, slug, params, signal) {
  calls.push([slug, params, signal]);
  return Promise.resolve({ treemap: FULL_MAP });
}

const fakeMapContext = calls => ({ api: { runMap: recordMapCall.bind(null, calls) } });
const failingMap = () => Promise.reject(new Error('down'));

test('the Map tab loads the full map with the run and scope, and the Verdict tab loads nothing', async () => {
  const calls = [];
  const ctx = fakeMapContext(calls);
  const map = await treemap.load(partOf({ board: 'map', scope: 'project' }), ctx, 'signal');
  const verdict = await treemap.load(partOf({ board: 'verdict' }), ctx, 'signal');
  assert.deepEqual(calls, [['run-a', { scope: 'project', as_of: undefined }, 'signal']]);
  assert.deepEqual(map, { treemap: FULL_MAP });
  assert.equal(verdict, null);
});

test('the Map tab keeps the board treemap when the map route fails', async () => {
  const ctx = { api: { runMap: failingMap } };
  assert.equal(await treemap.load(partOf({ board: 'map' }), ctx, null), null);
});

test('a group with 1 box draws its key as a header, so a root file is not read as part of the folder above it', () => {
  const groups = [{ key: '(root)', boxes: [box('CHANGELOG.md', { weight: 9 })] }, { key: 'docs/', boxes: [box('docs/README.md', { weight: 9 })] }];
  const html = mapHtml({ verdict: planVerdict({ treemap: groups }) });
  assert.match(html, /<text[^>]*>\(root\)<\/text>/);
});

function assertTwoMinutes(html) {
  assert.match(html, /2 m false wait/);
  assert.doesNotMatch(html, /0\.0 h/);
}

const twoMinuteVerdict = () => planVerdict({ resources: [resource('lib.rs', { wait_s: 120 })], treemap: [{ key: '(root)', boxes: [box('lib.rs', { wait_s: 120 })] }] });

test('a 2 minute false wait reads 2 m in the cost column and the map, not 0.0 h', () => {
  const verdict = twoMinuteVerdict();
  [verdictHtml({ verdict }), mapHtml({ verdict })].forEach(assertTwoMinutes);
});

const REAL_MAP = new URL('./fixtures/run-board/map-active.json', import.meta.url);
const pathOf = item => item.path;
const boxPaths = group => group.boxes.map(pathOf);
const assertHasBox = (html, path) => assert.match(html, new RegExp(`data-dive="file:${path.replaceAll('.', '\\.')}"`));

test('the Map tab renders the real JSON of the map route with every resource box', () => {
  const map = JSON.parse(readFileSync(REAL_MAP, 'utf8'));
  const html = treemap.render({ ...realPart('plan'), mapData: map }, {});
  assertClean(html);
  const paths = map.treemap.flatMap(boxPaths);
  assert.ok(paths.length > 0);
  paths.forEach(assertHasBox.bind(null, html));
});

const skillBox = (name, file) => box(`skills/${name}/${file}`, { label: `${name}/${file}`, weight: 2 });
const SKILL_NAMES = Array.from({ length: 40 }, (_, index) => `sk${index}`);
const skillFiles = name => [skillBox(name, 'SKILL.md'), skillBox(name, 'graph/logic.yaml'), skillBox(name, 'references/')];
const LARGE_MAP = [
  { key: 'skills/', boxes: SKILL_NAMES.flatMap(skillFiles) },
  { key: 'crates/', boxes: [box('crates/horch/src/telemetry/a.rs', { label: 'telemetry/query/run_board/alpha_part.rs', weight: 12 }), box('crates/horch/src/telemetry/b.rs', { label: 'telemetry/query/run_board/beta_part.rs', weight: 12 })] }
];
const largeMapHtml = () => treemap.render(withMap(partOf({ board: 'map' }), LARGE_MAP), {});
const drawnLabels = html => [...html.matchAll(/<text[^>]*>([^<]*)<\/text>/g)].map(match => match[1]);

const PART_NAMES = ['alpha', 'beta', 'gamma', 'delta', 'epsilon', 'zeta', 'eta', 'theta', 'iota', 'kappa', 'lambda', 'mu'];
const partBox = name => box(`crates/horch/src/telemetry/query/run_board/${name}_part.rs`, { label: `telemetry/query/run_board/${name}_part.rs` });
const NARROW_MAP = [{ key: 'crates/', boxes: PART_NAMES.map(partBox) }];
const narrowMapHtml = () => treemap.render(withMap(partOf({ board: 'map' }), NARROW_MAP), {});

const isCut = text => text.endsWith('…');
const isRepeat = (text, index, labels) => labels.indexOf(text) !== index;
const SKILL_FOLDERS = new Set(SKILL_NAMES.map(name => `${name}/`));
const isSkillFolder = text => SKILL_FOLDERS.has(text);
const assertBoxIn = html => item => assertHasBox(html, item.path);

test('the full Map draws no cut label', () => {
  const labels = [...drawnLabels(largeMapHtml()), ...drawnLabels(narrowMapHtml())];
  assert.ok(labels.length > 0);
  assert.deepEqual(labels.filter(isCut), []);
});

test('the full Map draws no 2 labels with the same text', () => {
  assert.deepEqual(drawnLabels(narrowMapHtml()).filter(isRepeat), []);
});

test('the full Map groups the small boxes of 1 folder under that folder label', () => {
  const html = largeMapHtml();
  assert.ok(drawnLabels(html).some(isSkillFolder));
  SKILL_NAMES.flatMap(skillFiles).forEach(assertBoxIn(html));
});

const shortBox = name => box(`crates/horch/ui/${name}.js`, { label: `${name}.js`, weight: 6 });
const SHORT_NAMES = ['app', 'api', 'state', 'tables', 'charts', 'dialogs'];
const tallClusterHtml = () => treemap.render(withMap(partOf({ board: 'map' }), [{ key: 'crates/', boxes: [...SHORT_NAMES.map(shortBox), box('crates/horch/ui/a_very_long_file_name_that_never_fits_anywhere.js', { weight: 1 })] }]), {});

const assertLabelled = labels => text => assert.ok(labels.includes(text), `${text} in ${labels.join(',')}`);
const fileName = name => `${name}.js`;

test('a tall folder keeps its own label and the labels of the boxes that fit below it', () => {
  const labels = drawnLabels(tallClusterHtml());
  ['horch/ui/', ...SHORT_NAMES.map(fileName)].forEach(assertLabelled(labels));
});

const GOD_FILE = {
  current_owners: 5, chain_len: 3, sole_chain_len: 2,
  ledger: { window_runs: 20, past_owners: 30, past_runs: 7, past_waits: 8, past_conflicts: 1 },
  git: { git_task_branches: 63, git_runs: 9, lines_added: 1471, lines_deleted: 86, git_net_growth_lines: 1385, exists_at_head: true, current_lines: 1206 },
  git_source: { status: 'available' }
};
const godRowHtml = (extra = {}) => {
  const god = resource('CHANGELOG.md', { break_down_first: true, god_file: { ...GOD_FILE, ...extra } });
  return verdictHtml({ verdict: planVerdict({ resources: [god, resource('docs/a.md')], treemap: [] }) }).match(/<tr class="rb-god-row">[\s\S]*?<\/tr>/g);
};

test('card 2 shows the numbers of the map, the past runs and git below a break down first file, and below no other', () => {
  const rows = godRowHtml();
  assert.equal(rows.length, 1);
  assert.match(rows[0], /This map<\/dt><dd>5 tasks own it · longest chain through it: 3 tasks · longest chain on it alone: 2 tasks</);
  assert.match(rows[0], /Past runs<\/dt><dd>30 tasks in 7 of the last 20 runs · 8 waits · 1 landing conflict</);
  assert.match(rows[0], /Git history<\/dt><dd>63 task branches in 9 runs · \+1,471 −86 lines, net \+1,385 · 1,206 lines now</);
});

test('the evidence of card 2 is worded as input for a judgement', () => {
  assert.match(godRowHtml()[0], /Evidence for your judgement/);
  assert.doesNotMatch(godRowHtml()[0], /error|refused|must/i);
});

test('the evidence says when git has no history, when it is partial and when the file is gone', () => {
  assert.match(godRowHtml({ git_source: { status: 'not_a_git_repo' } })[0], /Git history<\/dt><dd>no git history to read</);
  assert.match(godRowHtml({ git_source: { status: 'all_commits_missing' } })[0], /Git history<\/dt><dd>the commits of these runs are not in the repository</);
  assert.match(godRowHtml({ git_source: { status: 'partial', missing_runs: 2, missing_commits: 3, timed_out_runs: 1 } })[0], /1,206 lines now · part of the history is missing</);
  assert.match(godRowHtml({ git: { ...GOD_FILE.git, git_net_growth_lines: -40, exists_at_head: false, current_lines: null } })[0], /net −40 · not in the project now</);
});

test('the project scope counts no task of 1 map, so the evidence says that and not 0 tasks', () => {
  assert.match(godRowHtml({ current_owners: 0, chain_len: 0, sole_chain_len: 0 })[0], /This map<\/dt><dd>not counted in the project scope</);
});

const renderRealPlan = () => plan.render(realPart('plan'), {});

test('card 2 renders the god-file evidence of the real board', () => {
  const html = assertCleanRender(renderRealPlan);
  assert.match(html, /rb-god-row[\s\S]*This map[\s\S]*Past runs[\s\S]*Git history/);
});

const manyPaths = count => Array.from({ length: count }, (_, index) => `crates/part_${index}/lib.rs`);
const chainHtml = paths => verdictHtml({ verdict: planVerdict({ chains: [{ ...CHAINS[0], shared_paths: paths }], treemap: [] }) }).match(/id="plan-card-3"[\s\S]*?<\/section>/)[0];

test('a chain row shows 3 shared paths and a count, and keeps the others in a closed disclosure outside its button', () => {
  const html = chainHtml(manyPaths(120));
  const [shown, hidden] = html.split('<details');
  assert.equal(shown.match(/part_\d+/g).length, 3);
  assert.equal(hidden.match(/part_\d+/g).length, 117);
  assert.match(hidden, /^ class="rb-paths"><summary[^>]*>\+117 more<\/summary>/);
  assert.doesNotMatch(html.match(/<button[\s\S]*?<\/button>/)[0], /<details|part_/);
});

test('a chain row with 3 shared paths has no disclosure', () => {
  assert.doesNotMatch(chainHtml(manyPaths(3)), /<details/);
});

const pathSummary = details => ({ dataset: { key: 'chain:0' }, closest: () => details });

test('an opened list of shared paths stays open when the board draws again', () => {
  formatActions['run-paths'](pathSummary({ open: false }));
  assert.match(chainHtml(manyPaths(5)), /<details class="rb-paths" open>/);
  formatActions['run-paths'](pathSummary({ open: true }));
  assert.doesNotMatch(chainHtml(manyPaths(5)), /<details class="rb-paths" open>/);
});

test('a long shared path can break after each folder, so the narrow card does not cut it', () => {
  assert.match(chainHtml(['crates/horch-core/tests/parallel_map/shared_worktree_schema.rs']), /parallel_map\/<\/span><wbr><span class="rb-seg">shared_worktree_schema\.rs/);
});

const RUNS_CSS = readFileSync(new URL('../ui/runs.css', import.meta.url), 'utf8');

test('the text of a row wraps, so a narrow card never cuts the task id', () => {
  const rule = RUNS_CSS.match(/^\.rb-what \{[^}]*\}/m)[0];
  assert.doesNotMatch(rule, /nowrap|ellipsis|hidden/);
  assert.match(rule, /overflow-wrap: anywhere/);
});

const HOT_BOXES = ['wait_reason', 'searches_of_the_ledger', 'mod', 'land_evidence'].map(name => box(`src/${name}.rs`, { label: `${name}.rs`, friction_share: 0.6 }));
const QUIET_BOXES = Array.from({ length: 116 }, (_, index) => box(`src/quiet_file_number_${index}.rs`));
const hotMapHtml = (mode, groups = [{ key: 'src/', boxes: [...HOT_BOXES, ...QUIET_BOXES] }]) => treemap.render(withMap(partOf({ mode, board: 'map' }), groups), {});
const textBlocks = html => [...html.matchAll(/<text[^>]*>([\s\S]*?)<\/text>/g)].map(match => match[1].replace(/<[^>]*>/g, ''));
const keyRows = html => [...(html.match(/<ol class="rb-map-key[\s\S]*?<\/ol>/)?.[0] ?? '').matchAll(/<li><span class="rb-n">(\d+)<\/span>[\s\S]*?data-dive="file:([^"]+)"/g)].map(match => [match[1], match[2]]);

const numberOfPath = ([number, path]) => [path, number];
const assertNamedOnce = (texts, numbers) => item => assert.ok(texts.includes(item.label) !== texts.includes(numbers.get(item.path)), item.path);

test('every hot box of the Map has its name in the box, or a number that the list below the map names', () => {
  const html = hotMapHtml('triage');
  const texts = textBlocks(html);
  const numbers = new Map(keyRows(html).map(numberOfPath));
  assert.ok(texts.includes('wait_reason.rs'));
  assert.ok(numbers.size > 0);
  HOT_BOXES.forEach(assertNamedOnce(texts, numbers));
});

test('a Map with no hot box draws no list of numbers', () => {
  assert.doesNotMatch(hotMapHtml('triage', TREEMAP.slice(2)), /rb-map-key/);
});

const hotModFile = folder => box(`src/${folder}/mod.rs`, { label: 'mod.rs', friction_share: 0.6 });
const timesDrawn = (html, text) => textBlocks(html).reduce((count, line) => count + Number(line === text), 0);

test('2 hot boxes with the same short name are both named: 1 in the box and 1 by its number', () => {
  const html = hotMapHtml('triage', [{ key: 'src/', boxes: ['a', 'b'].map(hotModFile) }]);
  assert.deepEqual([timesDrawn(html, 'mod.rs'), timesDrawn(html, '1')], [1, 1]);
  assert.equal(keyRows(html).length, 1);
});

test('the hot boxes of the live Map are those with held, running or landing work', () => {
  const live = box('src/a_very_long_name_that_has_no_room.rs', { mix: { running: 1, done: 4 }, weight: 1 });
  const queued = box('src/another_long_name_that_has_no_room.rs', { mix: { queued: 1 }, weight: 1 });
  assert.deepEqual(keyRows(hotMapHtml('checkin', [{ key: 'src/', boxes: [live, queued, ...QUIET_BOXES] }])), [['1', live.path]]);
});

test('a hot box whose name is the header of its group gets no number', () => {
  const name = '(exclusive task, parallel=0)';
  assert.doesNotMatch(verdictHtml({ verdict: planVerdict({ treemap: [{ key: name, boxes: [box(name, { wait_s: 60 })] }] }) }), /rb-map-key/);
});

test('a hot folder box with the name of its group is named in the box when the group has other boxes', () => {
  const boxes = [box('skills/', { friction_share: 0.6 }), box('skills/hark/')];
  assert.equal(timesDrawn(hotMapHtml('triage', [{ key: 'skills/', boxes }]), 'skills/'), 2);
});

test('a map that is too narrow to read draws no label, and each box keeps its title and its name for a screen reader', () => {
  assert.match(RUNS_CSS, /@container rb-map \(max-width: \d+px\) \{\s*\.rb-map-label, \.rb-map-key \{ display: none \}/);
  assert.match(hotMapHtml('triage'), /<div class="rb-map"><svg/);
  const hot = boxOf(hotMapHtml('triage'), 'src/mod.rs');
  assert.match(hot, /aria-label="src\/mod\.rs: /);
  assert.match(hot, /<title>src\/mod\.rs: /);
});
