import { breakablePath, esc, fmtSeconds, godFileEvidence, notRecorded, pathList, renderFact, diveButton, copyButton, jumpButton } from './format.js';
import fileViewer from './file-viewer.js';

const MODE_LABELS = { checkin: 'Check-in', triage: 'Triage', plan: 'Plan' };
const DASH = '—';
const GOOD_TRAIL = new Set(['done', 'unlanded']);
const FAILED_TRAIL = new Set(['step_failed', 'land_red', 'cancelled', 'stopped']);
const STATUS_CLASSES = { passed: 'rb-ok', failed: 'rb-bad' };
const WAIT_LABELS = {
  blocked_by: 'blocked by',
  own_overlap: 'Own overlaps with',
  exclusive: 'waited on the exclusive task',
  shared_checkout: 'shared the checkout with',
  no_worker: 'no worker for it'
};
const CAUSE_NAMES = {
  append_collision: 'append collision',
  own_too_wide: 'Own too wide',
  serial_chain: 'serial chain',
  shared_edit: 'shared edit',
  exclusive_task: 'exclusive task',
  shared_checkout: 'shared checkout'
};

const words = tag => String(tag).replaceAll('_', ' ');
const causeName = tag => CAUSE_NAMES[tag] ?? words(tag);
const plural = (value, noun) => `${value} ${noun}${value === 1 ? '' : 's'}`;

const splitEntry = entry => [entry.slice(0, entry.indexOf(':')), entry.slice(entry.indexOf(':') + 1)];
const entryOf = id => id.startsWith('G') ? `group:${id}` : `task:${id}`;
const isTask = id => task => task.id === id;
const labelOf = (board, id) => board?.tasks?.find(isTask(id))?.label ?? id;
const unitButton = board => id => diveButton(entryOf(id), labelOf(board, id));

const settle = promise => promise.then(data => ({ data }), error => ({ error: error.message }));
const LOADERS = {
  task: (ctx, part, id, signal) => ctx.api.runTask(part.state.run, id, signal),
  file: (ctx, part, path, signal) => ctx.api.runResource(part.state.run, { path, scope: part.state.scope }, signal),
  chain: (ctx, part, id, signal) => ctx.api.runChain(part.state.run, id, signal)
};

async function load(part, ctx, signal) {
  const [kind, id] = splitEntry(part.state.dive.at(-1));
  return LOADERS[kind] ? settle(LOADERS[kind](ctx, part, id, signal)) : null;
}

const CRUMB_LABELS = {
  task: (id, board) => labelOf(board, id),
  file: path => path,
  chain: id => id === 'longest' ? 'Longest chain' : `Chain #${id}`,
  group: id => `Fan-out ${id}`
};
const crumbLabel = (entry, board) => CRUMB_LABELS[splitEntry(entry)[0]](splitEntry(entry)[1], board);
const crumbOf = board => entry => crumbLabel(entry, board);
const crumbButton = (label, depth) => `<button class="rb-link" data-action="run-crumb" data-depth="${depth}">${esc(label)}</button>`;
const currentCrumb = label => `<span class="rb-crumb" aria-current="page">${esc(label)}</span>`;
const crumbAt = last => (label, depth) => depth === last ? currentCrumb(label) : crumbButton(label, depth);
const crumbLabels = (state, board) => [MODE_LABELS[state.mode], ...state.dive.map(crumbOf(board))];
const crumbs = (state, board) => crumbLabels(state, board).map(crumbAt(state.dive.length)).join('<span class="rb-crumb-sep" aria-hidden="true">/</span>');
const bar = (state, board) => `<nav class="rb-crumbs" aria-label="Deep dive"><button data-action="run-back">← Back</button>${crumbs(state, board)}</nav>`;

