import assert from 'node:assert/strict';
import { test } from 'node:test';
import memoryDrawer from '../ui/drawers/memory.js';
import { BOOK_SEED, createMemoryView } from '../ui/views/memory.js';

const HOSTILE = '<img src=x>';

const STATS = {
  memory_on_runs: 14, memory_off_runs: 3, total_shown: 52, total_recalled: 9,
  helpful_count: 6, harmless_count: 2, harmful_count: 1,
  active_count: 2, proposed_count: 1, seed_pending_count: 1, needs_recheck_count: 1, never_recalled_count: 1, retired_count: 1
};
const EMPTY_STATS = Object.fromEntries(Object.keys(STATS).map(key => [key, 0]));
const SCOPE = { project_key: '/Users/x/multi-herdr', languages: ['rust'], path_globs: ['crates/**'], task_kinds: ['feature'], context: 'ledger work' };
const CITATION = { kind: 'file', reference: 'crates/a.rs', cited_at: '2026-11-20T10:00:00Z', file_digest: 'abc123' };
const TASK_CITATION = { kind: 'task', reference: 'T-4', cited_at: '2026-11-21T10:00:00Z', file_digest: null };
const NO_VERDICTS = { recall_count: 0, helpful: 0, harmless: 0, harmful: 0 };

const BASE_ITEM = {
  kind: 'lesson', status: 'active', applies_when: SCOPE, citations: [CITATION], age_days: 12, marker: 'confirmed in 3 runs',
  confirmed_runs: 3, verdicts: NO_VERDICTS, recheck_reason: null, recheck_at: null, ended_at: null, end_reason: null
};
const item = (memory_id, extra = {}) => ({ ...BASE_ITEM, memory_id, summary: `Memory ${memory_id}`, ...extra });

const OVERVIEW = {
  stats: STATS,
  projects: ['/Users/x/multi-herdr', '/Users/x/other'],
  active: [
    item(1, { citations: [CITATION, TASK_CITATION, CITATION], verdicts: { recall_count: 5, helpful: 3, harmless: 1, harmful: 1 } }),
    item(2, { kind: 'principle', marker: BOOK_SEED, summary: HOSTILE })
  ],
  needs_recheck: [item(3, { status: 'needs_recheck', recheck_reason: 'cited_file_changed', recheck_at: '2026-12-02T08:00:00Z' })],
  never_recalled: [{ memory: item(4), runs_since_match: 11 }],
  pending_proposals: [item(5, { status: 'proposed', kind: 'tried-failed' })],
  seed_pending: [item(6, { status: 'seed_pending', kind: 'principle', marker: BOOK_SEED })],
  retired: [item(7, { status: 'retired', ended_at: '2026-11-30T09:00:00Z', end_reason: 'harmful in 2 runs' })]
};

const ctxOf = (extra = {}) => ({ state: { sorts: {}, expanded: [] }, ...extra });

async function renderedWith(body) {
  const view = createMemoryView();
  const api = { memory: async () => body };
  const data = await view.load({ api }, undefined);
  return view.render(data, ctxOf());
}

const fullPage = () => renderedWith(OVERVIEW);

test('the proof strip shows the run, shown, recalled and verdict totals', async () => {
  const markup = await fullPage();
  for (const [label, value] of [['Memory-on runs', 14], ['Memory-off runs', 3], ['Shown', 52], ['Recalled', 9], ['Helpful', 6], ['Harmless', 2], ['Harmful', 1]]) {
    assert.match(markup, new RegExp(`<small>${label}</small><strong>${value}</strong>`));
  }
});

test('the proof strip counts the memories in each status', async () => {
  assert.match(await fullPage(), /2 active · 1 need re-check · 1 never recalled · 1 proposed · 1 seed pending · 1 retired/);
});

test('an active memory shows its citations, age and verdict counts', async () => {
  const row = (await fullPage()).split('data-memory-drawer="1"')[1].split('</tr>')[0];
  assert.match(row, /file crates\/a\.rs, task T-4 \+1 more/);
  assert.match(row, /<td class="number">12<\/td>/);
  assert.match(row, /<td class="number">5<\/td><td class="number">3<\/td><td class="number">1<\/td><td class="number">1<\/td>/);
});

