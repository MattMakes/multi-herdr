import { breakablePath, copyButton, diveButton, esc, fmtSeconds, fromPastRuns, jumpButton, notEstimated, notRecorded, renderFact, unblockerPill } from './format.js';
import strip from './strip.js';

const HEADLINE_PARTS = ['done_by_work_time', 'left', 'lands_in', 'waits_on_you'];
const SCRUB_MS = 120;
const LONGEST_SCRUB_STEP_S = 60;
const SCRUB_STEPS = 100;
const HELD_KINDS = { unlanded: 'unlanded', operator_hold: 'operator hold', workflow_gate: 'workflow gate' };
const STUCK_KINDS = {
  still: 'no progress for 10 m or more', own_overlap: 'Own overlap', exclusive: 'exclusive task', shared_checkout: 'shared checkout',
  capacity: 'no capacity', no_worker: 'no worker', ready_not_recorded: 'ready, why is not recorded yet', blocked_by: 'blocked by'
};
const KPIS = [['done', ['done']], ['running', ['running', 'landing']], ['queued', ['queued']], ['held', ['held']]];
const NO_PLAN_FOLDER = 'no plan folder found';
const STAGE_ATTRIBUTES = { not_found: ` data-tip="${NO_PLAN_FOLDER}" tabindex="0"` };
const STAGE_NOTES = { not_recorded: stage => ` ${notRecorded(stage.reason)}` };
const STAGE_SEPARATOR = '<li class="rb-stage-sep" aria-hidden="true">·</li>';
const HEADLINE_SEPARATOR = '<span class="rb-headline-sep" aria-hidden="true">·</span>';

const openGroups = new Set();
const scrub = { timer: null };

const banner = part => `${stageLine(part.board)}${timeInState(part.board.time_in_state)}${headline(part.board.headline, part.state.as_of)}${asOfSlider(part)}`;

const render = part =>
  `${banner(part)}<div class="rb-grid rb-grid-2">${needsYou(verdictOf(part))}${stuck(verdictOf(part))}${progress(part)}</div>`
  + `${strip.render(part)}${whoWorks(part)}`;

const verdictOf = part => part.board.verdicts?.checkin ?? {};

const card = (number, title, body, className = 'card rb-card') =>
  `<section class="${className}" id="checkin-card-${number}" tabindex="-1" aria-labelledby="checkin-card-${number}-title">`
  + `<h2 id="checkin-card-${number}-title">${number} · ${title}</h2>${body}</section>`;

const plural = (count, noun) => `${count} ${noun}${count === 1 ? '' : 's'}`;

const stageLine = board => board.stage_line?.stages?.length ? stageList(board.stage_line, folderNote(board.plan_folder)) : '';
const stageList = (line, note) => `<ol class="rb-stages" aria-label="Stage of the idea">${line.stages.map(stageItem(line)).join(STAGE_SEPARATOR)}${note}</ol>`;
const folderNote = folder => folder?.recorded === false ? `<li class="rb-stage-note">${NO_PLAN_FOLDER}</li>` : '';
const isPresent = (line, stage) => stage.name === line.current;
const currentMark = (line, stage) => isPresent(line, stage) ? ' aria-current="step"' : '';
const preBuildNote = (line, stage) => isPresent(line, stage) && line.is_pre_build ? `<li>${notEstimated()}</li>` : '';
const stageNote = stage => STAGE_NOTES[stage.state]?.(stage) ?? '';
const stageItem = line => stage =>
  `<li class="rb-stage rb-stage-${esc(stage.state)}"${currentMark(line, stage)}${STAGE_ATTRIBUTES[stage.state] ?? ''}>${esc(stage.name)}${stageNote(stage)}</li>${preBuildNote(line, stage)}`;

const stateTime = row => `${esc(row.label)} <span class="rb-dur">${esc(row.text)}</span>`;
const stateTimes = rows => rows.length ? rows.map(stateTime).join(' · ') : 'no time yet';
const timeInState = fact => fact ? `<p class="note" id="checkin-time-in-state">Time in each run state: ${renderFact(fact, stateTimes)}</p>` : '';

