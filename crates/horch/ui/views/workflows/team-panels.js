import { esc } from '../../format.js';
import { numbered, sentence } from './cards.js';
import { LIMITS } from './graph.js';
import {
  choiceSection, factOf, instructionsField, linkSections, nodeDelete, noteLine, panelHead, placeData, problemsAndHints, requiredText, skillSection, teammateField
} from './panel-parts.js';
import { isOwn } from './runs-on.js';
import { rolesOf, teamLines, wayIcon } from './team-cards.js';
import { MOST_MEMBERS, WAYS, countText, high, workersText } from './team.js';
import { workerOf } from './workers.js';

const REPORTS_ONLY = 'Reports only. Nobody plans this team, so no member changes a file of the project.';
const isPlanned = team => team.planner.by !== 'nobody';
const isFull = team => high(team) >= MOST_MEMBERS;

const stepButton = (place, by, text, label, isOff) =>
  `<button type="button" id="wf-count-${place.role}-${by > 0 ? 'more' : 'less'}" data-wf="count" ${placeData(place)} data-by="${by}" aria-label="${label}"${isOff ? ' aria-disabled="true"' : ''}>${text}</button>`;
const stepper = (place, team, member) =>
  `<span class="wf-stepper" role="group" aria-label="Number of ${esc(member.teammate || 'members')}">${stepButton(place, -1, '−', '1 fewer', member.count <= 1)}<output aria-live="polite">${countText(member)}</output>${stepButton(place, 1, '+', '1 more', isFull(team))}</span>`;
const numberField = (view, place, team, member) => view.isEditable ? stepper(place, team, member) : '';
const roleButton = (node, { role, text }) => `<button class="text-button" id="wf-role-${role}" data-wf="edit-role" data-id="${esc(node.id)}" data-role="${role}">${esc(text)}</button>`;
const memberRow = (view, node, roles) => (member, index) =>
  `<li>${roleButton(node, roles[index])}${numberField(view, { of: node.id, role: index }, node.team, member)}</li>`;
const addButton = (node, team) => isFull(team) ? noteLine(`${MOST_MEMBERS} members is the most.`)
  : `<button data-wf="add-member" id="wf-add-member" data-id="${esc(node.id)}">Add a kind of member</button>`;
const membersSection = (view, node) =>
  `<section class="wf-choice"><h3>Members</h3><ul class="flow-list wf-members">${node.team.members.map(memberRow(view, node, rolesOf(view, node))).join('')}</ul>${view.isEditable ? addButton(node, node.team) : ''}</section>`;

const radioInput = (node, { name, value, isOn }) =>
  `<input type="radio" id="wf-${name}-${value}" name="wf-${name}" value="${value}" data-field="${name}" data-of="${esc(node.id)}"${isOn ? ' checked' : ''}>`;
const radio = (node, choice) =>
  `<label class="wf-radio" for="wf-${choice.name}-${choice.value}">${radioInput(node, choice)}<span>${choice.title}</span>${choice.icon ?? ''}<small>${choice.text}</small></label>`;
const wayRadio = node => ([value, { title, text }]) => radio(node, { name: 'way', value, title, text, isOn: node.team.way === value, icon: wayIcon(value) });
const radios = (title, markup) => `<section class="wf-choice" role="radiogroup" aria-label="${title}"><h3>${title}</h3>${markup}</section>`;
const waySection = node => radios('How they work', Object.entries(WAYS).map(wayRadio(node)).join(''));

const option = (value, text, isOn) => `<option value="${value}"${isOn ? ' selected' : ''}>${text}</option>`;
const PLANNERS = [['orchestrator', 'The orchestrator'], ['lead', 'A lead'], ['nobody', 'Nobody']];
const plannerOption = ({ by }) => ([value, text]) => option(value, text, value === by);
const planText = ({ id, team: { planner } }) =>
  `<label for="wf-plan-text">Instructions for the plan<span id="wf-plan-text-rule">Optional. The orchestrator reads it.</span><textarea id="wf-plan-text" data-field="plan-text" data-of="${esc(id)}" rows="3" maxlength="${LIMITS.prompt}" aria-describedby="wf-plan-text-rule">${esc(planner.prompt)}</textarea></label>`;
const roleNow = (view, node, role) => rolesOf(view, node).find(entry => entry.role === role);
const PLAN_PARTS = {
  orchestrator: (view, node) => planText(node),
  lead: (view, node) => roleButton(node, roleNow(view, node, 'planner')) + noteLine('The lead is 1 more worker. It reads the report of the step before.'),
  nobody: () => noteLine(REPORTS_ONLY)
};
const planSection = (view, node) => `<section class="wf-choice"><label for="wf-planner">Who plans<select id="wf-planner" data-field="planner" data-of="${esc(node.id)}">${PLANNERS.map(plannerOption(node.team.planner)).join('')}</select></label>${PLAN_PARTS[node.team.planner.by](view, node)}</section>`;

