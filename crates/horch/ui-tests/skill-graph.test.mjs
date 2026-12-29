import assert from 'node:assert/strict';
import { test } from 'node:test';
import skillGraph from '../ui/views/skill-graph.js';
import { ApiError } from '../ui/api.js';
import { decode } from '../ui/state.js';

const HOSTILE = '<img src=x>';
const FROM = '2026-11-30T00:00:00.000Z';
const TO = '2026-12-01T00:00:00.000Z';
const SIGNAL = new AbortController().signal;
const NO_RATE = { load_count: 0, eligible_sessions: 0, load_rate: null };
const NO_REPORTS = { tasks: 0, done: 0, skipped: 0, blocked: 0, unreported: 0, done_rate: null, skipped_rate: null, blocked_rate: null, unreported_rate: null };

const SUMMARY = {
  teammates: 2, skills: 3, links: 3, strong: 2, weak: 1, fresh: 1, stale: 1, missing: 1,
  gaps: { high: 1, medium: 1, low: 1 }, sessions: 0, loads: 0, step_reports: 0, load_sources: [],
  teammate_names: ['frontend-developer', 'rust-developer'], skill_ids: ['check', 'tdd', 'web-platform-guides'], from: FROM, to: TO
};

const EXPECTS = { link_type: 'expects', strength: 'strong', class: 'gating' };
const IN_PHASE = { link_type: 'in_phase', strength: 'strong', class: 'gating' };
const MAY_USE = { link_type: 'may_use', strength: 'weak', class: 'informational' };
const link = (teammate, skill, type, extra = {}) => ({ teammate, skill, when: [], ...NO_RATE, ...type, ...extra });

const MEASURED = { load_count: 3, eligible_sessions: 4, load_rate: 0.75 };

const TEAMMATE = {
  name: 'rust-developer', sessions: 4, load_sources: ['skills_read'], from: FROM, to: TO,
  links: [
    link('rust-developer', 'tdd', EXPECTS, { ...MEASURED, when: [{ file_glob: '*.rs' }, 'always'] }),
    link('rust-developer', 'check', IN_PHASE, { ...MEASURED, when: [{ phase: 'implementation' }] }),
    link('rust-developer', HOSTILE, MAY_USE)
  ],
  skills: [
    { id: 'tdd', kind: 'procedure', intent: 'Prove a test detects 1 behavior.', digest: 'fresh' },
    { id: 'check', kind: 'procedure', intent: 'Check delivered work.', digest: 'stale' },
    { id: HOSTILE, kind: null, intent: null, digest: 'missing' }
  ],
  findings: [{ severity: 'low', kind: 'overloaded_expected', node: 'teammate:rust-developer', impact: 4, detail: 'expects 4 skills', teammate: 'rust-developer', skill: null }]
};

const step = (id, needs = [], reports = NO_REPORTS) => ({
  id, when: `when ${id}`, do: `do ${id}`, check: `check ${id}`, needs, optional: false, report_skip_reason: false,
  source: { file: 'SKILL.md', section: 'Steps' }, reports
});

const DONE_REPORTS = { ...NO_REPORTS, tasks: 4, done: 3, skipped: 1, done_rate: 0.75, skipped_rate: 0.25, blocked_rate: 0, unreported_rate: 0 };

const SKILL = {
  id: 'tdd', intent: 'Prove a test detects 1 behavior.', kind: 'procedure', digest: 'stale', load_sources: [], loads: 0, tasks: 0, from: FROM, to: TO,
  triggers: [
    { phrase: 'regression test', when: 'behavior changes', depth: 0, source: { file: 'SKILL.md' } },
    { phrase: 'fix a bug', when: 'bug fix', depth: 1, source: { file: 'SKILL.md', section: 'Tdd' } }
  ],
  teammates: [link('rust-developer', 'tdd', EXPECTS, MEASURED), link('frontend-developer', 'tdd', MAY_USE)],
  outgoing: [{ from: 'tdd', to: 'check', type: 'composes_with', class: 'informational', when: [], reason: 'check verifies the change' }],
  incoming: [{ from: 'debug', to: 'tdd', type: 'depends_on', class: 'gating', when: ['a test fails'], reason: 'debug needs a red test' }],
  scenes: [
    { id: 'prepare', type: 'PREPARE', goal: 'Name 1 behavior.', entry_conditions: [], exit_conditions: [], steps: [step('pick-behavior', [], DONE_REPORTS)] },
    { id: 'red', type: 'ACT', goal: 'Write the test.', entry_conditions: [], exit_conditions: [], steps: [step('write-test', ['pick-behavior']), step('see-red', ['write-test'])] }
  ],
  topics: [],
  findings: [{ code: 'missing_verify', severity: 'medium', detail: 'No verify scene.', target: 'red' }]
};