const failed = message => `<section class="card rb-card"><p class="form-error" role="alert">${esc(message)}</p></section>`;
const count = text => ` <span class="rb-n">${esc(text)}</span>`;
const card = (id, heading, inner) => `<section class="card rb-card" id="${id}" tabindex="-1"><h2>${heading}</h2>${inner}</section>`;
const diveHead = (title, actions) => `<div class="rb-dive-full rb-head"><h1>${title}</h1>${actions}</div>`;
const layout = ({ title, actions = '', main, side, full = '' }) =>
  `<div class="rb-dive">${diveHead(title, actions)}<div class="rb-content">${main}</div><div class="rb-content">${side}</div>${full}</div>`;
const note = text => `<p class="note">${esc(text)}</p>`;
const seconds = value => Number.isFinite(value) ? fmtSeconds(value) : notRecorded();
const stamp = text => text ? text.slice(5, 16).replace('T', ' ') : DASH;
const table = (heads, rows) => `<div class="rb-table-box"><table class="rb-table"><thead><tr>${heads}</tr></thead><tbody>${rows}</tbody></table></div>`;
const listOr = (items, draw, empty) => items.length ? items.map(draw).join('') : note(empty);
const boardTaskOf = (board, id) => board.tasks.find(task => task.id === id) ?? { id };

const trailClass = kind => GOOD_TRAIL.has(kind) ? 'rb-good' : (FAILED_TRAIL.has(kind) ? 'rb-failed' : '');
const trailRow = item =>
  `<li class="${trailClass(item.kind)}"><span class="rb-k">${esc(stamp(item.at))}</span><span class="rb-k">${esc(words(item.kind))}</span><span class="rb-k">${esc(item.actor ?? '')}</span><span>${esc(item.text)}</span></li>`;
const gapItem = (label, value) => `<li class="rb-trail-gap"><span>${esc(label)}: ${value}</span></li>`;
const compactionText = item => esc([stamp(item.at), item.role, item.outcome, item.tokens].filter(Boolean).join(' · '));
const conflictText = item => `${esc(stamp(item.at))} on ${esc(item.branch ?? DASH)}: ${item.files.map(breakablePath).join(', ')}`;
const drawnItems = (label, items, draw) => items.length ? items.map(item => gapItem(label, draw(item))) : [gapItem(label, 'none')];
const gapItems = (label, fact, draw) => fact.recorded ? drawnItems(label, fact.value, draw) : [gapItem(label, notRecorded(fact.reason))];
const gaps = data => [...gapItems('Compactions', data.compactions, compactionText), ...gapItems('Landing conflicts', data.conflicts, conflictText)].join('');
const trailCard = data => card('rb-dive-trail', `Trail in order${count(plural(data.trail.length, 'record'))}`, `<ol class="rb-trail">${data.trail.map(trailRow).join('')}${gaps(data)}</ol>`);

const firstCheck = steps => steps.find(step => step.name === 'check');
const stepText = step => step ? `<strong class="${STATUS_CLASSES[step.status] ?? ''}">${esc(words(step.status))}</strong>` : 'no check step';
const FIRST_PASS_TEXTS = new Map([[true, '<strong class="rb-ok">passed</strong>'], [false, '<strong class="rb-bad">not passed on round 1</strong>']]);
const checkText = data => FIRST_PASS_TEXTS.get(data.check_first_pass) ?? stepText(firstCheck(data.steps));
const summary = data => data.summary ? `<p class="rb-say">${esc(data.summary)}</p>` : note(`State ${data.task.state}. No DONE summary yet.`);
const endedCard = data => card('rb-dive-ended', 'How it ended',
  `${summary(data)}<p class="note">First check: ${checkText(data)} · Attempts: <strong>${esc(data.task.attempts)}</strong></p>`);

