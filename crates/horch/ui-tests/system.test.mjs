import assert from 'node:assert/strict';
import { test } from 'node:test';
import system from '../ui/views/system.js';

const HOSTILE = '<img src=x>';
const START = Date.parse('2026-12-01T12:00:00Z');
const PHASES = ['ledgers', 'resolve', 'read', 'append', 'cursor_save', 'quota', 'build', 'serialize', 'write'];
const POLICY = {
  tick_ms: 2000, retention_days: 35, probe_interval_min: 15, probe_on_demand_age_min: 10, stale_after_min: 30,
  tight_used: 0.85, exhausted_used: 0.98, pace_factor: 1.25, pace_min_used: 0.5, headroom_ratio: 2,
  opencode_cooldown_min: 60, balance_mode: 'auto'
};

const phases = total => Object.fromEntries(PHASES.map((name, i) => [name, Number((total / 9 + i / 10).toFixed(2))]));
const sample = i => ({ ts: new Date(START + i * 2000).toISOString(), total_ms: 10 + (i % 7), phases: phases(10 + (i % 7)) });
const samples = count => Array.from({ length: count }, (_, i) => sample(i));

const FILES = [
  { name: 'events-*.jsonl', bytes: 1248900, file_count: 35, starts_at: '2026-10-28' },
  { name: 'invocations-*.jsonl', bytes: 189400, file_count: 2, starts_at: '2026-11-01' },
  { name: 'quota-history-*.jsonl', bytes: 42100, file_count: 2, starts_at: '2026-11-01' },
  { name: 'cursors.json', bytes: 165000, file_count: 1, starts_at: null },
  { name: 'quota-overrides.json', bytes: 0, file_count: 0, starts_at: null }
];

const COVERAGE = {
  events_since: '2026-10-28T00:00:00Z',
  invocations_since: '2026-11-01T09:15:00Z',
  invocations_complete_since: '2026-11-20T06:30:00Z',
  quota_history_since: null
};

const SERVER = {
  url: 'http://127.0.0.1:4690/', port: 4690, pid: 46901, version: '0.5.3', started_at: '2026-11-27T10:00:00Z',
  uptime_sec: 374400, tick_count: 187200, last_tick_ms: 11.4, last_error: null, tick_samples: samples(1),
  files: FILES, policy: POLICY, data_coverage: COVERAGE
};

const server = (overrides = {}) => ({ ...SERVER, ...overrides });

const UNREAD = [{ record_id: 'rec-1', role: 'opus', agent: 'claude', reason: HOSTILE }];
const body = (overrides = {}, unread = UNREAD) => ({ snapshot: { unread }, server: server(overrides), filter_options: {} });
const context = (snapshot, sorts = {}) => ({ snapshot, state: { view: 'system', filters: [], sorts } });
const draw = (overrides, unread) => system.render(undefined, context(body(overrides, unread)));

function assertClean(markup) {
  assert.equal(typeof markup, 'string');
  assert.doesNotMatch(markup, /NaN|Infinity|undefined|null|\[object/);
  assert.doesNotMatch(markup, /<img|<script|\sstyle=|\son[a-z]+=/i);
}

const firstGroup = match => match[1];
const circles = markup => (markup.match(/<circle /g) ?? []).length;
const linePoints = markup => (markup.match(/<path d="([^"]*)"/)?.[1].match(/[ML]/g) ?? []).length;
const sectionOf = (markup, part) => markup.split(`data-part="${part}"`)[1]?.split('data-part=')[0] ?? '';
const fileRow = (markup, name) => sectionOf(markup, 'files').split('<tr').find(row => row.includes(`>${name}<`)) ?? '';

test('the view needs no fetch of its own', () => assert.equal(system.load, undefined));

test('0 ticks shows a note in place of the chart', () => {
  const markup = draw({ tick_samples: [], last_tick_ms: null });
  assertClean(markup);
  assert.equal(circles(markup), 0);
  assert.match(sectionOf(markup, 'ticks'), /No collector ticks yet/);
});

test('1 tick draws 1 point', () => {
  const markup = draw();
  assertClean(markup);
  assert.equal(circles(sectionOf(markup, 'ticks')), 1);
});

test('180 ticks draw 180 points', () => {
  const markup = draw({ tick_samples: samples(180) });
  assertClean(markup);
  assert.equal(linePoints(sectionOf(markup, 'ticks')), 180);
});

const assertPhase = tip => name => assert.match(tip, new RegExp(`${name} \\d+\\.\\d ms`));
const assertIncludes = markup => text => assert.ok(markup.includes(text), text);
const assertPolicyItem = markup => ([key, value]) => assert.match(markup, new RegExp(`<dt>${key}</dt><dd>${value}</dd>`));

test('a tick tooltip names all 9 phases', () => {
  const tip = sectionOf(draw(), 'ticks').match(/data-tip="([^"]*)"/)[1];
  PHASES.forEach(assertPhase(tip));
  assert.match(tip, /12:00 UTC · 10\.0 ms/);
});