const headlineParts = value => HEADLINE_PARTS.map(key => value?.[key]).filter(Boolean);
const headlinePart = part =>
  `<button class="rb-headline-part" data-action="run-focus" data-target="${esc(part.target)}">${esc(part.text)}</button>`;
const replayMark = asOf => asOf ? `<span class="rb-pill rb-pill-past" role="status">replay · as of ${utcLabel(isoOf(toSeconds(asOf)))}</span>` : '';
const headline = (value, asOf) => `<p class="rb-headline" id="checkin-headline">${headlineParts(value).map(headlinePart).join(HEADLINE_SEPARATOR)}${replayMark(asOf)}</p>`;

const toSeconds = text => Math.floor(Date.parse(text) / 1000);
const isoOf = seconds => new Date(seconds * 1000).toISOString().replace('.000Z', 'Z');
const utcLabel = iso => `${iso.slice(0, 16).replace('T', ' ')} UTC`;
const replayTime = part => part.state.as_of || part.board.as_of || '';
const sliderEnd = board => board.run.ended_at ?? board.generated_at;
const sliderLabel = asOf => asOf ? utcLabel(isoOf(toSeconds(asOf))) : 'now (live)';
const scrubStep = seconds => Math.min(LONGEST_SCRUB_STEP_S, Math.max(1, Math.floor(seconds / SCRUB_STEPS)));
const liveButton = asOf => `<button class="rb-small" data-action="run-live"${asOf ? '' : ' disabled'}>Live</button>`;

function asOfSlider(part) {
  const [start, end] = [toSeconds(part.board.run.started_at), toSeconds(sliderEnd(part.board))];
  const asOf = replayTime(part);
  if (!Number.isFinite(start) || !Number.isFinite(end)) return '';
  return `<div class="rb-asof"><input id="rb-asof" type="range" min="${start}" max="${end}" step="${scrubStep(end - start)}" value="${asOf ? toSeconds(asOf) : end}" data-action="run-asof" aria-label="As of" aria-valuetext="${sliderLabel(asOf)}">`
    + `<output for="rb-asof">${sliderLabel(asOf)}</output>${liveButton(asOf)}</div>`;
}

const OPERATOR_SOURCES = [['Questions', 'open questions to you', 'open_operator_questions'], ['Gates', 'review, PR merge and install approvals', 'operator_gates']];
const operatorSource = needs => ([label, detail, key]) => operatorRows(`${label}<span class="rb-why">${detail}</span>`, needs?.[key]);
const needsYou = verdict => card(1, 'Needs you',
  `<ul class="rb-rank">${heldRows(verdict.needs_you?.held ?? [])}${OPERATOR_SOURCES.map(operatorSource(verdict.needs_you)).join('')}</ul>`);

const heldRows = held => held.length ? held.map(heldItem).join('') : '<li><span class="rb-what meta">No held task.</span></li>';
const heldKind = item => HELD_KINDS[item.held_kind] ?? item.held_kind;
const heldItem = item =>
  `<li><button class="rb-linkable" data-action="run-dive" data-dive="task:${esc(item.id)}"><span class="rb-what">${esc(item.label)} ${esc(item.title)}`
  + `<span class="rb-why">${esc(heldKind(item))} · ${esc(item.reason)}</span></span><span class="rb-v">${fmtSeconds(item.age_s)}</span></button></li>`;

const operatorItem = item => `<li><span class="rb-what">${esc(item.text)}</span><span class="rb-v">${esc(item.age_text)}</span></li>`;
const recordedOperatorRows = (label, items) => items.length ? items.map(operatorItem).join('') : `<li><span class="rb-what">${label}</span><span class="rb-v">0</span></li>`;
const operatorRows = (label, value) => value?.recorded === true ? recordedOperatorRows(label, value.value) : `<li><span class="rb-what">${label}</span>${notRecorded(value?.reason)}</li>`;