const SPLIT = [['wait_s', 'rb-fill-dep', 'wait'], ['work_s', 'rb-fill-work', 'work'], ['landing_s', 'rb-fill-landing-seg', 'landing']];
const tenths = value => Math.round(value * 10) / 10;
const add = (left, right) => left + right;
const splitValues = timing => SPLIT.map(([key]) => timing[key]);
const splitTotal = timing => splitValues(timing).reduce(add, 0);
const splitLabel = timing => SPLIT.map(([key, , label]) => `${label} ${fmtSeconds(timing[key])}`).join(', ');
const startsOf = widths => widths.map((_, index) => tenths(widths.slice(0, index).reduce(add, 0)));
const splitRect = (widths, starts) => ([, fill], index) => `<rect class="${fill}" x="${starts[index]}" y="0" width="${widths[index]}" height="6"/>`;
const shareOf = total => value => tenths(100 * value / total);
const widthsOf = timing => splitValues(timing).map(shareOf(splitTotal(timing)));
const rectsOf = widths => SPLIT.map(splitRect(widths, startsOf(widths))).join('');
const splitRects = timing => rectsOf(widthsOf(timing));
const splitBar = timing => timing && splitTotal(timing) > 0
  ? `<svg class="rb-svg" viewBox="0 0 100 6" preserveAspectRatio="none" role="img" aria-label="${esc(splitLabel(timing))}">${splitRects(timing)}</svg>` : '';
const timingText = timing => timing ? esc(SPLIT.map(([key]) => fmtSeconds(timing[key])).join(' · ')) : notRecorded();

const worktreeText = worktree => worktree ? `${esc(worktree.path)} <span class="meta">${esc(worktree.branch)}</span>` : notRecorded();
const personaLink = persona => persona ? `<button class="rb-link" data-action="run-teammate" data-name="${esc(persona)}">${esc(persona)}</button>` : DASH;
const recordOf = data => data.task.record_id ?? data.workers.at(-1)?.record_id;
const groupText = task => task.group ? unitButton(null)(task.group) : DASH;
const fact = (term, value, wide = false) => `<div${wide ? ' class="rb-span-all"' : ''}><dt>${term}</dt><dd>${value}</dd></div>`;
const whereFacts = (data, agents) => `<dl class="rb-facts">${[
  fact('worktree', worktreeText(data.worktree), true),
  fact('pane', jumpButton(recordOf(data), agents)),
  fact('persona', personaLink(data.task.persona)),
  fact('wave · group', `${esc(data.task.wave ?? DASH)} · ${groupText(data.task)}`),
  fact('wait · work · landing', timingText(data.timing), true)
].join('')}</dl>`;
const workerName = worker => esc(worker.role ?? worker.worker_id);
const sessionLink = worker => `<button class="rb-link" data-session="${esc(worker.record_id)}" aria-label="Open the session of ${workerName(worker)}">${workerName(worker)}</button>`;
const workerCell = worker => worker.record_id ? sessionLink(worker) : workerName(worker);
const workerRow = worker =>
  `<tr><td class="meta">${workerCell(worker)}</td><td class="rb-num">${esc(worker.attempt ?? DASH)}</td><td>${esc(worker.status)}</td><td>${esc(stamp(worker.claimed_at))}</td><td>${esc(stamp(worker.ended_at))}</td></tr>`;
const workers = list => list.length
  ? table('<th>worker</th><th class="rb-num">attempt</th><th>status</th><th>claimed</th><th>ended</th>', list.map(workerRow).join('')) : note('No worker claimed it yet.');
const whereCard = (data, agents) => card('rb-dive-where', 'Where it ran', `${whereFacts(data, agents)}${splitBar(data.timing)}${workers(data.workers)}`);

const waitRow = board => segment => `<li>${esc(WAIT_LABELS[segment.kind] ?? words(segment.kind))} ${segment.holders.map(unitButton(board)).join(' ')} · ${fmtSeconds(segment.duration_s)}</li>`;
const waitList = board => waits =>
  `${waits.segments.length ? `<ul class="rb-plain">${waits.segments.map(waitRow(board)).join('')}</ul>` : note('It did not wait on another task.')}`
  + `<p class="note">Ready without a conflict: ${renderFact(waits.ready_cause, esc)}</p>`;