test('the stat strip shows the collector fields', () => {
  ['46901', '0.5.3', '4d 8h', '187,200', '11.4 ms', 'Nov 27 10:00', 'Started 2026-11-27 10:00 UTC'].forEach(assertIncludes(sectionOf(draw(), 'stats')));
});

test('no last_error shows no alert', () => assert.doesNotMatch(draw(), /role="alert"/));

test('a last_error shows an escaped alert in the tick card', () => {
  const markup = draw({ last_error: `disk full ${HOSTILE}` });
  assertClean(markup);
  assert.match(sectionOf(markup, 'ticks'), /role="alert"[^>]*>[^<]*disk full &lt;img src=x&gt;/);
  assert.match(markup, /collector error/);
});

test('the policy table shows every key the server sends', () => {
  Object.entries(POLICY).forEach(assertPolicyItem(sectionOf(draw(), 'policy')));
});

test('an unknown policy key shows with no change to the view', () => {
  const markup = draw({ policy: { ...POLICY, [HOSTILE]: 7, new_list: ['a', 'b'] } });
  assertClean(markup);
  assert.match(sectionOf(markup, 'policy'), /<dt>&lt;img src=x&gt;<\/dt><dd>7<\/dd>/);
  assert.match(sectionOf(markup, 'policy'), /<dt>new_list<\/dt><dd>\[&quot;a&quot;,&quot;b&quot;\]<\/dd>/);
});

test('the files table shows count, size and start', () => {
  const row = fileRow(draw(), 'events-*.jsonl');
  assert.match(row, />35</);
  assert.match(row, />1\.2 MiB</);
  assert.match(row, />2026-10-28 00:00</);
});

test('the files table takes the start time from data_coverage', () => {
  assert.match(fileRow(draw(), 'invocations-*.jsonl'), />2026-11-01 09:15</);
});

test('a missing file shows as missing', () => {
  const row = fileRow(draw(), 'quota-overrides.json');
  assert.match(row, />0</);
  assert.match(row, />Missing</);
  assert.match(fileRow(draw(), 'cursors.json'), />161\.1 KiB</);
});

test('the files card calls out invocations complete since', () => {
  assert.match(sectionOf(draw(), 'files'), /Invocations complete since 2026-11-20 06:30 UTC/);
});

test('the files table follows the sort of the shell', () => {
  const markup = system.render(undefined, context(body(), { files: { index: 2, direction: -1 } }));
  const names = [...sectionOf(markup, 'files').matchAll(/<tr><td>([^<]+)</g)].map(firstGroup);
  assert.deepEqual(names, ['events-*.jsonl', 'invocations-*.jsonl', 'cursors.json', 'quota-history-*.jsonl', 'quota-overrides.json']);
});

test('the unread table escapes each value', () => {
  const unread = sectionOf(draw(), 'unread');
  assert.match(unread, /rec-1/);
  assert.match(unread, /&lt;img src=x&gt;/);
});

test('no unread sessions shows a note', () => assert.match(sectionOf(draw({}, []), 'unread'), /No unread sessions/));

test('no snapshot shows the waiting note', () => {
  const markup = system.render(undefined, context(null));
  assertClean(markup);
  assert.match(markup, /Waiting for the collector/);
});

const blankNode = () => ({ innerHTML: '', dataset: {} });
const partName = selector => selector.match(/data-part="([^"]+)"/)[1];
const nodeFor = (nodes, part) => nodes.get(part) ?? nodes.set(part, blankNode()).get(part);
const findNode = (nodes, selector) => nodeFor(nodes, partName(selector));

function fakeRoot() {
  const nodes = new Map();
  return { nodes, querySelector: findNode.bind(null, nodes) };
}

const writeCounter = node => ({ dataset: node.dataset, get innerHTML() { return node.html; }, set innerHTML(value) { node.html = value; node.writes += 1; } });
const countedOrBlank = (counted, selector) => selector.includes('files') ? writeCounter(counted) : blankNode();
const countingRoot = counted => ({ querySelector: countedOrBlank.bind(null, counted) });
const sigOf = (markup, part) => markup.match(new RegExp(`data-part="${part}" data-sig="([^"]+)"`))[1];
const countedFiles = () => ({ html: '', writes: 0, dataset: { sig: sigOf(draw(), 'files') } });
const EMPTY_ROOT = { querySelector: () => null };
const liveOnEmptyRoot = () => system.live(context(body()), EMPTY_ROOT);

test('live writes the new ticks into the tick part', () => {
  const root = fakeRoot();
  system.live(context(body({ tick_samples: samples(3) })), root);
  assert.equal(linePoints(root.nodes.get('ticks').innerHTML), 3);
  system.live(context(body({ tick_samples: samples(4) })), root);
  assert.equal(linePoints(root.nodes.get('ticks').innerHTML), 4);
});

test('live leaves a part alone when its signature matches the rendered one', () => {
  const counted = countedFiles();
  system.live(context(body({ tick_samples: samples(5) })), countingRoot(counted));
  assert.equal(counted.writes, 0);
});

test('live rewrites a part and its signature when the part changes', () => {
  const counted = countedFiles();
  system.live(context(body({ files: FILES.slice(0, 2) })), countingRoot(counted));
  assert.equal(counted.writes, 1);
  assert.notEqual(counted.dataset.sig, sigOf(draw(), 'files'));
});

