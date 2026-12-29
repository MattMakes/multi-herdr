import assert from 'node:assert/strict';
import { test } from 'node:test';
import { setImmediate as nextTick } from 'node:timers/promises';
import { createApi, postHeaders } from '../review-ui/api.js';
import { blocks, resolveRef, sectionOf, splitLines } from '../review-ui/doc.js';
import { esc, inline, prose } from '../review-ui/escape.js';
import { barHtml, documentHtml, fullHtml, mainHtml, navHtml, qaHtml, sendHtml, stepHtml } from '../review-ui/render.js';
import {
  addLineNote,
  choice,
  collect,
  createModel,
  draftBasis,
  draftKey,
  goTo,
  markRead,
  noted,
  pollUpdate,
  readCount,
  recordSend,
  restoreDraft,
  sendNotice,
  submitPayload
} from '../review-ui/state.js';

const HOSTILE = [
  '<script>alert(1)</script>',
  '<img src=x onerror=alert(2)>',
  '"><img src=x onerror=alert(3)>',
  "' onmouseover='alert(4)"
];
const PAYLOAD = HOSTILE.join(' ');

const RAW_TAG = /<(script|img|iframe|svg)\b/i;
const ATTRIBUTE_BREAKOUT = /["']\s*on[a-z]+\s*=/i;

function assertSafe(html) {
  assert.doesNotMatch(html, RAW_TAG);
  assert.doesNotMatch(html, ATTRIBUTE_BREAKOUT);
}

const DOCUMENT = [
  '# Spec',
  '',
  '## Problem Statement',
  '',
  'The fleet is noisy.',
  'It repeats reminders.',
  '',
  '## Requirements',
  '',
  '| ID | Requirement |',
  '|---|---|',
  '| FU-A01 | Hold a task. |',
  '| FU-A02 | Back off reminders. |',
  '| FU-A03 | Stop a held worker. |',
  '',
  '## Out of Scope',
  '',
  '- Fleet memory',
  '```',
  '## not a heading',
  '```'
].join('\n');

const WALK = {
  schema_version: 1,
  title: 'Factory upgrade',
  steps: [
    { id: 'overview', title: 'What this delivers', lead: 'One **pull request**.', body: 'Each step explains one part.', spec_refs: ['Problem Statement'] },
    {
      id: 'park',
      title: 'Park a task',
      body: [{ before: 'It nags.', after: 'It stops.' }, { prose: 'A held task is open work.' }],
      spec_refs: ['FU-A01..FU-A03'],
      decisions: [
        {
          id: 'backoff',
          title: 'How should reminders behave?',
          why: 'For lists that have not changed.',
          options: [
            { id: 'slow', label: 'Slow down', summary: 'Repeat less often.', recommended: true },
            { id: 'once', label: 'Say it once', summary: 'Never repeat.' }
          ]
        },
        { id: 'open', title: 'Which name?', options: [{ id: 'a', label: 'A' }, { id: 'b', label: 'B' }] }
      ]
    },
    {
      id: 'books',
      title: 'The books',
      lists: [
        { id: 'eng', title: 'Engineering', kind: 'keep_drop', items: [{ id: 'fowler', label: 'Refactoring', used_by: ['wf-debt'] }, { id: 'nygard', label: 'Release It!' }] },
        { id: 'out', kind: 'keep_drop', items: [{ id: 'clean', label: 'Clean Code', default: 'drop' }] },
        { id: 'flows', kind: 'keep_later_drop', items: [{ id: 'wf-debt', label: 'wf-remove-technical-debt', detail: '1. Map\n2. Fix' }] }
      ]
    }
  ]
};

const STATE = { document: DOCUMENT, blob: 'b1', target: 'spec', slug: 'demo', round: 1, walkthrough: WALK, draft: null, thread: [], sent: null };

const fresh = () => ({ model: createModel(structuredClone(STATE)), draft: restoreDraft(null, null) });

test('esc escapes every HTML special character', () => {
  assert.equal(esc(`<a href="x" title='y'>&</a>`), '&lt;a href=&quot;x&quot; title=&#39;y&#39;&gt;&amp;&lt;/a&gt;');
  assert.equal(esc(null), '');
});

for (const payload of HOSTILE) {
  test(`inline Markdown escapes ${payload}`, () => assertSafe(inline(payload)));
  test(`prose escapes ${payload}`, () => assertSafe(prose(`${payload}\n\n- ${payload}\n\n\`\`\`\n${payload}\n\`\`\``)));
}

test('inline Markdown keeps bold and code and drops link targets', () => {
  assert.equal(inline('**Hold** `T-1` [docs](http://x)'), '<strong>Hold</strong> <code>T-1</code> docs');
});

test('inline Markdown escapes a hostile code span and bold text', () => {
  assertSafe(inline('`<img src=x onerror=alert(1)>` **<script>x</script>**'));
});

test('inline Markdown ignores forged placeholder markers', () => {
  assert.equal(inline('\u00010\u0002 `a`'), '0 <code>a</code>');
});

test('document lines with hostile text render escaped in every block kind', () => {
  const doc = [`## ${PAYLOAD}`, '', PAYLOAD, '', `| ${PAYLOAD} | x |`, '|---|---|', `| ${PAYLOAD} | y |`, '', `- ${PAYLOAD}`, '```', PAYLOAD, '```'].join('\n');
  const { model, draft } = { model: createModel({ ...STATE, document: doc, walkthrough: { steps: [] } }), draft: restoreDraft(null, null) };
  addLineNote(draft, 3, 3);
  draft.lines[3].text = PAYLOAD;
  assertSafe(documentHtml(model, draft, [1, model.lines.length]));
  assertSafe(fullHtml(model, draft));
  draft.mode = 'full';
  assertSafe(navHtml(model, draft).html);
});

const hostileBody = () => [PAYLOAD, { prose: PAYLOAD }, { before: PAYLOAD, after: PAYLOAD }, { code: PAYLOAD }];

const hostileDecision = () => ({ id: PAYLOAD, title: PAYLOAD, why: PAYLOAD, options: [{ id: PAYLOAD, label: PAYLOAD, summary: PAYLOAD, recommended: true }] });

const hostileItem = extra => ({ id: PAYLOAD, label: PAYLOAD, summary: PAYLOAD, ...extra });

const hostileLists = () => [
  { id: PAYLOAD, title: PAYLOAD, kind: 'keep_drop', items: [hostileItem({ used_by: [PAYLOAD] })] },
  { id: PAYLOAD, kind: 'keep_later_drop', items: [hostileItem({ detail: PAYLOAD })] }
];

const hostileStep = () => ({ id: PAYLOAD, title: PAYLOAD, lead: PAYLOAD, body: hostileBody(), decisions: [hostileDecision()], lists: hostileLists() });

const hostileWalk = () => ({ title: PAYLOAD, steps: [hostileStep()] });

test('walkthrough text with hostile values renders escaped in the step, nav and bar', () => {
  const model = createModel({ ...STATE, walkthrough: hostileWalk() });
  const draft = restoreDraft(null, null);
  draft.keep[`${PAYLOAD}:${PAYLOAD}`] = 'drop';
  assertSafe(stepHtml(model, draft));
  assertSafe(navHtml(model, draft).html);
  assertSafe(barHtml(model, draft));
});

test('a hostile option id stays inside its value attribute', () => {
  const model = createModel({ ...STATE, walkthrough: hostileWalk() });
  const html = stepHtml(model, restoreDraft(null, null));
  assert.ok(html.includes(`value="${esc(PAYLOAD)}"`));
});

test('comments, line notes and choices with hostile text render escaped on the send screen', () => {
  const model = createModel({ ...STATE, walkthrough: hostileWalk() });
  const draft = restoreDraft(null, null);
  draft.comment[PAYLOAD] = PAYLOAD;
  draft.ask[PAYLOAD] = PAYLOAD;
  addLineNote(draft, 5, 6);
  draft.lines[5].text = PAYLOAD;
  assertSafe(stepHtml(model, draft));
  assertSafe(sendHtml(model, draft));
  assert.match(sendHtml(model, draft), /&lt;script&gt;alert\(1\)&lt;\/script&gt;/);
});

test('questions and answers with hostile text render escaped', () => {
  const thread = [{ id: 'q1', step: 's', text: PAYLOAD, answer: PAYLOAD, answered_at: 1 }, { id: 'q2', step: 's', text: PAYLOAD, answer: null }];
  const html = qaHtml(thread, 's');
  assertSafe(html);
  assert.match(html, /<strong>Orchestrator:<\/strong> &lt;script&gt;/);
  assert.match(html, /The answer will show up here/);
});

function assertCspMarkup(html) {
  assert.doesNotMatch(html, /\sstyle\s*=/i);
  assert.doesNotMatch(html, /\son[a-z]+\s*=/i);
  assert.doesNotMatch(html, /<script/i);
}

const screenAt = (model, draft) => at => (at < model.steps.length ? stepHtml(model, { ...draft, at }) : sendHtml(model, { ...draft, at }));

test('rendered markup carries no style attribute and no inline handler', () => {
  const { model, draft } = fresh();
  addLineNote(draft, 5, 6);
  const pages = [0, 1, 2, 3].map(screenAt(model, draft));
  [...pages, fullHtml(model, draft), navHtml(model, draft).html, barHtml(model, draft)].forEach(assertCspMarkup);
});

test('a heading reference resolves to its whole section', () => {
  const lines = splitLines(DOCUMENT);
  assert.deepEqual(sectionOf(lines, 'Problem Statement'), [3, 7]);
  assert.deepEqual(resolveRef(lines, 'Out of Scope'), [16, 21]);
});

test('a requirement ID resolves to its row and a range to its rows', () => {
  const lines = splitLines(DOCUMENT);
  assert.deepEqual(resolveRef(lines, 'FU-A02'), [13, 13]);
  assert.deepEqual(resolveRef(lines, 'FU-A03..FU-A01'), [12, 14]);
  assert.equal(resolveRef(lines, 'FU-Z99'), null);
  assert.equal(resolveRef(lines, 'FU-A01..FU-Z99'), null);
});

test('a heading inside a code fence does not end a section or join the jump list', () => {
  const { model } = fresh();
  const draft = restoreDraft({ mode: 'full' }, null);
  assert.doesNotMatch(navHtml(model, draft).html, /not a heading/);
  assert.equal(navHtml(model, draft).className, 'nav sub');
});

test('a table keeps its head row and gives each body row a comment button', () => {
  const lines = splitLines(DOCUMENT);
  const [table] = blocks(lines, [10, 14]);
  assert.equal(table.kind, 'table');
  assert.equal(table.head, true);
  const html = documentHtml(createModel(STATE), restoreDraft(null, null), [10, 14]);
  assert.match(html, /<th>ID<\/th>/);
  assert.equal(html.match(/data-add=/g).length, 3);
});

test('a paragraph comment covers the line range of the paragraph', () => {
  const html = documentHtml(createModel(STATE), restoreDraft(null, null), [3, 7]);
  assert.match(html, /data-add="5" data-end="6" aria-label="Comment on lines 5 to 6"/);
});

test('a step renders its lead, before and after card and exact document toggle', () => {
  const { model, draft } = fresh();
  draft.at = 1;
  const html = stepHtml(model, draft);
  assert.match(html, /<h2>Park a task<\/h2>/);
  assert.match(html, /<div class="ba"><div><b>Today<\/b><p>It nags\.<\/p><\/div><div><b>After<\/b><p>It stops\.<\/p><\/div><\/div>/);
  assert.match(html, /Exact document text for this step/);
  assert.equal(html.match(/Recommended/g).length, 1);
});

test('the exact document text renders only after the step opens it', () => {
  const { model, draft } = fresh();
  draft.at = 1;
  assert.doesNotMatch(stepHtml(model, draft), /Hold a task/);
  draft.open['doc:park'] = true;
  assert.match(stepHtml(model, draft), /Hold a task/);
});

test('a step without document references has no exact text toggle', () => {
  const { model, draft } = fresh();
  draft.at = 2;
  assert.doesNotMatch(stepHtml(model, draft), /Exact document text/);
});

test('reading a step marks it read, counts it and moves to the next step', () => {
  const { model, draft } = fresh();
  markRead(model, draft);
  assert.equal(draft.at, 1);
  assert.equal(draft.read.overview, true);
  assert.equal(readCount(model, draft), 1);
  assert.equal(navHtml(model, draft).progress, '1 of 3 steps read');
  assert.match(navHtml(model, draft).html, /<span class="mark ok" aria-hidden="true">✓<\/span><span>What this delivers/);
  assert.match(navHtml(model, draft).html, /data-go="1" aria-current="step"/);
});

test('reading the last step moves to the send screen and no further', () => {
  const { model, draft } = fresh();
  [0, 1, 2, 3].forEach(() => markRead(model, draft));
  assert.equal(draft.at, 3);
  assert.equal(readCount(model, draft), 3);
  assert.match(sendHtml(model, draft), /You have been through every step/);
});

test('go to clamps the step index and leaves the full document', () => {
  const { model, draft } = fresh();
  draft.mode = 'full';
  goTo(model, draft, 99);
  assert.deepEqual([draft.mode, draft.at], ['walk', 3]);
  goTo(model, draft, -4);
  assert.equal(draft.at, 0);
});

test('an untouched decision takes the recommendation and says so', () => {
  const { model, draft } = fresh();
  const decision = WALK.steps[1].decisions[0];
  assert.deepEqual([choice(decision, draft).option.id, choice(decision, draft).picked], ['slow', false]);
  const direction = collect(model, draft).directions.find(d => d.id === 'backoff');
  assert.deepEqual([direction.answer, direction.picked, direction.none], ['Slow down', false, false]);
  draft.at = 3;
  assert.match(sendHtml(model, draft), /<strong>Slow down<\/strong> <span class="hint">recommendation, you picked nothing<\/span>/);
});

const withId = id => item => item.id === id;

const directionById = (model, draft, id) => collect(model, draft).directions.find(withId(id));

test('a decision with no recommendation and no pick has no answer', () => {
  const { model, draft } = fresh();
  const direction = directionById(model, draft, 'open');
  assert.deepEqual([direction.answer, direction.none], ['No answer', true]);
});

test('overriding the recommendation adds a direction note and marks the step changed', () => {
  const { model, draft } = fresh();
  assert.equal(noted(model, 1, draft), false);
  draft.pick.backoff = 'once';
  const { notes, directions } = collect(model, draft);
  assert.deepEqual(directions.find(d => d.id === 'backoff'), { id: 'backoff', title: 'How should reminders behave?', answer: 'Say it once', picked: true, none: false, go: 1 });
  assert.deepEqual(notes.filter(n => n.dir).map(n => n.text), ['How should reminders behave? Say it once. Never repeat.']);
  assert.equal(noted(model, 1, draft), true);
  draft.at = 1;
  assert.match(barHtml(model, draft), /Save and next/);
});

test('picking the recommendation adds no note', () => {
  const { model, draft } = fresh();
  draft.pick.backoff = 'slow';
  assert.equal(collect(model, draft).notes.length, 0);
  assert.equal(collect(model, draft).directions[0].picked, true);
  draft.at = 1;
  assert.match(barHtml(model, draft), /Looks good, next/);
});

test('a pick of an unknown option falls back to the recommendation', () => {
  const { draft } = fresh();
  draft.pick.backoff = 'gone';
  assert.deepEqual([choice(WALK.steps[1].decisions[0], draft).option.id, choice(WALK.steps[1].decisions[0], draft).picked], ['slow', false]);
});

test('a picked option renders checked', () => {
  const { model, draft } = fresh();
  draft.at = 1;
  draft.pick.backoff = 'once';
  assert.match(stepHtml(model, draft), /value="once" checked/);
  assert.doesNotMatch(stepHtml(model, draft), /value="slow" checked/);
});

const kindAndText = note => [note.kind, note.text];

test('keep and drop lists start at their defaults', () => {
  const { model, draft } = fresh();
  draft.at = 2;
  const html = stepHtml(model, draft);
  assert.match(html, /data-keep="eng:fowler" checked/);
  assert.match(html, /data-keep="out:clean">/);
  assert.equal(collect(model, draft).notes.length, 0);
});

test('keep and drop lists record only changes', () => {
  const { model, draft } = fresh();
  draft.keep['eng:fowler'] = 'drop';
  draft.keep['out:clean'] = 'keep';
  assert.deepEqual(collect(model, draft).notes.map(kindAndText), [['delete', 'Refactoring: Leave it out'], ['change', 'Clean Code: Bring it in after all']]);
  assert.equal(noted(model, 2, draft), true);
});

test('dropping an item that something uses shows a warning', () => {
  const { model, draft } = fresh();
  draft.at = 2;
  assert.doesNotMatch(stepHtml(model, draft), /Used by/);
  draft.keep['eng:fowler'] = 'drop';
  assert.match(stepHtml(model, draft), /<li class="off">.*<span class="alert">Used by wf-debt\.<\/span>/);
});

test('a three-way list defaults to keep and records later and drop', () => {
  const { model, draft } = fresh();
  draft.at = 2;
  assert.match(stepHtml(model, draft), /data-flow="flows:wf-debt" value="keep" checked/);
  assert.match(stepHtml(model, draft), /role="radiogroup"/);
  draft.keep['flows:wf-debt'] = 'later';
  assert.match(stepHtml(model, draft), /<section class="wf off">/);
  assert.deepEqual(collect(model, draft).notes.map(n => [n.kind, n.text]), [['delete', 'wf-remove-technical-debt: Later, not in this round']]);
  draft.keep['flows:wf-debt'] = 'drop';
  assert.deepEqual(collect(model, draft).notes.map(n => n.text), ['wf-remove-technical-debt: Leave it out']);
});

function withLineNotes() {
  const { model, draft } = fresh();
  addLineNote(draft, 12, 12);
  addLineNote(draft, 5, 6);
  draft.lines[5].text = 'Shorter.';
  Object.assign(draft.lines[12], { kind: 'question', text: 'Why?' });
  return { model, draft };
}

const noteFields = ({ step, kind, start, end, text, go }) => ({ step, kind, start, end, text, go });

test('a line range note keeps its range, kind and step tag', () => {
  const { model, draft } = withLineNotes();
  assert.deepEqual(collect(model, draft).notes.map(noteFields), [
    { step: 'Document text', kind: 'change', start: 5, end: 6, text: 'Shorter.', go: 'L5' },
    { step: 'Document text', kind: 'question', start: 12, end: 12, text: 'Why?', go: 'L12' }
  ]);
});

test('a line range note marks its step changed and shows its range on the send screen', () => {
  const { model, draft } = withLineNotes();
  assert.equal(noted(model, 0, draft), true);
  draft.at = 3;
  assert.match(sendHtml(model, draft), /Document text, lines 5 to 6/);
});

test('an empty line note is left out unless it removes the line', () => {
  const { model, draft } = fresh();
  addLineNote(draft, 5, 6);
  assert.equal(collect(model, draft).notes.length, 0);
  draft.lines[5].kind = 'delete';
  assert.deepEqual(collect(model, draft).notes.map(n => [n.kind, n.text]), [['delete', 'Remove this.']]);
});

test('adding a note to a line twice keeps the first note', () => {
  const { draft } = fresh();
  addLineNote(draft, 5, 6);
  draft.lines[5].text = 'Keep me.';
  addLineNote(draft, 5, 9);
  assert.deepEqual(draft.lines[5], { kind: 'change', text: 'Keep me.', end: 6 });
});

test('a step comment becomes a change note anchored on the step text', () => {
  const { model, draft } = fresh();
  draft.comment.overview = '  Say less.  ';
  const [note] = collect(model, draft).notes;
  assert.deepEqual([note.kind, note.start, note.end, note.text, note.step], ['change', 3, 7, 'Say less.', 'What this delivers']);
});

function submittedPayload() {
  const { model, draft } = fresh();
  Object.assign(draft, { verdict: 'revise', read: { overview: true }, comment: { park: 'More.' }, pick: { backoff: 'once' } });
  addLineNote(draft, 12, 12);
  draft.lines[12].text = 'Why?';
  return submitPayload(model, draft);
}

const keysOf = value => Object.keys(value);

const startOf = note => note.start;

test('the submit payload has exactly the API keys and values', () => {
  const payload = submittedPayload();
  assert.deepEqual(keysOf(payload), ['blob', 'basis', 'verdict', 'notes', 'directions', 'read']);
  assert.deepEqual([payload.blob, payload.verdict, payload.read], ['b1', 'revise', ['What this delivers']]);
});

test('the submit payload notes and directions have exactly the API keys', () => {
  const payload = submittedPayload();
  assert.deepEqual([...new Set(payload.notes.map(keysOf).map(String))], ['step,kind,start,end,text']);
  assert.deepEqual([...new Set(payload.directions.map(keysOf).map(String))], ['id,title,answer,picked,none']);
  assert.deepEqual(payload.notes.map(startOf), [12, 12, 12]);
});

function sendScreen() {
  const { model, draft } = fresh();
  draft.at = 3;
  draft.read.overview = true;
  return { model, draft };
}

test('the send screen lists unread steps and waits for a verdict', () => {
  const { model, draft } = sendScreen();
  const html = sendHtml(model, draft);
  assert.match(html, /You have not read 2 of 3 steps: <button type="button" class="btn chip" data-go="1">Park a task<\/button>/);
  assert.match(html, /id="submit" disabled/);
  assert.match(html, /Pick one of the three first\./);
  assert.match(html, /Approve and start.*Change it and show me again.*Stop here/);
});

test('the send screen enables send after a verdict', () => {
  const { model, draft } = sendScreen();
  draft.verdict = 'stop';
  assert.doesNotMatch(sendHtml(model, draft), /disabled/);
  assert.match(sendHtml(model, draft), /value="stop" checked/);
});

test('the send screen jumps from each comment and choice to its step', () => {
  const { model, draft } = fresh();
  draft.at = 3;
  draft.comment.books = 'Fewer.';
  const html = sendHtml(model, draft);
  assert.match(html, /<p>Fewer\.<\/p><p class="hint">The books<\/p><\/div><button type="button" class="btn" data-go="2">Edit<\/button>/);
  assert.match(html, /data-go="1">Change<\/button>/);
});

test('the send screen says a round was sent', () => {
  const { model, draft } = fresh();
  model.sent = { round: 2 };
  draft.at = 3;
  assert.match(sendHtml(model, draft), /Round 2 was sent\./);
});

test('the approve verdict text depends on whether there are notes', () => {
  const { model, draft } = fresh();
  draft.at = 3;
  assert.match(sendHtml(model, draft), /The orchestrator starts the next step\./);
  draft.comment.overview = 'x';
  assert.match(sendHtml(model, draft), /applies your changes and choices, then starts the next step/);
});

test('a changed blob on the thread poll reports a stale document once', () => {
  const { model } = fresh();
  assert.equal(pollUpdate(model, { thread: [], blob: 'b1' }, 100, false).stale, false);
  assert.equal(pollUpdate(model, { thread: [], blob: 'b2' }, 100, false).stale, true);
  assert.equal(pollUpdate(model, { thread: [], blob: 'b2' }, 100, true).stale, false);
});

test('a fresh answer on the thread poll names its step', () => {
  const { model } = fresh();
  model.thread = [{ id: 'q1', step: 'park', text: 'Why?', answer: null }];
  const update = pollUpdate(model, { thread: [{ id: 'q1', step: 'park', text: 'Why?', answer: 'Because.', answered_at: 99 }], blob: 'b1' }, 100, false);
  assert.deepEqual([update.changed, update.answeredStep], [true, 'Park a task']);
  const old = pollUpdate(model, { thread: [{ id: 'q1', step: 'park', text: 'Why?', answer: 'Because.', answered_at: 10 }], blob: 'b1' }, 100, false);
  assert.equal(old.answeredStep, null);
  assert.equal(pollUpdate(model, { thread: model.thread, blob: 'b1' }, 100, false).changed, false);
});

const jsonResponse = (body, status = 200) => ({ ok: status < 400, status, json: async () => body });

const recordingFetcher = (calls, reply) => async (path, init) => calls.push({ path, init }) && jsonResponse(reply);

const refusingFetcher = status => async path => (path === '/api/unlock' ? jsonResponse({ token: 'tok' }) : jsonResponse({}, status));

async function openedApi(fetcher) {
  const api = createApi(fetcher);
  await api.unlock('k1');
  return api;
}

function recorder(reply = { ok: true, token: 'tok' }) {
  const calls = [];
  return { calls, fetcher: recordingFetcher(calls, reply) };
}

test('every POST sends the review header and the token', async () => {
  const { calls, fetcher } = recorder();
  const api = await openedApi(fetcher);
  const [unlocked] = calls.splice(0);
  assert.deepEqual([unlocked.path, unlocked.init.body, unlocked.init.headers['X-Horch-Review']], ['/api/unlock', '{"key":"k1"}', '1']);
  await api.draft({ at: 1 });
  await api.ask('park', 'Why?');
  await api.submit({ verdict: 'stop' });
  assert.deepEqual(calls.map(c => c.path), ['/api/draft', '/api/ask', '/api/submit']);
  calls.forEach(call => {
    assert.equal(call.init.method, 'POST');
    assert.deepEqual(call.init.headers, { 'Content-Type': 'application/json', 'X-Horch-Review': '1', 'X-Horch-Token': 'tok' });
  });
  assert.deepEqual(JSON.parse(calls[1].init.body), { step: 'park', text: 'Why?' });
});

test('GET requests carry no token', async () => {
  const { calls, fetcher } = recorder();
  const api = await openedApi(fetcher);
  calls.splice(0);
  await api.state();
  await api.thread();
  assert.deepEqual(calls.map(c => [c.path, c.init.method, c.init.headers['X-Horch-Token']]), [['/api/state', undefined, undefined], ['/api/thread', undefined, undefined]]);
});

test('a refused request rejects with its status', async () => {
  const api = await openedApi(refusingFetcher(409));
  await assert.rejects(api.submit({}), /HTTP 409/);
});

test('a POST that the server forbids says that the page only reads', async () => {
  const api = await openedApi(refusingFetcher(403));
  await assert.rejects(api.submit({}), { readOnly: true });
});

test('a page with no token sends no POST', async () => {
  const { calls, fetcher } = recorder();
  await assert.rejects(createApi(fetcher).draft({}), { readOnly: true });
  assert.deepEqual(calls, []);
});

test('post headers name the review header and the token', () => {
  assert.deepEqual(postHeaders('x'), { 'Content-Type': 'application/json', 'X-Horch-Review': '1', 'X-Horch-Token': 'x' });
});

test('the server draft wins over the browser copy, which is the fallback', () => {
  assert.equal(restoreDraft({ at: 2 }, { at: 1 }).at, 2);
  assert.equal(restoreDraft(null, { at: 1 }).at, 1);
  assert.equal(restoreDraft(null, null).at, 0);
});

test('a broken draft is repaired to a usable shape', () => {
  const draft = restoreDraft({ at: -3, mode: 'x', read: [], pick: null, lines: 'no' }, null);
  assert.deepEqual([draft.at, draft.mode, draft.read, draft.pick, draft.lines, draft.open], [0, 'walk', {}, {}, {}, {}]);
});

const OLD_DRAFT = { blob: 'b0', basis: null, verdict: 'revise', comment: { park: 'Too slow.' }, lines: { 5: { kind: 'delete', text: '', end: 6 } }, pick: { backoff: 'once' } };

test('a draft of another blob fills no line notes, picks or verdict', () => {
  const draft = restoreDraft(OLD_DRAFT, { ...OLD_DRAFT, blob: 'b0' }, { blob: 'b1', basis: null });
  assert.deepEqual([draft.verdict, draft.lines, draft.pick, draft.comment], [null, {}, {}, {}]);
  assert.equal(draft.blob, 'b1');
});

test('an unsent draft of an older blob is offered as text to copy', () => {
  const draft = restoreDraft(OLD_DRAFT, null, { blob: 'b1', basis: null });
  assert.equal(draft.older, 'Verdict: revise\nStep park: Too slow.\nLines 5-6 (delete): Remove this.\nPick backoff: once');
  const html = mainHtml(createModel(STATE), draft);
  assert.match(html, /older version of this document/);
  assert.match(html, /<textarea[^>]*readonly[^>]*>Verdict: revise\nStep park: Too slow\./);
  assert.match(html, /data-older="dismiss"/);
});

test('older notes stay in the draft until the operator dismisses them', () => {
  const kept = restoreDraft({ blob: 'b1', basis: null, older: 'Park: Too slow.' }, null, { blob: 'b1', basis: null });
  assert.equal(kept.older, 'Park: Too slow.');
  assert.doesNotMatch(mainHtml(createModel(STATE), restoreDraft(null, null, { blob: 'b1', basis: null })), /older version/);
});

test('a draft from before the last send is not restored', () => {
  const before = { blob: 'b1', basis: null, verdict: 'approve' };
  const draft = restoreDraft(before, before, { blob: 'b1', basis: 1 });
  assert.deepEqual([draft.verdict, draft.basis, draft.older], [null, 1, '']);
  assert.equal(restoreDraft({ ...before, basis: 1 }, null, { blob: 'b1', basis: 1 }).verdict, 'approve');
});

test('the draft basis is the round the server last sent', () => {
  assert.equal(draftBasis(createModel(STATE)), null);
  assert.equal(draftBasis(createModel({ ...STATE, sent: { round: 2 } })), 2);
  assert.equal(draftBasis(createModel({ ...STATE, sent: {} })), null);
});

test('the submit payload carries the draft basis', () => {
  const { model, draft } = sendScreen();
  draft.basis = 2;
  assert.equal(submitPayload(model, draft).basis, 2);
});

function sentScreen() {
  const { model, draft } = sendScreen();
  draft.verdict = 'revise';
  draft.comment.park = 'Slower.';
  recordSend(model, draft, { round: 1, result: 'annotated', path: 'p', ok: true, repeat: false });
  return { model, draft };
}

test('a send records the round as the draft basis and disables an identical repeat', () => {
  const { model, draft } = sentScreen();
  assert.equal(draft.basis, 1);
  assert.deepEqual(model.sent, { round: 1, result: 'annotated', path: 'p', ok: true });
  const html = sendHtml(model, draft);
  assert.match(html, /id="submit" disabled/);
  assert.match(html, /Round 1 is sent\. Change a note or the verdict to send a new round\./);
});

test('a change after a send offers a new round and says so', () => {
  const { model, draft } = sentScreen();
  draft.verdict = 'approve';
  const html = sendHtml(model, draft);
  assert.doesNotMatch(html, /id="submit" disabled/);
  assert.match(html, />Send as round 2</);
  assert.match(html, /Round 1 was sent\. This sends a new round 2\./);
});

test('the send notice tells a repeat from a new round', () => {
  assert.equal(sendNotice({ ok: true, repeat: false }), 'Sent. You can go back to the terminal.');
  assert.equal(sendNotice({ ok: true, repeat: true, round: 1 }), 'Round 1 was already sent. Nothing new went out.');
  assert.match(sendNotice({ ok: false, repeat: false }), /did not go out/);
});

test('the send notice tells the 3 kinds of repeat apart', () => {
  const path = 'ai_docs/plans/demo/review-spec-1.md';
  assert.equal(sendNotice({ ok: true, repeat: true, retried: false, round: 1, path }), 'Round 1 was already sent. Nothing new went out.');
  assert.equal(sendNotice({ ok: true, repeat: true, retried: true, round: 1, path }), 'The notice for round 1 went out this time.');
  assert.equal(
    sendNotice({ ok: false, repeat: true, retried: true, round: 1, path }),
    `Your notes are saved in ${path}, but the notice did not go out again. Send tries again.`
  );
});

function failedScreen() {
  const { model, draft } = sendScreen();
  draft.verdict = 'revise';
  draft.comment.park = 'Slower.';
  recordSend(model, draft, { round: 1, result: 'annotated', path: 'p', ok: false, repeat: false });
  return { model, draft };
}

const reloaded = (model, draft) => {
  const after = createModel({ ...STATE, sent: { ...model.sent, key: 'k' } });
  const stored = JSON.parse(JSON.stringify({ ...draft, blob: model.blob }));
  const kept = restoreDraft(null, stored, { blob: after.blob, basis: draftBasis(after) });
  return { model: after, draft: kept };
};

const assertRetry = html => {
  assert.doesNotMatch(html, /id="submit" disabled/);
  assert.match(html, />Send the notice again</);
  assert.match(html, /Round 1 is saved, but its notice did not go out\. Send tries the notice again\./);
};

test('a failed notice keeps Send ready to send the notice again', () => {
  const { model, draft } = failedScreen();
  assertRetry(sendHtml(model, draft));
});

test('a failed notice keeps Send ready after a reload of the page', () => {
  const { model, draft } = reloaded(...Object.values(failedScreen()));
  assertRetry(sendHtml(model, draft));
});

test('an arrived notice keeps Send disabled after a reload of the page', () => {
  const { model, draft } = reloaded(...Object.values(sentScreen()));
  const html = sendHtml(model, draft);
  assert.match(html, /id="submit" disabled/);
  assert.match(html, /Round 1 is sent\. Change a note or the verdict to send a new round\./);
});

test('a retry that arrives disables Send', () => {
  const { model, draft } = failedScreen();
  recordSend(model, draft, { round: 1, result: 'annotated', path: 'p', ok: true, repeat: true, retried: true });
  assert.match(sendHtml(model, draft), /id="submit" disabled/);
});

test('the browser draft key names the slug, target and blob', () => {
  assert.equal(draftKey({ slug: 'demo', target: 'spec', blob: 'b1' }), 'horch-review:demo:spec:b1');
});

test('a state without a walkthrough still opens with the send screen', () => {
  const model = createModel({ document: '', blob: 'b', target: 'map' });
  const draft = restoreDraft(null, null);
  assert.equal(model.title, 'map');
  assert.equal(model.steps.length, 0);
  assert.match(sendHtml(model, draft), /You have been through every step/);
  assert.equal(navHtml(model, draft).progress, '0 of 0 steps read');
});

test('the full document bar counts line comments', () => {
  const { model, draft } = fresh();
  draft.mode = 'full';
  assert.match(barHtml(model, draft), /0 line comments/);
  addLineNote(draft, 5, 6);
  assert.match(barHtml(model, draft), /1 line comment</);
});

const PAGE_STATE = {
  document: ['# Plan', '', '## One', '', 'Text one.', '', '## Two', '', 'Text two.', '', '## Tail', '', 'Outside.'].join('\n'),
  blob: 'b1', target: 'spec', slug: 'demo', round: 1, draft: null, thread: [], sent: null,
  walkthrough: { title: 'T', steps: [{ id: 's1', title: 'One', body: 'x', spec_refs: ['One'] }, { id: 's2', title: 'Two', body: 'y', spec_refs: ['Two'] }] }
};
const OUTSIDE_LINE = 13;
const STEP_ONE_LINE = 5;
const SEND_STEP = 2;

const ASK_BOX = /<textarea id="aq" data-ask="([^"]*)"[^>]*>([^<]*)<\/textarea>/;
const askBoxIn = html => {
  const [, step, text] = html.match(ASK_BOX) ?? [];
  return step ? { id: 'aq', dataset: { ask: step }, value: text } : null;
};