const causeText = wait => wait.cause ? `<span class="rb-why">${esc(wait.cause)}</span>` : '';
const recordedWaitRow = wait => `<li>waited for ${esc(wait.label)} · ${esc(wait.text)}${wait.end ? '' : ' so far'}${causeText(wait)}</li>`;
const recordedWaitList = waits => waits.length ? `<ul class="rb-plain">${waits.map(recordedWaitRow).join('')}</ul>` : note('It did not wait.');
const waitsBody = (data, board) => data.recorded_waits.recorded ? recordedWaitList(data.recorded_waits.value) : renderFact(data.waits, waitList(board));
const holdsText = holds => holds.length ? holds.map(hold => `${esc(hold.cause ?? hold.label)} · ${esc(hold.text)}`).join('; ') : 'none';
const waitsCard = (data, board) => card('rb-dive-waits', 'Each wait and its cause', `${waitsBody(data, board)}<p class="note">Holds: ${renderFact(data.holds, holdsText)}</p>`);

const answerText = item => item.open ? `<span class="rb-tag rb-tag-warn">open for ${esc(item.text)}</span>` : `${esc(item.answer ?? DASH)} <span class="meta">after ${esc(item.text)}</span>`;
const questionRow = item => `<li><span class="rb-what">${esc(item.question)}<span class="rb-why">${esc(item.from ?? DASH)} · ${esc(stamp(item.asked_at))}</span><span class="rb-why">${answerText(item)}</span></span></li>`;
const questionList = items => items.length ? `<ul class="rb-rank">${items.map(questionRow).join('')}</ul>` : note('No question was asked.');
const questionsCard = data => card('rb-dive-questions', 'Questions and answers', renderFact(data.questions, questionList));

const inside = (file, own) => file === own || file.startsWith(own.endsWith('/') ? own : `${own}/`);
const changedIn = (changed, own) => changed.filter(file => inside(file, own)).length;
const isOutside = ownList => file => !ownList.some(own => inside(file, own));
const usage = used => used ? '<span class="rb-ok">changed</span>' : '<span class="rb-tag rb-tag-warn">not changed</span>';
const ownRow = changed => own => `<tr><td class="rb-path">${breakablePath(own)}</td><td class="rb-num">${changedIn(changed, own)}</td><td>${usage(changedIn(changed, own) > 0)}</td></tr>`;
const ownTable = (ownList, changed) => ownList.length
  ? table('<th>Own path</th><th class="rb-num">files changed in it</th><th></th>', ownList.map(ownRow(changed)).join('')) : note('Own is empty.');
const outsideText = outside => outside.length
  ? `<span class="rb-tag rb-tag-bad">${outside.length} changed outside Own</span> <span class="meta">${outside.map(breakablePath).join(', ')}</span>`
  : '<span class="rb-tag rb-tag-good">no change outside Own</span>';
const capNote = (data, changed) => data.changed_total > changed.length ? note(`The first ${changed.length} of ${data.changed_total} changed files are compared.`) : '';
const comparedOwn = (data, changed) => `${ownTable(data.task.own, changed)}${capNote(data, changed)}<p class="rb-say">${outsideText(changed.filter(isOutside(data.task.own)))}</p>`;
const ownOnly = data => `${listOr(data.task.own, own => `<li class="meta">${esc(own)}</li>`, 'Own is empty.')}<p class="note">Changed files: ${notRecorded(data.changed_files.reason)}</p>`;
const ownBody = data => data.changed_files.recorded ? comparedOwn(data, data.changed_files.value) : `<ul class="rb-plain">${ownOnly(data)}</ul>`;
const ownCard = data => card('rb-dive-own', `Own against the files it changed${count(`${data.task.own.length} Own`)}`, ownBody(data));