const REFERENCE = {
  ...SKILL, id: 'web-platform-guides', kind: 'reference', digest: 'missing', scenes: [], outgoing: [], incoming: [], findings: [],
  topics: [{ id: 'guide-format', title: 'Guide format', triggers: ['Use when', 'Fallback'], summary: 'Each guide has 6 parts.', source: { file: 'SKILL.md', section: 'Precedence' } }]
};

const gap = (severity, kind, node, extra) => ({ severity, kind, node, impact: 1, detail: `${kind} on ${node}`, teammate: null, skill: null, ...extra });

const GAPS = {
  from: FROM, to: TO,
  gaps: [
    gap('high', 'unlinked_skill', 'skill:audio-review', { skill: 'audio-review' }),
    gap('medium', 'stale_graph', 'skill:tdd', { skill: 'tdd' }),
    gap('low', 'overloaded_expected', 'teammate:rust-developer', { teammate: 'rust-developer' })
  ]
};

function same(value) {
  return value;
}

function reject(message, status) {
  throw new ApiError(message, status);
}

const USES = { workflows: [
  { id: 'ship', name: `Ship ${HOSTILE}`, source: 'yours', skills: ['tdd'], teammates: [] },
  { id: 'other', name: 'Other flow', source: 'yours', skills: ['check'], teammates: [] },
  { id: 'wf-bug-fix', name: 'Fix a bug', source: 'built-in', skills: ['tdd'], teammates: [] }
] };
const ROUTES = { workflows: same.bind(null, USES), graphSummary: same.bind(null, SUMMARY), graphTeammate: same.bind(null, TEAMMATE), graphSkill: same.bind(null, SKILL), graphGaps: same.bind(null, GAPS) };
const replying = (name, reply) => ({ ...ROUTES, [name]: reply });
const replyingWith = (name, body) => replying(name, same.bind(null, body));

async function recordReply(calls, replies, name, ...args) {
  calls.push([name, ...args]);
  return replies[name](...args);
}

const replier = (calls, replies, name) => recordReply.bind(null, calls, replies, name);
const fakeApi = (calls, replies = ROUTES) => ({
  graphSummary: replier(calls, replies, 'graphSummary'), graphTeammate: replier(calls, replies, 'graphTeammate'),
  workflows: replier(calls, replies, 'workflows'), graphSkill: replier(calls, replies, 'graphSkill'), graphGaps: replier(calls, replies, 'graphGaps')
});

const stateFor = search => ({ ...decode(`?view=skill-graph&from=${FROM}&to=${TO}&${search}`), sorts: {}, expanded: [] });
const RANGE = { from: FROM, to: TO };
const pusher = list => list.push.bind(list);

function contextFor(search, replies) {
  const calls = [];
  const moves = [];
  return { calls, moves, api: fakeApi(calls, replies), state: stateFor(search), navigate: pusher(moves) };
}

async function shown(search, replies) {
  const ctx = contextFor(search, replies);
  const data = await skillGraph.load(ctx, SIGNAL);
  return { ctx, data, markup: skillGraph.render(data, ctx) };
}

