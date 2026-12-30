import { esc } from '../../format.js';
import { numbered, textOr } from './cards.js';
import { skillsOf } from './kinds.js';
import { skillColor } from './parts.js';
import { effective, isOwn, modelText } from './runs-on.js';
import { runsText } from './runs-panel.js';
import { WAYS, countText, crewOf, openColumns, openSize, planText, reportText, sizeText } from './team.js';

const WAY_ICONS = {
  split: '<path d="M2 12h6M8 12c4 0 3-7 8-7h5M8 12h13M8 12c4 0 3 7 8 7h5"/>',
  same: '<path d="M3 5h14M3 12h14M3 19h14"/><g class="cv-solid"><circle cx="20" cy="5" r="1.6"/><circle cx="20" cy="12" r="1.6"/><circle cx="20" cy="19" r="1.6"/></g>',
  together: '<path d="M12 5 4.5 18h15z"/><g class="cv-solid"><circle cx="12" cy="5" r="2.6"/><circle cx="4.5" cy="18" r="2.6"/><circle cx="19.5" cy="18" r="2.6"/></g>'
};
export const wayIcon = way => `<svg class="wf-way-icon" viewBox="0 0 24 24" aria-hidden="true">${WAY_ICONS[WAYS[way].icon]}</svg>`;

const colorOf = (view, worker) => skillColor(view.parts, skillsOf(worker)[0]);
const withSkills = worker => skillsOf(worker).length ? ` with ${skillsOf(worker).join(', ')}` : '';
const onModel = (view, worker) => isOwn(worker.runs_on) ? `, runs on ${runsText(view, worker)}` : '';
const workerText = (view, worker) => `${worker.teammate || 'no teammate'}${withSkills(worker)}${onModel(view, worker)}`;
const memberRole = view => (member, index) => ({ role: String(index), text: `${countText(member)} × ${workerText(view, member)}` });
const leadRole = (view, { planner }) => planner.by === 'lead' ? [{ role: 'planner', text: `Lead: ${workerText(view, planner)}` }] : [];
const combineRole = (view, { combine }) => combine ? [{ role: 'combine', text: `${workerText(view, combine)} combines the reports` }] : [];
export const rolesOf = (view, { team }) => [...team.members.map(memberRole(view)), ...leadRole(view, team), ...combineRole(view, team)];

const endText = team => team.combine ? [] : ['all reports go on'];
const failText = ({ at_least }) => [at_least ? `when a member fails, the team goes on with at least ${at_least}` : 'when a member fails, the team waits'];
export const teamLines = (view, { team }) => [
  team.goal.trim() ? `goal: ${team.goal.trim()}` : 'no goal yet', sizeText(team), WAYS[team.way].does, planText(team), ...endText(team), ...failText(team)
];
const roleText = ({ text }) => text;
export const teamWords = (view, node) => [...teamLines(view, node), ...rolesOf(view, node).map(roleText)];
export const teamPorts = (graph, { team }) => ['After', reportText(team)];

const modelNow = (view, { teammate, runs_on }) => modelText(effective(view.choices.get(teammate), runs_on));
const kindModel = (view, member) => isOwn(member.runs_on) ? `<i title="${esc(runsText(view, member))}">${esc(modelNow(view, member))}</i>` : '';
const kindRow = view => member =>
  `<li class="${colorOf(view, member)}"><b>${countText(member)} ×</b><span title="${esc(workerText(view, member))}">${esc(member.teammate || 'No teammate')}</span>${kindModel(view, member)}</li>`;
const goal = team => textOr(team.goal, 'No goal yet');
const wayRow = team => `<div class="wf-way">${wayIcon(team.way)}<b>${WAYS[team.way].does}</b><span>${esc(planText(team))}</span></div>`;
const closedFoot = (view, { team }) =>
  `${goal(team)}<ul class="wf-kinds">${team.members.map(kindRow(view)).join('') || '<li><span class="cv-empty">No members yet</span></li>'}</ul>${wayRow(team)}`;

const miniClass = ({ color = 'cv-color-team', isMaybe, isWide }) => `wf-mini ${color}${isMaybe ? ' is-maybe' : ''}${isWide ? ' is-wide' : ''}`;
const miniLines = ({ worker, second, third }) => `<strong>${esc(worker.teammate || 'No teammate')}</strong><span>${esc(second)}</span>${third ? `<span>${esc(third)}</span>` : ''}`;
const mini = (node, role, look) =>
  `<button type="button" class="${miniClass(look)}" id="wf-mini-${esc(node.id)}-${look.id ?? role}" data-wf="role" data-id="${esc(node.id)}" data-role="${role}" aria-label="${esc(look.label)}">${miniLines(look)}</button>`;
const crewCard = (view, node) => ({ member, role, index, isMaybe }, place) => mini(node, role, {
  id: `${role}-${index}`, worker: member, second: skillsOf(member).join(', ') || 'No skill', color: colorOf(view, member), isMaybe,
  third: isMaybe ? 'If the planner wants it' : runsText(view, member),
  label: `Member ${place + 1}: ${workerText(view, member)}${isMaybe ? ', only if the planner wants it' : ''}`
});
const plain = text => `<p class="wf-plain">${esc(text)}</p>`;
const PLANNER_ROWS = {
  orchestrator: () => plain('The orchestrator'), nobody: () => plain('Nobody'),
  lead: node => mini(node, 'planner', { worker: node.team.planner, second: 'The lead, 1 more worker', isWide: true, label: `Lead: ${node.team.planner.teammate || 'no teammate'}` })
};
const planRow = node => PLANNER_ROWS[node.team.planner.by](node);
const endRow = node => node.team.combine
  ? mini(node, 'combine', { worker: node.team.combine, second: 'Combines, 1 more worker', isWide: true, label: `Combines the reports: ${node.team.combine.teammate || 'no teammate'}` })
  : plain(`All ${reportText(node.team)} go on`);
const SHARED = '<p class="wf-shared">Shared notes. All members read and write them.</p>';
function openFoot(view, node) {
  const crew = crewOf(node.team).map(crewCard(view, node)).join('') || plain('No members yet');
  return `${goal(node.team)}<div class="wf-zones wf-columns-${openColumns(node.team)}"><b>Plan</b><div>${planRow(node)}</div><b>Work</b><div><div class="wf-crew">${crew}</div>${node.team.way === 'together' ? SHARED : ''}</div><b>End</b><div>${endRow(node)}</div></div>`;
}

const openButton = (node, isOpen) =>
  `<button type="button" class="wf-open" id="wf-open-team-${esc(node.id)}" data-wf="open-team" data-id="${esc(node.id)}" aria-expanded="${isOpen}" aria-label="${isOpen ? 'Close' : 'Open'} ${esc(numbered(node))}"><svg viewBox="0 0 16 16" aria-hidden="true"><path d="m3 6 5 5 5-5"/></svg></button>`;
export function teamLook(view, node) {
  const isOpen = view.openTeams.has(node.id);
  return {
    icon: 'team', note: sizeText(node.team), tool: openButton(node, isOpen), ...isOpen ? { open: openSize(node.team) } : {},
    foot: isOpen ? openFoot(view, node) : closedFoot(view, node)
  };
}
