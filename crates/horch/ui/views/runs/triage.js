import { esc, fmtHours, renderFact, notRecorded, unblockerPill, diveButton } from './format.js';
import lanes, { swatch } from './lanes.js';

const HOUR = 3600;
const BAR_WIDTH = 1000;
const BAR_HEIGHT = 26;
const PROBLEM_LIMIT = 5;
const STATES = [
  ['working', 'working', 'rb-fill-work'],
  ['waiting_on_operator', 'waiting on the operator', 'rb-fill-operator'],
  ['waiting_on_orchestrator', 'waiting on the orchestrator', 'rb-fill-orchestrator'],
  ['waiting_on_capacity', 'waiting on capacity', 'rb-fill-capacity'],
  ['waiting_on_dependency', 'waiting on a dependency', 'rb-fill-dep'],
  ['finished_but_not_closed', 'finished but not closed', 'rb-fill-done'],
  ['cause_not_recorded', 'cause not recorded yet', 'rb-fill-unrec rb-unrecorded']
];

export function render(part, ctx) {
  const verdict = part.board.verdicts?.triage ?? {};
  return `<div class="rb-grid rb-grid-2">${hoursCard(verdict.hours_by_state)}${problemsCard(verdict.problems ?? [])}`
    + `${wellCard(verdict.went_well ?? {})}${endedCard(verdict.how_tasks_ended ?? NO_ENDED, part.board.tasks ?? [])}</div>${lanes.render(part, ctx)}`;
}

const card = (id, title, aside, body, wide = false) =>
  `<section class="card rb-card${wide ? ' rb-span-all' : ''}" id="${id}"><h2>${title}${aside ? ` <span class="rb-n">${aside}</span>` : ''}</h2>${body}</section>`;

const asFact = value => typeof value === 'number' ? { recorded: true, value } : value;
const stateRows = hours => STATES.map(([key, label, fill]) => ({ label, fill, fact: asFact(hours[key]) }));
const recordedSeconds = row => row.fact?.recorded === true ? row.fact.value : 0;
const totalOf = rows => rows.reduce((sum, row) => sum + recordedSeconds(row), 0);

const barSegment = (scale, offsets) => (row, index) =>
  `<rect class="${row.fill}" x="${(offsets[index] * scale).toFixed(2)}" y="0" width="${(recordedSeconds(row) * scale).toFixed(2)}" height="${BAR_HEIGHT}" data-tip="${esc(`${row.label}: ${fmtHours(recordedSeconds(row))}`)}"></rect>`;
const offsetsOf = rows => rows.map((row, index) => totalOf(rows.slice(0, index)));
const hasHours = row => recordedSeconds(row) > 0;

function stateBar(rows, total) {
  const shown = rows.filter(hasHours);
  const segments = shown.map(barSegment(BAR_WIDTH / total, offsetsOf(shown))).join('');
  return `<svg class="rb-svg" viewBox="0 0 ${BAR_WIDTH} ${BAR_HEIGHT}" preserveAspectRatio="none" role="img" aria-label="Hours by state">${segments}</svg>`;
}

const legendItem = row => `<span>${swatch(row.fill)}${esc(row.label)} ${renderFact(row.fact, seconds => `<b>${fmtHours(seconds)}</b>`)}</span>`;
const legend = rows => `<div class="rb-legend">${rows.map(legendItem).join('')}</div>`;

const hoursSay = rows => `<p class="rb-say"><strong>${fmtHours(recordedSeconds(rows[0]))}</strong> of ${fmtHours(totalOf(rows))} had a worker. `
  + `<strong>${fmtHours(recordedSeconds(rows.at(-1)))}</strong> waited with no recorded cause.</p>`;
const hoursBody = rows => totalOf(rows) > 0 ? `${hoursSay(rows)}${stateBar(rows, totalOf(rows))}${legend(rows)}` : legend(rows);

const HOURS_TITLE = '1 · Hours by state';
const unrecordedHours = hours => card('rb-triage-hours', HOURS_TITLE, '', `<p>${notRecorded(hours?.reason)}</p>`, true);
const recordedHours = rows => card('rb-triage-hours', HOURS_TITLE, `${fmtHours(totalOf(rows))} elapsed`, hoursBody(rows), true);
const hoursCard = hours => hours?.recorded === true ? recordedHours(stateRows(hours.value)) : unrecordedHours(hours);

const amount = problem => `${(problem.duration_s / HOUR).toFixed(1)} ${esc(problem.unit)}`;
const preventers = problem => `<span class="rb-why">Preventable by ${(problem.preventable_by ?? []).map(unblockerPill).join(' ')}</span>`;
const problemText = problem =>
  `<span class="rb-what">${esc(problem.title)}<span class="rb-why">${esc(problem.evidence)}</span>${preventers(problem)}</span>`
  + `<span class="rb-v">${amount(problem)}</span>`;