function assertClean(markup) {
  assert.equal(typeof markup, 'string');
  assert.doesNotMatch(markup, /NaN|Infinity|undefined|null|\[object/);
  assert.doesNotMatch(markup, /<img|<script|\sstyle=|\son[a-z]+=/i);
}

const pivots = (markup, mode) => [...markup.matchAll(new RegExp(`data-action="pivot" data-mode="${mode}" data-target="([^"]*)"`, 'g'))].map(match => match[1]);
const svgOf = (markup, label) => markup.split(`aria-label="${label}`)[1]?.split('</svg>')[0] ?? '';
const fakeButton = dataset => ({ dataset });
const mateLink = (_, i) => link(`mate-${String(i).padStart(2, '0')}`, 'tdd', EXPECTS);
const manyMates = count => Array.from({ length: count }, mateLink);
const statPattern = label => new RegExp(`<small>${label}</small>`);
const hasStat = markup => label => assert.match(markup, statPattern(label));
const contains = markup => text => assert.ok(markup.includes(text), text);
const idleLink = row => ({ ...row, ...NO_RATE });
const IDLE = replyingWith('graphTeammate', { ...TEAMMATE, sessions: 0, links: TEAMMATE.links.map(idleLink) });
const STAT_LABELS = ['Links', 'Strong', 'Weak', 'Sessions', 'Skills loaded', 'Findings'];
const STEP_TEXTS = ['when write-test', 'do write-test', 'check write-test', 'pick-behavior', 'SKILL.md#Steps', 'done 75.0% · skipped 25.0% of 4', 'no reports'];

class FakeRow {
  constructor() {
    this.log = [];
  }
  scrollIntoView() {
    this.log.push('scroll');
  }
  focus() {
    this.log.push('focus');
  }
}

function recordLookup(lookups, row, id) {
  lookups.push(id);
  return row;
}

const stepButton = (lookups, row) => ({ dataset: { step: 'write-test' }, ownerDocument: { getElementById: recordLookup.bind(null, lookups, row) } });

test('teammate mode loads the summary and the named teammate with the time range and the signal', async () => {
  const { ctx } = await shown('teammate=rust-developer');
  assert.deepEqual(ctx.calls, [['graphSummary', RANGE, SIGNAL], ['graphTeammate', 'rust-developer', RANGE, SIGNAL]]);
});

test('teammate mode without a teammate opens the first teammate of the summary', async () => {
  const { ctx } = await shown('');
  assert.equal(ctx.calls[1][1], 'frontend-developer');
});

test('skill mode loads the named skill', async () => {
  const { ctx } = await shown('mode=skill&skill=tdd');
  assert.deepEqual(ctx.calls[1], ['graphSkill', 'tdd', RANGE, SIGNAL]);
});

test('gaps mode loads the gap report', async () => {
  const { ctx } = await shown('mode=gaps');
  assert.deepEqual(ctx.calls[1], ['graphGaps', RANGE, SIGNAL]);
});

test('an unknown teammate renders a not-found message and the picker', async () => {
  const replies = replying('graphTeammate', reject.bind(null, 'no teammate `nobody`', 404));
  const { markup } = await shown('teammate=nobody', replies);
  assert.match(markup, /No teammate named nobody/);
  assert.match(markup, /<datalist id="skill-graph-teammates">/);
  assertClean(markup);
});

test('a server error other than 404 fails the load', async () => {
  const replies = replying('graphSkill', reject.bind(null, 'boom', 500));
  await assert.rejects(skillGraph.load(contextFor('mode=skill&skill=tdd', replies), SIGNAL), { status: 500 });
});

test('the mode switch marks the current mode and offers all 3 modes', async () => {
  const { markup } = await shown('mode=skill&skill=tdd');
  assert.match(markup, /data-action="mode" data-mode="skill" aria-pressed="true"/);
  assert.match(markup, /data-action="mode" data-mode="teammate" aria-pressed="false"/);
  assert.match(markup, /data-action="mode" data-mode="gaps" aria-pressed="false"/);
});

test('teammate mode renders a searchable picker of every teammate', async () => {
  const { markup } = await shown('teammate=rust-developer');
  assert.match(markup, /<form data-action="pick" data-mode="teammate"/);
  assert.match(markup, /<input type="search" name="target" list="skill-graph-teammates" value="rust-developer"/);
  assert.match(markup, /<option value="frontend-developer">/);
});

test('teammate mode renders the summary metrics', async () => {
  const { markup } = await shown('teammate=rust-developer');
  STAT_LABELS.forEach(hasStat(markup));
});

test('the teammate graph centers the teammate and draws 1 pivot node for each linked skill', async () => {
  const { markup } = await shown('teammate=rust-developer');
  const svg = svgOf(markup, 'Skills linked to rust-developer');
  assert.match(svg, /class="graph-node graph-center"/);
  assert.deepEqual(pivots(svg, 'skill'), ['tdd', 'check', '&lt;img src=x&gt;']);
});

test('the teammate graph groups the links by strength and class', async () => {
  const svg = svgOf((await shown('teammate=rust-developer')).markup, 'Skills linked to rust-developer');
  assert.match(svg, />Strong · gating</);
  assert.match(svg, />Weak · informational</);
  assert.match(svg, /class="graph-edge edge-strong edge-gating"/);
  assert.match(svg, /class="graph-edge edge-weak edge-informational"/);
});

test('the teammate graph labels each edge with its load rate', async () => {
  const svg = svgOf((await shown('teammate=rust-developer')).markup, 'Skills linked to rust-developer');
  assert.match(svg, /<text class="edge-label"[^>]*>75\.0% \(3\/4\)<\/text>/);
  assert.match(svg, /<text class="edge-label no-data"[^>]*>no data<\/text>/);
});

test('the link table shows the when conditions and pivots each row to its skill', async () => {
  const { markup } = await shown('teammate=rust-developer');
  const table = markup.split('aria-label="skill-graph-links table"')[1];
  assert.match(table, /file_glob: \*\.rs · always/);
  assert.match(table, /phase: implementation/);
  assert.deepEqual(pivots(table, 'skill'), ['tdd', 'check', '&lt;img src=x&gt;']);
});

test('the link table sorts by the sort state', async () => {
  const ctx = contextFor('teammate=rust-developer');
  ctx.state.sorts = { 'skill-graph-links': { index: 0, direction: 1 } };
  const markup = skillGraph.render(await skillGraph.load(ctx, SIGNAL), ctx);
  const table = markup.split('aria-label="skill-graph-links table"')[1];
  assert.deepEqual(pivots(table, 'skill'), ['&lt;img src=x&gt;', 'check', 'tdd']);
});

test('the teammate findings list each gap', async () => {
  const { markup } = await shown('teammate=rust-developer');
  assert.match(markup, /expects 4 skills/);
});

test('a teammate with no links says so', async () => {
  const replies = replyingWith('graphTeammate', { ...TEAMMATE, links: [], skills: [], findings: [] });
  const { markup } = await shown('teammate=rust-developer', replies);
  assert.match(markup, /rust-developer links no skills\./);
  assertClean(markup);
});

test('skill mode renders the digest badge, kind and intent', async () => {
  const { markup } = await shown('mode=skill&skill=tdd');
  assert.match(markup, /<span class="digest digest-stale">stale<\/span>/);
  assert.match(markup, /Prove a test detects 1 behavior\./);
  assert.match(markup, /procedure/);
});

test('skill mode renders the category badge of the skill', async () => {
  const { markup } = await shown('mode=skill&skill=tdd', replyingWith('graphSkill', { ...SKILL, category: 'rust' }));
  assert.match(markup, /<span class="badge category">rust<\/span>/);
});

test('skill mode with no category renders no category badge', async () => {
  const { markup } = await shown('mode=skill&skill=tdd', replyingWith('graphSkill', { ...SKILL, category: null }));
  assert.doesNotMatch(markup, /class="badge category"/);
  assertClean(markup);
});

test('teammate mode names the categories of the teammate', async () => {
  const { markup } = await shown('teammate=rust-developer', replyingWith('graphTeammate', { ...TEAMMATE, categories: ['rust', 'backend'] }));
  assert.match(markup, /<p>Categories: rust, backend<\/p>/);
});

test('teammate mode with no categories names none', async () => {
  const { markup } = await shown('teammate=rust-developer', replyingWith('graphTeammate', { ...TEAMMATE, categories: [] }));
  assert.doesNotMatch(markup, /Categories:/);
});

test('a hostile category is escaped', async () => {
  const { markup } = await shown('teammate=rust-developer', replyingWith('graphTeammate', { ...TEAMMATE, categories: [HOSTILE] }));
  assert.match(markup, /Categories: &lt;img src=x&gt;/);
});

test('skill mode marks the triggers of a deep branch', async () => {
  const { markup } = await shown('mode=skill&skill=tdd');
  assert.match(markup, /<li class="trigger deep">[\s\S]*?fix a bug[\s\S]*?depth 1[\s\S]*?SKILL\.md#Tdd/);
  assert.match(markup, /<li class="trigger">[\s\S]*?regression test/);
});

test('the skill neighbor graph puts teammates left and typed skill neighbors right, each a pivot', async () => {
  const svg = svgOf((await shown('mode=skill&skill=tdd')).markup, 'Teammates and skills around tdd');
  assert.deepEqual(pivots(svg, 'teammate'), ['rust-developer', 'frontend-developer']);
  assert.deepEqual(pivots(svg, 'skill'), ['check', 'debug']);
  assert.match(svg, />composes with →</);
  assert.match(svg, />← depends on</);
});

test('the skill neighbor graph caps a long teammate list and counts the rest', async () => {
  const replies = replyingWith('graphSkill', { ...SKILL, teammates: manyMates(30) });
  const svg = svgOf((await shown('mode=skill&skill=tdd', replies)).markup, 'Teammates and skills around tdd');
  assert.equal(pivots(svg, 'teammate').length, 12);
  assert.match(svg, /\+18 more teammates/);
});

test('the flowchart draws 1 node for each step and 1 edge for each needs entry', async () => {
  const svg = svgOf((await shown('mode=skill&skill=tdd')).markup, 'Steps of tdd');
  assert.deepEqual([...svg.matchAll(/data-action="step" data-step="([^"]*)"/g)].map(match => match[1]), ['pick-behavior', 'write-test', 'see-red']);
  assert.equal([...svg.matchAll(/class="graph-edge needs-edge"/g)].length, 2);
  assert.match(svg, />PREPARE</);
});

test('the step table shows when, do, check, needs, source and the report rates', async () => {
  const { markup } = await shown('mode=skill&skill=tdd');
  const table = markup.split('aria-label="skill-graph-steps table"')[1];
  STEP_TEXTS.forEach(contains(table));
});

test('the step action focuses the row of that step', () => {
  const row = new FakeRow();
  const lookups = [];
  skillGraph.actions.step(stepButton(lookups, row));
  assert.deepEqual(lookups, ['skill-graph-step-write-test']);
  assert.deepEqual(row.log, ['scroll', 'focus']);
});

test('the skill findings list each finding with its target', async () => {
  const { markup } = await shown('mode=skill&skill=tdd');
  assert.match(markup, /No verify scene\./);
  assert.match(markup, /missing verify/);
});

test('a reference skill lists its topics', async () => {
  const replies = replyingWith('graphSkill', REFERENCE);
  const { markup } = await shown('mode=skill&skill=web-platform-guides', replies);
  assert.match(markup, /<span class="digest digest-missing">missing<\/span>/);
  assert.match(markup, /Guide format[\s\S]*Each guide has 6 parts\.[\s\S]*Use when · Fallback[\s\S]*SKILL\.md#Precedence/);
  assert.doesNotMatch(markup, /Steps of web-platform-guides/);
  assertClean(markup);
});

test('gaps mode renders severity and category chips with their counts', async () => {
  const { markup } = await shown('mode=gaps');
  assert.match(markup, /data-action="gap-filter" data-key="severity" data-value="" aria-pressed="true">All 3</);
  assert.match(markup, /data-action="gap-filter" data-key="severity" data-value="high" aria-pressed="false">High 1</);
  assert.match(markup, /data-action="gap-filter" data-key="gap" data-value="stale_graph" aria-pressed="false">Stale graph 1</);
});

test('gaps mode ranks the rows and links each one to its skill or teammate', async () => {
  const { markup } = await shown('mode=gaps');
  assert.deepEqual(pivots(markup, 'skill'), ['audio-review', 'tdd']);
  assert.deepEqual(pivots(markup, 'teammate'), ['rust-developer']);
});

test('the severity chip keeps only the gaps of that severity', async () => {
  const { markup } = await shown('mode=gaps&severity=medium');
  assert.deepEqual(pivots(markup, 'skill'), ['tdd']);
  assert.deepEqual(pivots(markup, 'teammate'), []);
  assert.match(markup, /Showing 1 of 3 gaps/);
});

test('the category chip and the search keep only matching gaps', async () => {
  assert.deepEqual(pivots((await shown('mode=gaps&gap=unlinked_skill')).markup, 'skill'), ['audio-review']);
  assert.deepEqual(pivots((await shown('mode=gaps&q=RUST')).markup, 'teammate'), ['rust-developer']);
});

test('a gap search with no match says so', async () => {
  const { markup } = await shown('mode=gaps&q=zzz');
  assert.match(markup, /No gaps match these filters\./);
});

test('a pivot navigates to the mode and target of the node', () => {
  const ctx = contextFor('');
  skillGraph.actions.pivot(fakeButton({ mode: 'skill', target: 'tdd' }), ctx);
  assert.deepEqual(ctx.moves, [[['mode', 'skill'], ['skill', 'tdd']]]);
});

test('the mode switch navigates to the mode', () => {
  const ctx = contextFor('');
  skillGraph.actions.mode(fakeButton({ mode: 'gaps' }), ctx);
  assert.deepEqual(ctx.moves, [[['mode', 'gaps']]]);
});

test('a gap chip navigates to its filter value', () => {
  const ctx = contextFor('mode=gaps');
  skillGraph.actions['gap-filter'](fakeButton({ key: 'severity', value: 'high' }), ctx);
  assert.deepEqual(ctx.moves, [[['severity', 'high']]]);
});

test('the picker form navigates to the trimmed name', () => {
  const ctx = contextFor('');
  const form = { dataset: { mode: 'teammate' }, elements: { target: { value: '  rust-developer ' } } };
  skillGraph.actions.pick(form, ctx);
  assert.deepEqual(ctx.moves, [[['mode', 'teammate'], ['teammate', 'rust-developer']]]);
});

test('the gap search form navigates to the search text', () => {
  const ctx = contextFor('mode=gaps');
  skillGraph.actions['gap-search']({ elements: { q: { value: ' tdd ' } } }, ctx);
  assert.deepEqual(ctx.moves, [[['q', 'tdd']]]);
});

for (const search of ['teammate=rust-developer', 'mode=skill&skill=tdd', 'mode=gaps']) {
  test(`${search} renders 0 sessions and 0 step reports without NaN, undefined or null text`, async () => assertClean((await shown(search, IDLE)).markup));
}

test('a link with 0 eligible sessions shows no data for its load rate', async () => {
  assert.match((await shown('teammate=rust-developer', IDLE)).markup, /no data/);
});

test('a step with 0 reports shows no reports', async () => {
  assert.match((await shown('mode=skill&skill=tdd', IDLE)).markup, /no reports/);
});

test('an empty graph with no teammates and no skills renders the picker and an empty note', async () => {
  const empty = replyingWith('graphSummary', { ...SUMMARY, teammate_names: [], skill_ids: [] });
  const { ctx, markup } = await shown('', empty);
  assert.equal(ctx.calls.length, 1);
  assert.match(markup, /The roster has no teammates\./);
  assertClean(markup);
});

test('the skill page lists the named workflows that use the skill and escapes their names', async () => {
  const { markup } = await shown('mode=skill&skill=tdd');
  assert.match(markup, /data-action="workflow" data-id="ship">Ship &lt;img/);
  assert.doesNotMatch(markup, /Other flow|Fix a bug/);
  assertClean(markup);
});

test('the skill page says so when the workflows cannot be read', async () => {
  const { markup } = await shown('mode=skill&skill=tdd', replying('workflows', reject.bind(null, 'busy', 503)));
  assert.match(markup, /The workflows could not be read/);
  assert.match(markup, /Entry triggers/);
});

test('the skill page starts a workflow with its skill', () => {
  const requests = [];
  skillGraph.actions['start-workflow']({ dataset: { id: 'tdd' } }, { openWorkflow: pusher(requests) });
  assert.deepEqual(requests, [{ skill: 'tdd' }]);
});

test('the page of a teammate opens the Teammate drawer', async () => {
  const { markup } = await shown('teammate=rust-developer');
  assert.match(markup, /<button[^>]* data-teammate-drawer="rust-developer"[^>]*>Launches and cost<\/button>/);
});