const stepTime = step => step.started_at && step.ended_at ? fmtSeconds((Date.parse(step.ended_at) - Date.parse(step.started_at)) / 1000) : notRecorded();
const stepRow = step => `<tr><td class="meta">${esc(step.name)}</td><td class="${STATUS_CLASSES[step.status] ?? ''}">${esc(words(step.status))}</td><td class="rb-num">${stepTime(step)}</td></tr>`;
const stepsCard = data => card('rb-dive-steps', 'Finish steps',
  data.steps.length ? table('<th>step</th><th>result</th><th class="rb-num">time</th>', data.steps.map(stepRow).join('')) : note('No finish step yet.'));
const reviewButton = label => diveButton(`task:${label}`, label);
const reviewsCard = task => task.review_labels?.length ? card('rb-dive-reviews', `Folded review tasks${count(task.review_labels.length)}`, `<p class="rb-actions">${task.review_labels.map(reviewButton).join('')}</p>`) : '';

const openButton = (file, task, source, label) =>
  `<button class="rb-small" data-action="run-file-open" data-path="${esc(file.path)}" data-task="${esc(task)}" data-source="${source}">${label}</button>`;
const snapshotButton = (file, task) => file.has_snapshot ? openButton(file, task, 'snapshot', 'Open snapshot') : '';
const fileRow = task => file =>
  `<li><span class="rb-what">${esc(file.label)} <span class="rb-pill rb-pill-dim">${esc(file.kind)}</span><span class="rb-why">${esc(file.path)}</span></span>`
  + `<span class="rb-actions">${openButton(file, task, '', 'Open')}${snapshotButton(file, task)}</span></li>`;
const filesCard = data => card('rb-dive-files', `Files to read${count(data.files.length)}`,
  data.files.length ? `<ul class="rb-rank">${data.files.map(fileRow(data.task.id)).join('')}</ul>` : note('The run names no readable file for this task.'));
const filePanel = (run, task) => `<section id="rb-file-panel" tabindex="-1" aria-label="File">${fileViewer.panel(run, task)}</section>`;

const taskDive = (data, part) => layout({
  title: `${esc(data.task.label ?? data.task.id)} · ${esc(data.task.title)}`,
  actions: `<div class="rb-actions"><span class="meta">horch ledger show ${esc(data.task.id)}</span>${copyButton(`horch ledger show ${data.task.id}`)}</div>`,
  main: `${trailCard(data)}${filesCard(data)}${filePanel(part.state.run, data.task.id)}`,
  side: `${endedCard(data)}${whereCard(data, part.agents)}${waitsCard(data, part.board)}${questionsCard(data)}${ownCard(data)}${stepsCard(data)}${reviewsCard(data.task)}`
});

const resourceTask = board => entry => typeof entry === 'string' ? boardTaskOf(board, entry) : { ...boardTaskOf(board, entry.id), ...entry };
const changedCount = value => Number.isFinite(value) ? esc(value) : notRecorded();
const waitedOn = (list, board) => list?.length ? list.map(unitButton(board)).join(' ') : (list ? DASH : notRecorded());
const resourceRow = board => task =>
  `<tr><td>${unitButton(board)(task.id)}</td><td class="rb-wrap">${esc(task.title)}</td><td>${esc(task.persona ?? DASH)}</td><td class="rb-num">${changedCount(task.changed_in_path)}</td><td>${waitedOn(task.waited_on, board)}</td></tr>`;
const resourceTasks = (data, board) => card('rb-dive-needs', `Every task that needed it, in order${count(plural(data.tasks.length, 'task'))}`,
  table('<th>task</th><th>title</th><th>persona</th><th class="rb-num">changed in it</th><th>waited on</th>', data.tasks.map(resourceTask(board)).map(resourceRow(board)).join('')));