const linked = (target, inner) => `<button class="rb-linkable" data-action="run-dive" data-dive="${esc(target)}">${inner}</button>`;
const rankRow = (inner, target) => `<li>${target ? linked(target, inner) : inner}</li>`;
const problemRow = problem => rankRow(problemText(problem), problem.target);
const NO_PROBLEMS = '<p class="note">No problem cost time in this run.</p>';
const problemList = problems => problems.length ? `<ol class="rb-rank">${problems.slice(0, PROBLEM_LIMIT).map(problemRow).join('')}</ol>` : NO_PROBLEMS;
const problemsCard = problems => card('rb-triage-problems', '2 · The 5 costliest problems', '', problemList(problems));

const share = (count, done) => done > 0 ? `${Math.round((100 * count) / done)}%` : '';
const countRow = (count, done, text) =>
  rankRow(`<span class="rb-what"><strong>${count} of ${done}</strong> ${text}</span><span class="rb-v">${share(count, done)}</span>`);
const widest = waves => waves.widest ? `<span class="rb-why">every task of the wave claimed before the first one finished; the widest: wave ${esc(waves.widest.wave)}, ${esc(waves.widest.tasks)} tasks</span>` : '';
const wavesRow = (waves = { full: 0, total: 0 }) =>
  rankRow(`<span class="rb-what"><strong>${esc(waves.full)} of ${esc(waves.total)}</strong> waves ran fully in parallel${widest(waves)}</span><span class="rb-v"></span>`);
const fanoutText = group =>
  `<span class="rb-what">Best fan-out: ${esc(group.id)} ×${esc(group.members)} "${esc(group.title_pattern)} …"<span class="rb-why">${esc(group.persona)} · every task done, 1 attempt, no failed step</span></span><span class="rb-v"></span>`;
const fanoutRow = group => group ? rankRow(fanoutText(group), `group:${group.id}`) : '';
const estimateRow = (fact, done) =>
  rankRow(`<span class="rb-what">Tasks on or under estimate</span><span class="rb-v">${renderFact(fact, count => `${esc(count)} of ${done}`)}</span>`);

function wellCard(well) {
  const done = well.done ?? 0;
  const rows = countRow(well.one_attempt ?? 0, done, 'done tasks finished in 1 attempt')
    + countRow(well.no_failed_step ?? 0, done, 'had no failed finish step')
    + wavesRow(well.parallel_waves) + fanoutRow(well.best_clean_fanout) + estimateRow(well.on_or_under_estimate, done);
  return card('rb-triage-well', '3 · What went well', '', `<ul class="rb-rank">${rows}</ul>`);
}

const CHECK_MARKS = new Map([[true, '<span class="rb-ok">yes</span>'], [false, '<span class="rb-bad">no</span>']]);
const checkMark = value => CHECK_MARKS.get(value) ?? '<span class="meta">no check</span>';
const flagged = (text, flag, highlight) => text ? `<span class="rb-why"><strong${highlight} data-flag="${flag}">${esc(text)}</strong></span>` : '';
const NO_ENDED = { total: 0, not_done: 0, gotcha: 0, check_first_pass: 0, checked: 0, rows: [] };
const previewEntry = task => [`T-${task.seq}`, task.summary_preview ?? ''];
const previewsOf = tasks => new Map(tasks.map(previewEntry));
const endedRow = previews => row =>
  `<tr><td>${diveButton(`task:${row.task}`, row.task)}</td><td class="rb-wrap">${esc(previews.get(row.task) ?? '')}`
  + `${flagged(row.not_done, 'not-done', ' class="rb-bad"')}${flagged(row.gotcha, 'gotcha', '')}</td><td>${checkMark(row.check_first_pass)}</td></tr>`;
const ENDED_COLUMNS = '<colgroup><col width="64"><col><col width="80"></colgroup>';
const ENDED_HEAD = '<thead><tr><th>task</th><th>DONE summary</th><th>1st check</th></tr></thead>';
const endedTable = (rows, previews) =>
  `<div class="rb-table-box"><table class="rb-table">${ENDED_COLUMNS}${ENDED_HEAD}<tbody>${rows.map(endedRow(previews)).join('')}</tbody></table></div>`;

const endedSay = ended =>
  `<p class="rb-say"><strong>${ended.total}</strong> DONE summaries · <strong>${ended.not_done}</strong> name something not done · `
  + `<strong>${ended.gotcha}</strong> name a gotcha · check passed on round 1 in <strong>${ended.check_first_pass} of ${ended.checked}</strong>.</p>`;
const hiddenRows = ended => ended.total - ended.rows.length;
const moreNote = ended => hiddenRows(ended) > 0 ? `<p class="note">+${hiddenRows(ended)} more tasks. Open a task for its DONE summary.</p>` : '';
const NO_ENDINGS = '<p class="note">No task has a DONE summary yet.</p>';
const endedBody = (ended, tasks) => ended.rows.length ? `${endedSay(ended)}${endedTable(ended.rows, previewsOf(tasks))}${moreNote(ended)}` : NO_ENDINGS;
const endedCard = (ended, tasks) => card('rb-triage-ended', '4 · How tasks ended', '', endedBody(ended, tasks), true);

export default { render, actions: {} };
