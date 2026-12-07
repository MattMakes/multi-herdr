import { dateTime, esc, integer, title } from '../format.js';
import { table } from '../tables.js';
import { idButton, kindText, markerBadge } from '../views/memory.js';

const DASH = '—';
const LINK_GROUPS = [
  ['abstracted_from', 'Abstracted from'],
  ['evidence_worked', 'Evidence it worked'],
  ['evidence_failed', 'Evidence it failed'],
  ['evidence_not_tried', 'Evidence not tried'],
  ['related', 'Related']
];

const load = (id, ctx, signal) => ctx.api.memoryDetail(id, signal);

const plain = value => value === null || value === undefined || value === '' ? DASH : value;
const listText = values => values?.length ? values.join(', ') : 'Any';
const fact = ([label, value]) => `<div><dt>${esc(label)}</dt><dd>${value}</dd></div>`;
const facts = list => `<dl class="drawer-facts">${list.map(fact).join('')}</dl>`;

const section = (name, content) =>
  `<section class="card"><div class="section-head"><div><h2>${esc(name)}</h2></div></div>${content}</section>`;

function head(data) {
  const item = data.memory;
  const eyebrow = `Memory #${item.memory_id} · ${kindText(item.kind)}`;
  return `<div class="drawer-head"><div><small class="drawer-eyebrow">${esc(eyebrow)}</small><h2 id="drawer-title">${esc(item.summary)}</h2></div><button data-close="drawer">Close</button></div>`;
}

const verdictText = verdicts => `${integer(verdicts.helpful)} / ${integer(verdicts.harmless)} / ${integer(verdicts.harmful)}`;

const recheckText = item => item.recheck_reason ? `${title(item.recheck_reason)} · ${dateTime(item.recheck_at)}` : DASH;
const endedText = item => item.ended_at ? dateTime(item.ended_at) : DASH;
const proposedIn = data => [data.proposed_run_id, data.proposed_task_id].filter(Boolean).join(' · ') || DASH;
const escaped = ([label, text]) => [label, esc(text)];

const itemFacts = item => [
  ['Status', title(item.status)],
  ['Age', `${integer(item.age_days)} days`],
  ['Recalls', integer(item.verdicts.recall_count)],
  ['Helpful / harmless / harmful', verdictText(item.verdicts)],
  ['Re-check', recheckText(item)],
  ['Ended (UTC)', endedText(item)],
  ['End reason', plain(item.end_reason)]
];

const originFacts = data => [
  ['Created (UTC)', dateTime(data.created_at)],
  ['Updated (UTC)', dateTime(data.updated_at)],
  ['Proposed by', plain(data.proposed_by)],
  ['Proposed in', proposedIn(data)]
];

const overviewFacts = data =>
  facts([['Confidence', markerBadge(data.memory.marker)], ...[...itemFacts(data.memory), ...originFacts(data)].map(escaped)]);

const ENUM_FIELDS = new Set(['polarity', 'origin']);
const fieldValue = (key, value) => ENUM_FIELDS.has(key) ? title(value) : value;
const contentFact = ([key, value]) => [title(key), esc(plain(fieldValue(key, value)))];
const contentFields = content => Object.entries(Object.values(content ?? {})[0] ?? {});
const contentList = content => `<div class="memory-content">${facts(contentFields(content).map(contentFact))}</div>`;
const bodyText = data => `<p class="memory-body">${esc(data.body)}</p>`;

const scopeText = applies => applies.project_key ? `Project wall: ${applies.project_key}` : 'Cross-project';
const scopeFacts = applies => facts([
  ['Scope', esc(scopeText(applies))],
  ['Languages', esc(listText(applies.languages))],
  ['Path globs', esc(listText(applies.path_globs))],
  ['Task kinds', esc(listText(applies.task_kinds))],
  ['Context', esc(plain(applies.context))]
]);

const CITATION_COLUMNS = [
  { label: 'Kind', value: row => row.kind, format: title },
  { label: 'Reference', value: row => row.reference },
  { label: 'Cited (UTC)', value: row => row.cited_at, format: dateTime },
  { label: 'File digest', value: row => row.file_digest, clip: true }
];

const RECALL_COLUMNS = [
  { label: 'Recalled (UTC)', value: row => row.recalled_at, format: dateTime },
  { label: 'Run', value: row => row.run_id },
  { label: 'Task', value: row => row.task_id },
  { label: 'Worker', value: row => row.worker_id },
  { label: 'Verdict', value: row => row.verdict ?? 'unmarked', format: title },
  { label: 'Note', value: row => row.verdict_note, clip: true },
  { label: 'Marked (UTC)', value: row => row.marked_at, format: dateTime }
];

const sortOf = (ctx, id) => ctx.state?.sorts?.[id];

const direction = link => link.outgoing ? '' : ' <small>links here</small>';
const linkItem = link => `<li>${idButton(link.memory_id)} <span class="meta">${esc(kindText(link.memory_kind))}</span> ${esc(link.summary)}${direction(link)}</li>`;
const isKind = kind => link => link.kind === kind;
const linkGroup = links => ([kind, label]) => [label, links.filter(isKind(kind))];
const hasLinks = ([, links]) => links.length > 0;
const groupMarkup = ([label, links]) => `<h3>${esc(label)}</h3><ul class="memory-links">${links.map(linkItem).join('')}</ul>`;

function evidence(links) {
  const groups = LINK_GROUPS.map(linkGroup(links ?? [])).filter(hasLinks);
  return groups.length ? `<div class="memory-evidence">${groups.map(groupMarkup).join('')}</div>` : '<p class="note">No linked memories.</p>';
}

const revisionHead = revision => [`Revision ${revision.revision_no}`, dateTime(revision.changed_at), revision.note].filter(Boolean).join(' · ');
const revisionItem = revision =>
  `<details class="memory-revision"><summary>${esc(revisionHead(revision))}</summary><p><strong>${esc(revision.prior_summary)}</strong></p><p class="memory-body">${esc(revision.prior_body)}</p></details>`;
const revisions = list => list?.length ? list.map(revisionItem).join('') : '<p class="note">No revisions. This is the first version.</p>';

const parts = (data, ctx) => [
  head(data),
  overviewFacts(data),
  section('Memory', bodyText(data) + contentList(data.content)),
  section('Applies when', scopeFacts(data.memory.applies_when)),
  section('Citations', table('citations', CITATION_COLUMNS, data.memory.citations, { sort: sortOf(ctx, 'citations'), empty: 'No citations.' })),
  section('Evidence links', evidence(data.links)),
  section('Recall verdicts', table('recalls', RECALL_COLUMNS, data.recalls ?? [], { sort: sortOf(ctx, 'recalls'), empty: 'No worker recalled this memory yet.' })),
  section('Revision history', revisions(data.revisions))
];

const render = (data, ctx) => parts(data, ctx).join('');

export default { load, render };