test('a book seed carries the no-evidence label as a badge', async () => {
  assert.match(await fullPage(), /<span class="badge memory-seed">from a book, no evidence from us yet<\/span>/);
});

test('the view escapes memory text', async () => {
  const markup = await fullPage();
  assert.doesNotMatch(markup, /<img/);
  assert.match(markup, /&lt;img src=x&gt;/);
});

test('a memory that needs a re-check shows its reason, flagged date and CLI hint', async () => {
  const markup = await fullPage();
  assert.match(markup, /class="card memory-alert"[\s\S]*<h2>Needs re-check<\/h2>/);
  assert.match(markup, /Cited file changed/);
  assert.match(markup, /2026-12-02/);
  assert.match(markup, /<code>horch memory recheck<\/code>/);
});

test('a never-recalled memory shows its runs since the last match', async () => {
  const section = (await fullPage()).split('<h2>Never recalled</h2>')[1].split('</section>')[0];
  assert.match(section, /data-memory-drawer="4"/);
  assert.match(section, /<td class="number">11<\/td>/);
  assert.match(section, /<code>horch memory review<\/code>/);
});

test('pending proposals list run proposals and book seeds', async () => {
  const section = (await fullPage()).split('<h2>Pending proposals</h2>')[1].split('</section>')[0];
  assert.match(section, /1 proposal from runs · 1 book seed waiting for approval/);
  assert.match(section, /data-memory-drawer="5"[\s\S]*Proposed/);
  assert.match(section, /data-memory-drawer="6"[\s\S]*Seed pending/);
});

test('retired history shows the end date and the reason', async () => {
  const section = (await fullPage()).split('<h2>Retired</h2>')[1].split('</section>')[0];
  assert.match(section, /2026-11-30/);
  assert.match(section, /harmful in 2 runs/);
});