const causeRow = cause => `<p class="rb-say"><span class="rb-tag rb-tag-bad">${esc(causeName(cause.name))}</span> ${esc(cause.evidence)}</p>`;
const remedyOf = data => data.remedy ?? data.causes[0]?.remedy;
const remedy = data => remedyOf(data) ? `<p class="rb-say">Remedy: <strong>${esc(remedyOf(data))}</strong></p>` : '';
const causesCard = data => card('rb-dive-causes', 'Cause and remedy', data.causes ? `${data.causes.map(causeRow).join('')}${remedy(data)}` : notRecorded());

const overlapText = overlaps => plural(overlaps, 'overlap');
const waiterRow = board => pair =>
  `<li><button class="rb-linkable" data-action="run-dive" data-dive="${esc(entryOf(pair.waiting))}"><span class="rb-what">${esc(labelOf(board, pair.waiting))} waited on ${esc(labelOf(board, pair.holding))}<span class="rb-why">${esc(overlapText(pair.overlaps))}</span></span><span class="rb-v">${fmtSeconds(pair.wait_s)}</span></button></li>`;
const waiters = (list, board) => list.length ? `<ul class="rb-rank">${list.map(waiterRow(board)).join('')}</ul>` : note('No task waited on it in this run.');
const waitersCard = (data, board) => card('rb-dive-waiters', 'Who waited on whom', data.waited_on ? waiters(data.waited_on, board) : notRecorded());

const hotspotFacts = spot => `<dl class="rb-facts">${[
  fact('recent runs', esc(spot.runs)), fact('runs that touch it', esc(spot.runs_touching)),
  fact('tasks that need it', esc(spot.tasks)), fact('wait on it', fmtSeconds(spot.wait_s))
].join('')}</dl>`;
const hotspotCard = data => card('rb-dive-hotspot', 'Across recent runs', data.hotspot ? renderFact(data.hotspot, hotspotFacts) : notRecorded());

const evidenceCard = data => card('rb-dive-evidence', 'Break it down first?', data.god_file ? godFileEvidence(data.god_file) : note('No evidence to break this path down first.'));

const resourceDive = (data, part) => layout({
  title: `${esc(data.path)} <span class="rb-pill rb-pill-dim">${esc(data.scope)}</span>`,
  main: resourceTasks(data, part.board),
  side: `${causesCard(data)}${evidenceCard(data)}${waitersCard(data, part.board)}${hotspotCard(data)}`
});

const chainItems = data => data.items ?? data.tasks.map(id => ({ id }));
const nodeLabel = item => item.count ? `${item.id} ×${item.count}` : item.id;
const node = item => `<button class="rb-node" data-action="run-dive" data-dive="${esc(entryOf(item.id))}">${esc(nodeLabel(item))}</button>`;
const arrow = link => `<span class="rb-arrow">→ ${link ? fmtSeconds(link.wait_s) : ''} →</span>`;
const flowPart = links => (item, index) => `${index ? arrow(links[index - 1]) : ''}${node(item)}`;
const chainLine = (items, links) => `<div class="rb-chainline">${items.map(flowPart(links)).join('')}</div>`;
const shares = (link, key) => link.shared.length ? `<span class="meta">${pathList(key, link.shared)}</span>` : 'no resource';
const linkRow = (link, key) => link ? `<tr class="rb-sub"><td colspan="2">↓ waited ${fmtSeconds(link.wait_s)} · shares ${shares(link, key)}</td></tr>` : '';
const itemTitle = (item, board) => item.title ?? boardTaskOf(board, item.id).title ?? '';
const itemRow = board => item => `<tr><td>${unitButton(board)(item.id)}</td><td class="rb-wrap">${esc(itemTitle(item, board))}</td></tr>`;
const chainRow = (links, board) => (item, index) => `${index ? linkRow(links[index - 1], `link:${index}`) : ''}${itemRow(board)(item)}`;
const chainTable = (items, links, board) => table('<th>task</th><th>title</th>', items.map(chainRow(links, board)).join(''));
const chainFlow = (data, board) => card('rb-dive-flow', 'Tasks in order, with the resource of each link',
  `${chainLine(chainItems(data), data.links ?? [])}${chainTable(chainItems(data), data.links ?? [], board)}`);