const ENDS = [
  { value: 'all', title: 'All reports go on', text: 'The next step reads each report.' }, { value: 'one', title: '1 teammate combines them', text: 'The next step reads 1 report.' }
];
const endRadio = node => end => radio(node, { ...end, name: 'end', isOn: (end.value === 'one') === Boolean(node.team.combine) });
const combineButton = (view, node) => node.team.combine ? roleButton(node, roleNow(view, node, 'combine')) : '';
const endSection = (view, node) => radios('At the end', ENDS.map(endRadio(node)).join('') + combineButton(view, node));

const enoughNumbers = team => [...new Set([team.at_least ?? 0, ...Array.from({ length: Math.max(0, high(team) - 1) }, (_, index) => high(team) - 1 - index)])].filter(Boolean);
const enoughOption = ({ at_least }) => number => option(number, `Go on with at least ${number}`, number === at_least);
const failSection = ({ id, team }) =>
  `<label for="wf-at-least">If a member fails<select id="wf-at-least" data-field="at-least" data-of="${esc(id)}">${option(0, 'Wait for all', !team.at_least)}${enoughNumbers(team).map(enoughOption(team)).join('')}</select></label>`;

const goalField = ({ id, team }) => requiredText({ of: id, field: 'goal', label: 'Goal', rule: 'Required. Each member reads it.', value: team.goal, rows: 4 });
const editParts = (view, node) => `${goalField(node)}${membersSection(view, node)}${waySection(node)}${planSection(view, node)}${endSection(view, node)}${failSection(node)}`;
const readParts = (view, node) => `${teamLines(view, node).map(sentence).map(noteLine).join('')}${factOf('Instructions for the plan', node.team.planner.prompt)}
<section class="wf-choice"><h3>Who works</h3>${rolesOf(view, node).map(role => roleButton(node, role)).join('')}</section>`;
const wholeTeam = (view, node) => `${panelHead('Team')}${noteLine(workersText(node.team))}${problemsAndHints(view, node)}
${view.isEditable ? editParts(view, node) : readParts(view, node)}${linkSections(view, node)}${nodeDelete(view, node)}`;

const back = node => `<button class="text-button" id="wf-back" data-wf="back-to-team" data-id="${esc(node.id)}">← Back to the team</button>`;
const countFrom = first => (_, index) => first + index;
const mostOptions = (team, member) => {
  const most = Math.max(member.up_to ?? 0, MOST_MEMBERS - high(team) + (member.up_to ?? member.count));
  return Array.from({ length: most - member.count }, countFrom(member.count + 1));
};
const mostField = (place, team, member) => member.up_to
  ? `<label for="wf-up-to">At most<select id="wf-up-to" data-field="up-to" ${placeData(place)}>${mostOptions(team, member).map(number => option(number, number, number === member.up_to)).join('')}</select></label>` : '';
const rangeField = (place, team, member) => isPlanned(team) || member.up_to
  ? `<label class="wf-check"><input type="checkbox" id="wf-range" data-field="range" ${placeData(place)}${member.up_to ? ' checked' : ''}>Let the planner choose more</label>${mostField(place, team, member)}`
  : noteLine('Nobody plans this team, so the number is fixed.');
const numberSection = (view, place, team, member) => `<section class="wf-choice"><h3>Number</h3>${view.isEditable ? stepper(place, team, member) + rangeField(place, team, member) : noteLine(countText(member))}</section>`;

const takeover = fallback => fallback ? `When this model is not available, ${fallback} takes over.` : 'When this model is not available, no teammate takes over.';
function takeoverLine(view, worker) {
  const choices = view.choices.get(worker.teammate);
  return isOwn(worker.runs_on) && choices && !choices.error ? noteLine(takeover(choices.fallback)) : '';
}
const dropButton = (view, place) => view.isEditable ? `<button data-wf="drop-member" id="wf-drop-member" ${placeData(place)}>Remove from the team</button>` : '';
const memberParts = (view, place, node, member) =>
  `${numberSection(view, place, node.team, member)}${teammateField(view, place, member)}${choiceSection(view, place, member, false)}${takeoverLine(view, member)}${skillSection(view, place, member)}${dropButton(view, place)}`;
const instructions = (view, place, worker) => view.isEditable ? instructionsField(place, worker, { rule: 'Optional.' }) : factOf('Instructions', worker.instructions);
const otherParts = (view, place, node, worker) => `${teammateField(view, place, worker)}${choiceSection(view, place, worker)}${skillSection(view, place, worker)}${instructions(view, place, worker)}`;

const ROLES = { planner: { title: 'Lead', parts: otherParts }, combine: { title: 'Combines the reports', parts: otherParts } };
const rolePlace = (node, role, title) => ({ of: node.id, role, name: `${title} of ${numbered(node)}` });
function rolePanel(view, node, role, worker) {
  const { title, parts } = ROLES[role] ?? { title: worker.teammate || 'Member', parts: memberParts };
  return `${panelHead(esc(title), back(node))}${problemsAndHints(view, node)}${parts(view, rolePlace(node, role, title), node, worker)}`;
}

export function teamPanel(view, node) {
  const { role } = view.selection;
  const worker = role && workerOf(node, role);
  return worker ? rolePanel(view, node, role, worker) : wholeTeam(view, node);
}