test('the view offers no write action', async () => {
  const markup = await fullPage();
  assert.doesNotMatch(markup, /<form|data-action="(?!filter)/);
});

test('an empty store says that memory is opt-in for each fleet session', async () => {
  const empty = { ...OVERVIEW, stats: EMPTY_STATS, projects: [], active: [], needs_recheck: [], never_recalled: [], pending_proposals: [], seed_pending: [], retired: [] };
  const markup = await renderedWith(empty);
  assert.match(markup, /<h2>No memories yet<\/h2>/);
  assert.match(markup, /horch fleet --memory/);
  assert.doesNotMatch(markup, /memory-proof/);
});

const filterElement = (name, value) => ({ name, value, id: `memory-${name}` });

const recordingApi = requests => ({ memory: async params => requests.push(params) && OVERVIEW });

const applyFilter = (view, ctx) => ([name, value]) => view.actions.filter(filterElement(name, value), ctx);
const chain = apply => (done, step) => done.then(() => apply(step));
const applyFilters = (view, ctx, steps) => steps.reduce(chain(applyFilter(view, ctx)), Promise.resolve());

async function filteredRequest(steps) {
  const view = createMemoryView();
  const requests = [];
  const api = recordingApi(requests);
  await applyFilters(view, ctxOf({ api, refresh: () => view.load({ api }) }), steps);
  return { view, request: requests.at(-1), data: await view.load({ api }) };
}

test('the project, kind and status filters reach the API', async () => {
  const { request } = await filteredRequest([['project', '/Users/x/other'], ['kind', 'principle'], ['status', 'retired']]);
  assert.deepEqual(request, { project: '/Users/x/other', kind: 'principle', status: 'retired' });
});

test('the never-recalled status asks the API for every status', async () => {
  const { request } = await filteredRequest([['status', 'never_recalled']]);
  assert.equal(request.status, '');
});

test('a status filter shows only its section', async () => {
  const { view, data } = await filteredRequest([['status', 'retired']]);
  const markup = view.render(data, ctxOf());
  assert.match(markup, /<h2>Retired<\/h2>/);
  assert.doesNotMatch(markup, /<h2>Active memories<\/h2>|<h2>Needs re-check<\/h2>/);
  assert.match(markup, /<option value="retired" selected>/);
});

test('the project filter lists every project by its short name', async () => {
  const markup = await fullPage();
  assert.match(markup, /<option value="\/Users\/x\/other">other<\/option>/);
});

const DETAIL = {
  memory: item(1, { verdicts: { recall_count: 2, helpful: 1, harmless: 0, harmful: 1 }, citations: [CITATION, TASK_CITATION] }),
  body: 'Run the ledger tests alone.\nThey flake under load.',
  content: { Lesson: { context: 'ledger tests', action: 'run alone', polarity: 'necessary_to', goal: 'green gate', cause: 'shared sqlite' } },
  provenance_label: null, proposed_run_id: 'fleet-memory', proposed_task_id: 'T-2', proposed_by: 'opus-1',
  created_at: '2026-11-20T10:00:00Z', updated_at: '2026-11-25T10:00:00Z',
  links: [
    { memory_id: 9, kind: 'evidence_worked', outgoing: true, memory_kind: 'lesson', summary: 'Worked in T-8' },
    { memory_id: 10, kind: 'abstracted_from', outgoing: false, memory_kind: 'principle', summary: HOSTILE }
  ],
  recalls: [{ recall_id: 1, run_id: 'r1', task_id: 'T-3', worker_id: 'w1', recalled_at: '2026-11-22T10:00:00Z', verdict: 'helpful', verdict_note: 'saved time', marked_at: '2026-11-23T10:00:00Z' }],
  revisions: [{ revision_no: 1, prior_summary: 'Old summary', prior_body: 'Old body', prior_content: null, changed_at: '2026-11-24T10:00:00Z', note: 'tightened' }]
};

async function drawerMarkup(detail = DETAIL) {
  const calls = [];
  const api = { memoryDetail: async (id, signal) => calls.push([id, signal]) && detail };
  const data = await memoryDrawer.load('1', { api }, 'signal');
  return { calls, markup: memoryDrawer.render(data, ctxOf()) };
}

test('the drawer asks the API for the memory id', async () => {
  assert.deepEqual((await drawerMarkup()).calls, [['1', 'signal']]);
});

test('the drawer shows the full body and the lesson fields', async () => {
  const { markup } = await drawerMarkup();
  assert.match(markup, /<p class="memory-body">Run the ledger tests alone\.\nThey flake under load\.<\/p>/);
  assert.match(markup, /<dt>Polarity<\/dt><dd>Necessary to<\/dd>/);
  assert.match(markup, /<dt>Cause<\/dt><dd>shared sqlite<\/dd>/);
});

test('the drawer shows the scope of the memory', async () => {
  const { markup } = await drawerMarkup();
  assert.match(markup, /Project wall: \/Users\/x\/multi-herdr/);
  assert.match(markup, /<dt>Path globs<\/dt><dd>crates\/\*\*<\/dd>/);
});

test('a memory with no project key is cross-project', async () => {
  const detail = { ...DETAIL, memory: item(1, { applies_when: { ...SCOPE, project_key: null, languages: [] } }) };
  const { markup } = await drawerMarkup(detail);
  assert.match(markup, /<dd>Cross-project<\/dd>/);
  assert.match(markup, /<dt>Languages<\/dt><dd>Any<\/dd>/);
});

test('the drawer lists every citation with its date and file digest', async () => {
  const { markup } = await drawerMarkup();
  assert.match(markup, /crates\/a\.rs[\s\S]*2026-11-20 10:00[\s\S]*abc123/);
  assert.match(markup, /T-4/);
});

test('the drawer groups evidence links and opens a linked memory', async () => {
  const { markup } = await drawerMarkup();
  assert.match(markup, /<h3>Abstracted from<\/h3>[\s\S]*data-memory-drawer="10"[\s\S]*links here/);
  assert.match(markup, /<h3>Evidence it worked<\/h3>[\s\S]*data-memory-drawer="9"/);
  assert.doesNotMatch(markup, /<img/);
});

test('the drawer shows the recall verdict log and the revision history', async () => {
  const { markup } = await drawerMarkup();
  assert.match(markup, /saved time/);
  assert.match(markup, /<td>Helpful<\/td>/);
  assert.match(markup, /<summary>Revision 1 · 2026-11-24 10:00 · tightened<\/summary>/);
  assert.match(markup, /Old body/);
});

test('a memory with no links, recalls or revisions says so', async () => {
  const { markup } = await drawerMarkup({ ...DETAIL, links: [], recalls: [], revisions: [] });
  assert.match(markup, /No linked memories\./);
  assert.match(markup, /No worker recalled this memory yet\./);
  assert.match(markup, /No revisions\./);
});