const stuck = verdict => card(2, 'Stuck or blocked', stuckBody(verdict.stuck ?? {}));
const stuckBody = value => value.rows?.length ? `<ul class="rb-rank">${value.rows.map(stuckItem).join('')}</ul>${overflow(value)}` : '<p class="note">Nothing is stuck or blocked.</p>';
const overflow = value => value.more_rows > 0 ? `<p class="rb-more">+${Number(value.more_rows)} more rows, ${Number(value.more_tasks)} tasks</p>` : '';
const stuckDive = row => row.group ? `group:${row.group}` : `task:${row.tasks?.[0]}`;
const stuckKind = row => STUCK_KINDS[row.kind] ?? row.kind;
const stuckItem = row =>
  `<li><button class="rb-linkable" data-action="run-dive" data-dive="${esc(stuckDive(row))}"><span class="rb-what">${unblockerPill(row.unblocker)} ${esc(row.text)}`
  + `<span class="rb-why">${esc(stuckKind(row))} · ${plural(row.tasks?.length ?? 0, 'task')}</span></span><span class="rb-v">${fmtSeconds(row.age_s)}</span></button></li>`;

const progress = part => card(3, 'Progress and time left',
  `${kpis(part.board.tasks ?? [])}${progressFacts(part.board, verdictOf(part))}${timeToLand(part.board.time_to_land ?? {})}`, 'card rb-card rb-span-all');

const countIn = (tasks, states) => tasks.filter(task => states.includes(task.state)).length;
const kpi = tasks => ([label, states]) => `<div class="rb-kpi"><strong>${countIn(tasks, states)}</strong><small>${label}</small></div>`;
const kpis = tasks => `<div class="rb-kpis">${KPIS.map(kpi(tasks)).join('')}</div>`;

const fact = ([term, value]) => `<div><dt>${term}</dt><dd>${value}</dd></div>`;
const progressFacts = (board, verdict) => `<dl class="rb-facts">${[
  ['Done by work time', esc(board.headline?.done_by_work_time?.text ?? '—')],
  ['Worker-hours left (effort, not wall time)', esc(board.headline?.left?.text ?? '—')],
  ['Next milestone', esc(verdict.next_milestone ?? '—')],
  ['Actual against estimate', renderFact(verdict.actual_against_estimate, esc)]
].map(fact).join('')}</dl>`;

const DURATION = /\d+ h \d{2}\b|\d+ [hms]\b/g;
const keepDurations = html => html.replace(DURATION, '<span class="rb-dur">$&</span>');
const durationText = text => keepDurations(esc(text ?? '—'));
const textCell = (fact, text) => renderFact(fact, () => durationText(text));
const isLocalOnly = ttl => ttl.target === 'run_closed';

const ttlRow = (className, label, value) => `<tr${className ? ` class="${className}"` : ''}><td class="rb-wrap">${label}</td><td class="rb-num rb-wrap">${value}</td></tr>`;

const finishTailRows = ttl => ttlRow('', '2. Finish tail', '')
  + ttlRow('rb-sub', 'run gate', textCell(ttl.finish_tail?.run_gate, ttl.text?.run_gate))
  + ttlRow('rb-sub', 'CI', textCell(ttl.finish_tail?.ci, ttl.text?.ci))
  + ttlRow('rb-sub', isLocalOnly(ttl) ? 'close wait' : 'merge wait', textCell(ttl.finish_tail?.merge_wait, ttl.text?.merge_wait));

const timeToLand = ttl =>
  `<table class="rb-table rb-ttl" id="checkin-time-to-land" tabindex="-1" aria-label="Time to land"><thead><tr><th>Time to land</th><th class="rb-num">Range</th></tr></thead><tbody>`
  + ttlRow('', '1. Task work (critical path)', textCell(ttl.task_work, ttl.text?.task_work))
  + finishTailRows(ttl)
  + expectedWaiting(ttl.expected_waiting, ttl.text?.expected_waiting)
  + ttlRow('rb-total', `Total to ${isLocalOnly(ttl) ? 'run closed' : 'PR merged'}`, durationText(ttl.text?.total))
  + '</tbody></table>';

const pastRunsBadge = waiting => waiting.wait_reasons_recorded === false ? ` ${fromPastRuns(waiting.source_label)}` : '';
const waitingLabel = waiting => `3. Expected waiting (${plural(Number(waiting.live_workers), 'live worker')})${pastRunsBadge(waiting)}`;
const expectedWaiting = (value, text) => value?.recorded === true
  ? ttlRow('', waitingLabel(value.value), durationText(text))
  : ttlRow('', '3. Expected waiting', notRecorded(value?.reason));