test('live skips a part that is not on the page', () => assert.doesNotThrow(liveOnEmptyRoot));

const manyUnread = count => Array.from({ length: count }, (_, i) => ({ record_id: `rec-${String(i).padStart(3, '0')}`, role: 'opus', agent: 'claude', reason: 'gone' }));
const unreadRows = markup => (sectionOf(markup, 'unread').split('<tbody>')[1]?.match(/<tr>/g) ?? []).length;
const drawExpanded = (unread, expanded) => system.render(undefined, { ...context(body({}, unread)), state: { view: 'system', filters: [], sorts: {}, expanded } });

test('the unread table shows 20 rows and a Show all button for 204 sessions', () => {
  const markup = draw({}, manyUnread(204));
  assert.equal(unreadRows(markup), 20);
  assert.match(sectionOf(markup, 'unread'), /Showing 20 of 204 rows/);
  assert.match(sectionOf(markup, 'unread'), /<button class="text-button" data-expand="unread">Show all 204<\/button>/);
});

test('an expanded unread table shows every row and no Show all button', () => {
  const markup = drawExpanded(manyUnread(204), ['unread']);
  assert.equal(unreadRows(markup), 204);
  assert.doesNotMatch(markup, /data-expand=/);
});

test('20 unread sessions need no Show all button', () => assert.doesNotMatch(draw({}, manyUnread(20)), /data-expand=/));

const PROJECT = '/Users/x/multi-herdr';
const placed = (record_id, extra) => ({ record_id, role: 'opus', agent: 'claude', reason: 'gone', project: null, teammate: null, pool: null, last_event_at: null, ...extra });
const SPREAD = [
  placed('rec-a', { project: PROJECT, teammate: 'opus', pool: 'claude', last_event_at: '2026-12-01T16:42:00Z' }),
  placed('rec-b', { project: '/Users/x/other', teammate: 'sonnet', pool: 'codex' }),
  placed('rec-c', {})
];
const drawFiltered = filters => sectionOf(system.render(undefined, { ...context(body({}, SPREAD)), state: { view: 'system', filters, sorts: {} } }), 'unread');
const recordShown = unread => row => unread.includes(`>${row.record_id}<`);
const recordOf = row => row.record_id;
const shownRecords = unread => SPREAD.filter(recordShown(unread)).map(recordOf);
const unreadCase = (filters, kept) => () => assert.deepEqual(shownRecords(drawFiltered(filters)), kept);

test('the unread table follows the project filter', unreadCase([['project', PROJECT]], ['rec-a']));
test('the unread table follows the teammate filter', unreadCase([['teammate', 'sonnet']], ['rec-b']));
test('the unread table follows the pool filter', unreadCase([['pool', 'claude'], ['pool', 'codex']], ['rec-a', 'rec-b']));
test('the unread table ignores the other filters', unreadCase([['model', 'claude-opus-5-5']], ['rec-a', 'rec-b', 'rec-c']));

test('the unread table shows the last event in UTC and a dash when it is unknown', () => {
  const unread = drawFiltered([]);
  assert.match(unread, /Last event \(UTC\)/);
  assert.match(unread, />2026-12-01 16:42</);
  assert.match(unread, /<td[^>]*>—<\/td><td><span class="record-id" data-tip="rec-c">rec-c<\/span><\/td><\/tr>/);
  assertClean(unread);
});

const LONG_ID = '0123456789abcdef-0123-4567-89ab-cdef01234567';
const headers = markup => [...markup.matchAll(/data-index="\d+">([^<]+)</g)].map(match => match[1]);

test('the unread table puts Role, Agent and Reason first and the record id last', () => {
  assert.deepEqual(headers(drawFiltered([])), ['Role', 'Agent', 'Reason', 'Last event (UTC)', 'Record ID']);
});

test('the unread table shows 8 characters of a record id with the full id in the tooltip', () => {
  const unread = sectionOf(draw({}, [placed(LONG_ID, {})]), 'unread');
  assert.match(unread, /<span class="record-id" data-tip="0123456789abcdef-0123-4567-89ab-cdef01234567">01234567<\/span>/);
});

test('the unread table shows a dash for a role that repeats the record id', () => {
  const unread = sectionOf(draw({}, [placed(LONG_ID, { role: LONG_ID })]), 'unread');
  assert.match(unread, /<tr><td>—<\/td><td>claude<\/td>/);
});

const partOrder = markup => [...markup.matchAll(/data-part="([^"]+)"/g)].map(match => match[1]);

test('the view puts the stats first, the ticks 2nd and pairs the policy with the files', () => {
  const markup = draw();
  assert.deepEqual(partOrder(markup), ['stats', 'ticks', 'policy', 'files', 'unread']);
  assert.match(markup, /<div class="two-up pair-wide"><section data-part="policy"[\s\S]*<section data-part="files"[\s\S]*<\/section><\/div><section data-part="unread"/);
});

test('the tick card has no collector live badge', () => assert.doesNotMatch(sectionOf(draw(), 'ticks'), /collector live/));