const nothing = () => undefined;

const isAgain = child => child.dataset.again !== undefined;

class PageNode {
  textContent = '';
  className = '';
  innerHTML = '';
  dataset = {};
  buttons = [];
  setAttribute = nothing;
  getAttribute = nothing;
  focus = nothing;
  scrollIntoView = nothing;
  replaceChildren(child) {
    this.textContent = child?.textContent ?? '';
    this.child = child;
    this.buttons = [];
  }
  append(...children) {
    this.buttons = children.filter(isAgain);
  }
}

const FULL_PART = /<(h[3-6]) id="(L\d+)">([^<]*)<\/h[3-6]>|<div class="blk" id="(L\d+)"><p>([^<]*)<\/p>/g;

const partFields = ([, tag, headingId, headingText, blockId, blockText]) => tag
  ? { tag, id: headingId, textContent: headingText }
  : { tag: 'blk', id: blockId, textContent: blockText };

function scrollToPart(seen, part) {
  seen.scrolled = part.hidden ? seen.scrolled : part.id;
}

function fullPart(seen, match) {
  const part = { ...partFields(match), hidden: false };
  return Object.assign(part, { scrollIntoView: scrollToPart.bind(null, seen, part) });
}

const fullPartsIn = (seen, html) => [...html.matchAll(FULL_PART)].map(fullPart.bind(null, seen));
const tagOf = selector => selector.replace(/^#full \.?/, '');
const tagsOf = selector => selector.split(', ').map(tagOf);
const hasTag = tags => part => tags.includes(part.tag);
const hasIdSelector = selector => part => `#${part.id}` === selector;
const isShownPart = part => !part.hidden;
const textOf = part => part.textContent;

class MainNode {
  className = '';
  askBox = null;
  fullParts = [];
  #html = '';
  constructor(seen) {
    this.seen = seen;
  }
  get innerHTML() {
    return this.#html;
  }
  set innerHTML(next) {
    this.#html = next;
    this.askBox = askBoxIn(next);
    this.fullParts = fullPartsIn(this.seen, next);
  }
  focus() {
    this.seen.moves += 1;
  }
}

class NoteBox {
  constructor(seen, selector) {
    this.seen = seen;
    this.selector = selector;
  }
  focus() {
    this.seen.focused = this.selector;
  }
  scrollIntoView(options) {
    this.seen.scrolled = [this.selector, options?.block];
  }
}

class PageDocument {
  activeElement = null;
  body = {};
  title = '';
  nodes = new Map();
  constructor(seen) {
    this.seen = seen;
    this.main = new MainNode(seen);
    this.nodes.set('#main', this.main);
  }
  querySelector(selector) {
    const found = selector.startsWith('#L') ? this.partById(selector) : this.pageElement(selector);
    return selector === '#aq' ? this.main.askBox : found;
  }
  pageElement(selector) {
    return selector.startsWith('[data-lt=') ? this.noteBox(selector) : this.node(selector);
  }
  partById(selector) {
    return this.main.fullParts.find(hasIdSelector(selector)) ?? null;
  }
  node(selector) {
    return this.nodes.get(selector) ?? this.nodes.set(selector, new PageNode()).get(selector);
  }
  noteBox(selector) {
    return this.main.innerHTML.includes(selector.slice(1, -1)) ? new NoteBox(this.seen, selector) : null;
  }
  querySelectorAll(selector) {
    return this.main.fullParts.filter(hasTag(tagsOf(selector)));
  }
  createElement() {
    return new PageNode();
  }
}

const okResponse = body => ({ ok: true, json: () => Promise.resolve(body) });
const READS = { '/api/unlock': { token: 'tok' }, '/api/state': PAGE_STATE, '/api/thread': { thread: [], blob: 'b1' }, '/api/draft': { ok: true } };

const isDraftPost = ([path]) => path === '/api/draft';
const isCallTo = path => ([called]) => called === path;
const isSubmitPost = ([path]) => path === '/api/submit';
const sentBody = ([, body]) => JSON.parse(body);
const closestTo = element => ({ closest: () => element });

class PageServer {
  held = new Map();
  calls = [];
  get drafts() {
    return this.calls.filter(isDraftPost).map(sentBody);
  }
  fetch(path, init) {
    this.calls.push([path, init.body]);
    return path in READS ? Promise.resolve(okResponse(READS[path])) : this.hold(path);
  }
  hold(path) {
    const reply = Promise.withResolvers();
    this.held.set(path, reply.resolve);
    return reply.promise;
  }
  answer(path, body) {
    this.held.get(path)(okResponse(body));
  }
  refuse(path, status) {
    this.held.get(path)({ ok: false, status });
  }
}

class PageDriver {
  constructor({ seen, handlers, server, document }) {
    this.seen = seen;
    this.handlers = handlers;
    this.server = server;
    this.document = document;
    this.main = document.main;
  }
  get drafts() {
    return this.server.drafts;
  }
  emit(type, target) {
    this.handlers.get(type)({ target });
  }
  click(dataset, id = '') {
    this.emit('click', closestTo({ id, dataset }));
  }
  type(dataset, value, box = { dataset }) {
    this.emit('input', Object.assign(box, { value }));
  }
  askBox() {
    return this.document.querySelector('#aq');
  }
  goStep(index) {
    this.click({ go: String(index) });
  }
  find(query) {
    this.emit('input', { id: 'find', value: query, dataset: {} });
  }
  shownText() {
    return this.main.fullParts.filter(isShownPart).map(textOf);
  }
  typeQuestion(text) {
    this.type(this.askBox().dataset, text, this.askBox());
  }
  typeComment(step, text) {
    this.type({ comment: step }, text);
  }
  chooseVerdict(value) {
    this.emit('change', { dataset: { verdict: value }, value });
  }
  toast() {
    return this.document.querySelector('#live').textContent;
  }
  toastButtons() {
    return (this.document.querySelector('#live').child?.buttons ?? []).map(textOf);
  }
  callsTo(path) {
    return this.server.calls.filter(isCallTo(path)).length;
  }
  async reply(path, body) {
    this.server.answer(path, body);
    await nextTick();
  }
  async refuse(path, status) {
    this.server.refuse(path, status);
    await nextTick();
  }
}

const removeGlobal = name => delete globalThis[name];
const removeGlobals = names => names.forEach(removeGlobal);

function installGlobals(t, globals) {
  Object.assign(globalThis, globals);
  t.after(removeGlobals.bind(undefined, Object.keys(globals)));
}

const memoryStorage = stored => ({ getItem: key => stored.get(key) ?? null, setItem: stored.set.bind(stored) });

function clearHash(location, data, title, url) {
  Object.assign(location, { hash: '', shown: url });
}

const pageHistory = location => ({ replaceState: clearHash.bind(undefined, location) });

const browserGlobals = ({ seen, handlers, server, document, location }) => ({
  document, location, history: pageHistory(location), fetch: server.fetch.bind(server), scrollY: 0, scrollTo: nothing, setInterval: nothing, CSS: { escape: String },
  localStorage: memoryStorage(seen.stored), addEventListener: handlers.set.bind(handlers)
});

let pageCount = 0;

async function openPage(t, hash = '#key=k1') {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const seen = { moves: 0, focused: '', stored: new Map() };
  const page = { seen, handlers: new Map(), server: new PageServer(), document: new PageDocument(seen), location: { hash, pathname: '/', search: '' } };
  installGlobals(t, browserGlobals(page));
  pageCount += 1;
  await import(`../review-ui/app.js?page=${pageCount}`);
  await nextTick();
  return new PageDriver(page);
}

async function askOnStepOne(t, question) {
  const page = await openPage(t);
  page.typeQuestion(question);
  page.click({}, 'ask');
  return page;
}

const answerQuestion = page => page.reply('/api/ask', { ok: true });

test('a late answer to Send question keeps the text in the question box of another step', async t => {
  const page = await askOnStepOne(t, 'Why one?');
  page.goStep(1);
  page.typeQuestion('typing in step two');
  await answerQuestion(page);
  assert.equal(page.askBox().value, 'typing in step two');
});

test('the sent question leaves the box of its step when it is unchanged', async t => {
  const page = await askOnStepOne(t, 'Why one?');
  page.goStep(1);
  await answerQuestion(page);
  page.goStep(0);
  assert.equal(page.askBox().value, '');
});

test('the sent question leaves the box that is still on the screen', async t => {
  const page = await askOnStepOne(t, 'Why one?');
  await answerQuestion(page);
  assert.equal(page.askBox().value, '');
});

test('text added to the question while it was sent stays in the box and in the draft', async t => {
  const page = await askOnStepOne(t, 'Why one?');
  page.typeQuestion('Why one? And why not two?');
  await answerQuestion(page);
  assert.equal(page.askBox().value, 'Why one? And why not two?');
  page.goStep(1);
  page.goStep(0);
  assert.equal(page.askBox().value, 'Why one? And why not two?');
});

test('an answer that arrives on Check and send reports the question as sent', async t => {
  const page = await askOnStepOne(t, 'Why one?');
  page.goStep(SEND_STEP);
  await answerQuestion(page);
  assert.equal(page.toast(), 'Question sent.');
});

async function sendReview(t) {
  const page = await openPage(t);
  page.chooseVerdict('revise');
  page.goStep(SEND_STEP);
  page.click({}, 'submit');
  return page;
}

const answerSubmit = page => page.reply('/api/submit', { ok: true, round: 1, result: 'annotated', path: 'p' });
const storedDraft = page => JSON.parse(page.seen.stored.get('horch-review:demo:spec:b1'));

test('a late answer to Send review does not move the person who went back to a step', async t => {
  const page = await sendReview(t);
  page.goStep(0);
  const moves = page.seen.moves;
  await answerSubmit(page);
  assert.equal(page.seen.moves, moves);
});

test('a 2nd click on send before the reply sends the review 1 time', async t => {
  const page = await sendReview(t);
  page.goStep(0);
  page.goStep(SEND_STEP);
  page.click({}, 'submit');
  assert.equal(page.server.calls.filter(isSubmitPost).length, 1);
});

test('a comment typed while the review was sent stays saved and counts as not sent', async t => {
  const page = await sendReview(t);
  page.goStep(0);
  page.typeComment('s1', 'one more thing');
  await answerSubmit(page);
  assert.equal(storedDraft(page).comment.s1, 'one more thing');
  page.goStep(SEND_STEP);
  assert.match(page.main.innerHTML, />Send as round 2</);
});

test('a comment typed while the review was sent goes to the server after the reply, on the new round', async t => {
  const page = await sendReview(t);
  page.goStep(0);
  page.typeComment('s1', 'one more thing');
  t.mock.timers.tick(1000);
  const whileSending = page.drafts.filter(draft => draft.comment.s1).length;
  await answerSubmit(page);
  t.mock.timers.tick(1000);
  assert.equal(whileSending, 0);
  assert.deepEqual(page.drafts.map(draft => [draft.comment.s1, draft.basis]).at(-1), ['one more thing', 1]);
});

test('an unchanged review that arrived leaves no draft in the browser', async t => {
  const page = await sendReview(t);
  await answerSubmit(page);
  assert.equal(storedDraft(page), null);
  assert.match(page.main.innerHTML, />Sent</);
});

test('a Send review that fails after the person left the send screen still says so', async t => {
  const page = await sendReview(t);
  page.goStep(0);
  await page.refuse('/api/submit', 500);
  assert.match(page.toast(), /^Could not send\./);
});

test('the page takes the key out of the address and opens for writing', async t => {
  const page = await openPage(t);
  assert.deepEqual(page.server.calls.slice(0, 2).map(([path]) => path), ['/api/unlock', '/api/state']);
  assert.deepEqual([globalThis.location.hash, globalThis.location.shown], ['', '/']);
  assert.equal(page.toast(), '');
});

test('a page with no key shows the document, says that it only reads and sends nothing', async t => {
  const page = await openPage(t, '');
  assert.match(page.main.innerHTML, /<h2>One<\/h2>/);
  assert.match(page.toast(), /only reads now.*same horch review command again/);
  page.typeComment('s1', 'late');
  t.mock.timers.tick(1000);
  assert.deepEqual(page.drafts, []);
});

test('a link that is opened in the same tab opens the page for writing', async t => {
  const page = await openPage(t, '');
  globalThis.location.hash = '#key=k2';
  page.handlers.get('hashchange')({});
  await nextTick();
  page.typeComment('s1', 'in time');
  t.mock.timers.tick(1000);
  assert.equal(page.drafts.length, 1);
});

test('a conflict offers to load the review again in place', async t => {
  const page = await sendReview(t);
  await page.refuse('/api/submit', 409);
  assert.match(page.toast(), /^Not sent\./);
  assert.deepEqual(page.toastButtons(), ['Load again']);
  page.click({ again: '' });
  await nextTick();
  assert.equal(page.callsTo('/api/state'), 2);
  assert.equal(page.callsTo('/api/unlock'), 1);
});

test('a conflict after the person left the send screen keeps its button until it is used', async t => {
  const page = await sendReview(t);
  page.goStep(0);
  await page.refuse('/api/submit', 409);
  t.mock.timers.tick(60000);
  assert.match(page.toast(), /^Not sent\./);
  assert.deepEqual(page.toastButtons(), ['Load again']);
  page.click({ again: '' });
  assert.equal(page.toast(), '');
});

test('a failure that is no conflict offers no second load', async t => {
  const page = await sendReview(t);
  await page.refuse('/api/submit', 500);
  assert.deepEqual(page.toastButtons(), []);
});

async function editFromSendScreen(t, line) {
  const page = await openPage(t);
  page.click({}, 't-full');
  page.click({ add: String(line), end: String(line) });
  page.type({ lt: String(line) }, 'my note');
  page.click({ mode: 'walk' });
  page.goStep(SEND_STEP);
  const [, go] = page.main.innerHTML.match(/data-go="([^"]*)">Edit</);
  page.seen.focused = '';
  page.click({ go });
  return page;
}