const whoWorks = part => card(4, 'Who works on what, where', workTable(verdictOf(part).who_works ?? [], part.agents));

const workTable = (rows, agents) => rows.length
  ? `<div class="rb-table-box"><table class="rb-table" aria-label="Running and landing tasks"><thead><tr><th>Task</th><th>Progress</th><th>Pane</th></tr></thead>`
    + `<tbody>${rows.map(workRows(agents)).join('')}</tbody></table></div>`
  : '<p class="note">No task is running or landing.</p>';

const workRows = agents => row => row.members ? fanOutRows(row, agents) : taskRow(row, agents, '');

const noteCell = row => row.note ? `${esc(row.note)} <span class="meta">${fmtSeconds(row.note_age_s)} ago</span>` : '<span class="meta">no progress note yet</span>';
const sharedTip = row => `${plural(row.group_worker_count, 'worker')} at work in the shared worktree G-${row.worktree_group}`;
const sharedWorktree = row => row.worktree_group
  ? `<span class="rb-pill" data-tip="${esc(sharedTip(row))}" tabindex="0">G-${esc(row.worktree_group)} · ${plural(row.group_worker_count, 'worker')}</span> ` : '';
const taskRow = (row, agents, prefix) =>
  `<tr${prefix}><td class="rb-wrap">${diveButton(`task:${row.id}`, `${row.label} ${row.title}`)}<span class="rb-why">${esc(row.role)}</span></td>`
  + `<td class="rb-wrap">${noteCell(row)}<span class="rb-why">${sharedWorktree(row)}${breakablePath(row.worktree)}</span></td>`
  + `<td><div class="rb-actions">${jumpButton(row.record_id, agents)}${copyButton(`horch ledger show ${row.label}`)}</div></td></tr>`;

const isOpen = group => openGroups.has(group);
const disclosure = group => isOpen(group) ? '▾' : '▸';
const memberPrefix = group => ` class="rb-member" data-member-of="${esc(group)}"${isOpen(group) ? '' : ' hidden'}`;
const fanOutRows = (row, agents) =>
  `<tr class="rb-group"><td><button class="rb-link" data-action="run-fanout" data-group="${esc(row.id)}" aria-expanded="${isOpen(row.id)}"><span aria-hidden="true">${disclosure(row.id)}</span> ${esc(row.id)} · ${plural(row.members.length, 'task')}</button></td>`
  + `<td class="rb-wrap" colspan="2">${diveButton(`group:${row.id}`, row.title)}<span class="rb-why">${esc(row.role)}</span></td></tr>`
  + row.members.map(member => taskRow(member, agents, memberPrefix(row.id))).join('');

function focusTarget(element, ctx) {
  const target = element.ownerDocument.getElementById(element.dataset.target);
  if (!target) return ctx.setRuns({ board: 'verdict' }, { push: true });
  target.scrollIntoView({ block: 'start', behavior: 'smooth' });
  target.focus({ preventScroll: true });
}

const applyAsOf = (ctx, iso) => ctx.setRuns({ as_of: iso });

function scrubAsOf(element, ctx) {
  const iso = isoOf(Number(element.value));
  element.parentElement.querySelector('output').textContent = utcLabel(iso);
  clearTimeout(scrub.timer);
  scrub.timer = setTimeout(applyAsOf, SCRUB_MS, ctx, iso);
}

const flipGroup = group => isOpen(group) ? openGroups.delete(group) : openGroups.add(group);
const showRow = isShown => row => { row.hidden = !isShown; };

function toggleFanOut(element) {
  const group = element.dataset.group;
  flipGroup(group);
  element.setAttribute('aria-expanded', String(isOpen(group)));
  element.firstElementChild.textContent = disclosure(group);
  membersOf(element, group).forEach(showRow(isOpen(group)));
}

const isMemberOf = group => row => row.dataset.memberOf === group;
const membersOf = (element, group) => [...element.closest('tbody').querySelectorAll('tr.rb-member')].filter(isMemberOf(group));

const actions = {
  'run-focus': focusTarget,
  'run-asof': scrubAsOf,
  'run-live': (element, ctx) => ctx.setRuns({ as_of: '' }),
  'run-fanout': toggleFanOut
};

export default { banner, render, actions };
