import { esc } from '../../format.js';
import { runHref } from '../../state.js';

export { esc };

const DASH = '—';
const MINUTE = 60;
const HOUR = 60 * MINUTE;
const UNBLOCKERS = new Set(['operator', 'orchestrator', 'capacity', 'dependency', 'capacity or orchestrator']);

const twoDigits = value => String(value).padStart(2, '0');
const hoursText = (hours, minutes) => minutes ? `${hours} h ${twoDigits(minutes)}` : `${hours} h`;
const minutesText = minutes => minutes < MINUTE ? `${minutes} m` : hoursText(Math.floor(minutes / MINUTE), minutes % MINUTE);
const secondsText = seconds => seconds < MINUTE ? `${Math.floor(seconds)} s` : minutesText(Math.floor(seconds / MINUTE));
const finite = write => value => Number.isFinite(value) && value >= 0 ? write(value) : DASH;

export const fmtSeconds = finite(secondsText);
export const fmtHours = finite(seconds => `${(seconds / HOUR).toFixed(1)} h`);
export const fmtWorkerHours = finite(seconds => `${(seconds / HOUR).toFixed(1)} worker-h`);

export const notRecorded = reason => `<span class="rb-nr" data-tip="${esc(reason || 'not recorded yet')}" tabindex="0">not recorded yet</span>`;
export const renderFact = (fact, show) => fact?.recorded === true ? show(fact.value) : notRecorded(fact?.reason);

export const fromPastRuns = (label = 'from past runs') => `<span class="rb-pill rb-pill-past" data-tip="From past runs: not every past run has recorded wait reasons" tabindex="0">${esc(label)}</span>`;
export const notEstimated = () => '<span class="rb-pill rb-pill-dim">not estimated</span>';
const unblockerClass = who => UNBLOCKERS.has(who) ? `rb-who-${who.replaceAll(' ', '-')}` : 'rb-who-unknown';
export const unblockerPill = who => `<span class="rb-who ${unblockerClass(who)}">${esc(who)}</span>`;

const pathSegment = part => `<span class="rb-seg">${part}</span>`;
export const breakablePath = path => esc(path).replaceAll('/', '/\n').split('\n').map(pathSegment).join('<wbr>');

const SHOWN_PATHS = 3;
const openPathLists = new Set();
const joinedPaths = paths => paths.map(breakablePath).join(', ');
const morePaths = (key, paths) =>
  `<details class="rb-paths"${openPathLists.has(key) ? ' open' : ''}><summary id="rb-paths-${esc(key)}" data-action="run-paths" data-key="${esc(key)}">+${paths.length} more</summary>${joinedPaths(paths)}</details>`;
export const pathList = (key, paths) =>
  `${joinedPaths(paths.slice(0, SHOWN_PATHS))}${paths.length > SHOWN_PATHS ? morePaths(key, paths.slice(SHOWN_PATHS)) : ''}`;
const rememberPathList = element => element.closest('details').open ? openPathLists.delete(element.dataset.key) : openPathLists.add(element.dataset.key);

const grouped = value => Math.abs(value).toLocaleString('en-US');
const counted = (value, noun) => `${grouped(value)} ${noun}${value === 1 ? '' : 's'}`;
const signed = value => `${value < 0 ? '−' : '+'}${grouped(value)}`;
const chainText = (length, where) => length > 1 ? [`longest chain ${where}: ${counted(length, 'task')}`] : [];
const mapNumbers = god => [
  `${counted(god.current_owners, 'task')} own${god.current_owners === 1 ? 's' : ''} it`,
  ...chainText(god.chain_len, 'through it'), ...chainText(god.sole_chain_len, 'on it alone')
].join(' · ');
const mapText = god => god.current_owners > 0 ? mapNumbers(god) : 'not counted in the project scope';
const ledgerText = ({ ledger }) =>
  `${counted(ledger.past_owners, 'task')} in ${ledger.past_runs} of the last ${counted(ledger.window_runs, 'run')} · ${counted(ledger.past_waits, 'wait')} · ${counted(ledger.past_conflicts, 'landing conflict')}`;
const presentSize = git => git.exists_at_head && Number.isFinite(git.current_lines) ? `${counted(git.current_lines, 'line')} now` : 'not in the project now';
const gitNumbers = ({ git }) =>
  `${grouped(git.git_task_branches)} task ${git.git_task_branches === 1 ? 'branch' : 'branches'} in ${counted(git.git_runs, 'run')} · ${signed(git.lines_added)} −${grouped(git.lines_deleted)} lines, net ${signed(git.git_net_growth_lines)} · ${presentSize(git)}`;
const GIT_TEXTS = {
  available: gitNumbers,
  partial: god => `${gitNumbers(god)} · part of the history is missing`,
  not_a_git_repo: () => 'no git history to read',
  all_commits_missing: () => 'the commits of these runs are not in the repository'
};
const gitText = god => GIT_TEXTS[god.git_source.status](god);
const GOD_FILE_SOURCES = [['This map', mapText], ['Past runs', ledgerText], ['Git history', gitText]];
const godFileSource = god => ([label, text]) => `<div><dt>${label}</dt><dd>${esc(text(god))}</dd></div>`;
export const godFileEvidence = god =>
  `<p class="rb-why">Evidence for your judgement</p><dl class="rb-evidence">${GOD_FILE_SOURCES.map(godFileSource(god)).join('')}</dl>`;

export const diveHref =(run, mode, dive) => runHref({ run, mode, dive });
export const diveButton = (entry, label) =>
  `<button class="rb-link" data-action="run-dive" data-dive="${esc(entry)}">${esc(label)}</button>`;

export const copyButton = command =>
  `<button class="rb-small" data-action="run-copy" data-copy="${esc(command)}" aria-label="Copy ${esc(command)}">Copy</button>`;

const agentOf = (agents, recordId) => (agents ?? []).find(row => row.record_id === recordId);
const unreachableTip = agent => agent?.pane_id ? `Pane ${agent.pane_id} is not open in the Herdr session of the collector` : 'No live pane for this worker';
const noJump = agent => `<span class="meta" data-tip="${esc(unreachableTip(agent))}" tabindex="0">${esc(agent?.pane_id ?? DASH)}</span>`;
const jumpTo = agent =>
  `<button class="jump rb-small" data-action="run-jump" data-record="${esc(agent.record_id)}" aria-label="Jump to pane ${esc(agent.pane_id)} in Herdr">Jump ${esc(agent.pane_id)}</button>`;
const isReachable = agent => Boolean(agent?.reachable && agent.pane_id);
export const jumpButton = (recordId, agents) => isReachable(agentOf(agents, recordId)) ? jumpTo(agentOf(agents, recordId)) : noJump(agentOf(agents, recordId));

const jumped = (ctx, answer) => ctx.toast(`Herdr focused pane ${answer.pane_id}. Switch to your terminal window.`);
const jumpFailed = (ctx, error) => ctx.toast(`Jump failed: ${error.message}`);
const jump = (element, ctx) => ctx.api.focus({ record_id: element.dataset.record }).then(jumped.bind(null, ctx), jumpFailed.bind(null, ctx));

const copied = (ctx, text) => () => ctx.toast(`Copied: ${text}`);
const copyFailed = ctx => error => ctx.toast(`Copy failed: ${error.message}`);
const copy = (element, ctx) => ctx.copy(element.dataset.copy).then(copied(ctx, element.dataset.copy), copyFailed(ctx));

export const formatActions = { 'run-jump': jump, 'run-copy': copy, 'run-paths': rememberPathList };