test('Edit on a note outside every step opens the full document at that note', async t => {
  const page = await editFromSendScreen(t, OUTSIDE_LINE);
  assert.match(page.main.innerHTML, /<h2>Full document<\/h2>/);
  assert.equal(page.seen.focused, `[data-lt="${OUTSIDE_LINE}"]`);
});

test('Edit puts the note in the middle of the screen, clear of the bottom bar', async t => {
  const page = await editFromSendScreen(t, OUTSIDE_LINE);
  assert.deepEqual(page.seen.scrolled, [`[data-lt="${OUTSIDE_LINE}"]`, 'center']);
});

test('Edit on a note inside a step opens the step with its document text and that note', async t => {
  const page = await editFromSendScreen(t, STEP_ONE_LINE);
  assert.match(page.main.innerHTML, /<h2>One<\/h2>/);
  assert.match(page.main.innerHTML, /<details class="spec" id="spx" open>/);
  assert.equal(page.seen.focused, `[data-lt="${STEP_ONE_LINE}"]`);
});

async function findInDocument(t, query) {
  const page = await openPage(t);
  page.click({}, 't-full');
  page.find(query);
  return page;
}

test('a word that is only in a heading finds that heading', async t => {
  const page = await findInDocument(t, 'tail');
  assert.deepEqual(page.shownText(), ['Tail']);
});

test('an emptied find box shows the whole document again', async t => {
  const page = await findInDocument(t, 'tail');
  page.find('');
  assert.deepEqual(page.shownText(), ['Plan', 'One', 'Text one.', 'Two', 'Text two.', 'Tail', 'Outside.']);
});

test('a heading button moves the page to its heading while a query hides it', async t => {
  const page = await findInDocument(t, 'text two');
  page.click({ jump: '11' });
  assert.equal(page.seen.scrolled, 'L11');
  assert.deepEqual(page.shownText(), ['Text two.', 'Tail']);
});