const costCard = data => card('rb-dive-cost', 'What it cost',
  Number.isFinite(data.total_wait_s) ? `<p class="rb-say">The links cost <strong>${fmtSeconds(data.total_wait_s)}</strong> of blocked-by wait.</p>` : notRecorded());
const sharedRow = path => `<li>${diveButton(`file:${path}`, path)}</li>`;
const sharedCard = data => card('rb-dive-shared', 'Shared resources',
  data.shared ? (data.shared.length ? `<ul class="rb-plain">${data.shared.map(sharedRow).join('')}</ul>` : note('The links share no resource.')) : notRecorded());

const chainDive = (data, part) => layout({
  title: `${esc(crumbLabel(`chain:${data.id}`))} · ${chainItems(data).length} steps`,
  main: chainFlow(data, part.board),
  side: `${costCard(data)}${sharedCard(data)}`
});

const memberOf = board => member => ({ ...boardTaskOf(board, member.id), ...member });
const bySeq = (left, right) => left.seq - right.seq;
const withId = group => (id, index) => ({ ...group.members?.[index], id });
const membersOf = (group, board) => group.tasks.map(withId(group)).map(memberOf(board)).sort(bySeq);
const memberRow = board => task =>
  `<tr><td>${unitButton(board)(task.id)}</td><td class="rb-wrap">${esc(task.title)}</td><td>${esc(task.state)}</td><td class="rb-num">${seconds(task.wait_s)}</td><td class="rb-num">${seconds(task.work_s)}</td></tr>`;
const memberTable = (members, board) => table('<th>task</th><th>title</th><th>state</th><th class="rb-num">wait</th><th class="rb-num">work</th>', members.map(memberRow(board)).join(''));
const labelsOf = (ids, board) => ids.map(id => labelOf(board, id)).join(', ');
const blockers = (group, board) => group.blocked_by.length ? `blocked by ${labelsOf(group.blocked_by, board)}` : 'no blocker';
const groupCard = (group, members, board) =>
  `<section class="card rb-card rb-dive-full" id="rb-dive-members"><h2>${esc(group.persona ?? DASH)} · ${esc(blockers(group, board))}${count(plural(members.length, 'task'))}</h2>${memberTable(members, board)}</section>`;
const groupLayout = (group, members, board) =>
  `<div class="rb-dive">${diveHead(`${esc(group.id)} · fan-out of ${plural(members.length, 'task')} · ${esc(group.title_pattern)}`, '')}${groupCard(group, members, board)}</div>`;
const groupOf = (board, id) => board.groups.find(group => group.id === id);
const groupDive = (board, id) => groupOf(board, id) ? groupLayout(groupOf(board, id), membersOf(groupOf(board, id), board), board) : failed(`No fan-out group ${id} in this run.`);

const RENDERERS = { task: taskDive, file: resourceDive, chain: chainDive };
const fetched = (part, kind) => part.diveData.error ? failed(part.diveData.error) : RENDERERS[kind](part.diveData.data, part);
const body = (part, [kind, id]) => kind === 'group' ? groupDive(part.board, id) : fetched(part, kind);
const render = part => `${bar(part.state, part.board)}${body(part, splitEntry(part.state.dive.at(-1)))}`;

const popTo = (element, ctx) => ctx.setRuns({ dive: ctx.state.runs.dive.slice(0, Number(element.dataset.depth)) }, { push: true });
const openTeammate = (element, ctx) => ctx.openTeammate(element.dataset.name);

export default { load, render, actions: { 'run-crumb': popTo, 'run-teammate': openTeammate } };
