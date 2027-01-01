import { emptyState, esc } from '../../format.js';
import { sourcesOf, targetsOf } from '../../canvas/layout.js';
import { chooseFirst, numbered, options, sentence } from './cards.js';
import { LIMITS, nodeOf, refusalOf } from './graph.js';
import { isStep, skillsOf } from './kinds.js';
import { linkedTeammates, otherTeammates, skillOf } from './parts.js';
import { choiceFacts, choicePanel } from './runs-panel.js';

export const panelHead = (text, before = '') => `<div>${before}<div class="wf-panel-head"><h2 tabindex="-1" id="wf-panel-title">${text}</h2><button class="text-button" data-wf="close" id="wf-close" aria-label="Close the details">Close</button></div></div>`;
export const factOf = (name, text) => `<section><h3>${name}</h3><p class="wf-fact">${esc(text || 'None')}</p></section>`;
export const noteLine = text => `<p class="note">${esc(text)}</p>`;
export const selectButton = (place, node) => `<button class="text-button" id="wf-${place}-${esc(node.id)}" data-wf="select" data-id="${esc(node.id)}">${esc(numbered(node))}</button>`;

export const requiredText = ({ of, field, label, rule, value, rows }) =>
  `<label for="wf-${field}">${label}<span id="wf-${field}-rule">${rule}</span><textarea id="wf-${field}" data-field="${field}" data-of="${esc(of)}" rows="${rows}" maxlength="${LIMITS.prompt}" aria-required="true" aria-describedby="wf-${field}-rule">${esc(value)}</textarea></label>`;

const entryTexts = (entries, node, className) => entries.filter(entry => entry.node === node.id).map(entry => `<p class="${className}">${esc(sentence(entry.text))}</p>`).join('');
export const problemTexts = (view, node) => entryTexts(view.problems, node, 'form-error');
const nodeHints = texts => texts ? `<section class="wf-hints"><h3>Hints</h3>${texts}</section>` : '';
export const problemsAndHints = (view, node) => `<div id="wf-problem-texts">${problemTexts(view, node)}</div>${nodeHints(entryTexts(view.hints, node, 'note'))}`;

const SIDES = {
  in: { ids: sourcesOf, title: 'Starts after', add: 'Add a step before', pair: (node, other) => [other, node] },
  out: { ids: targetsOf, title: 'Leads to', add: 'Add a step after', pair: (node, other) => [node, other] }
};
export const linkName = (view, [from, to]) => `from ${numbered(nodeOf(view.graph, from))} to ${numbered(nodeOf(view.graph, to))}`;
export const unlinkButton = (view, place, [from, to]) =>
  `<button class="text-button" id="wf-${place}-${esc(from)}-${esc(to)}" data-wf="unlink" data-from="${esc(from)}" data-to="${esc(to)}" aria-label="Remove the link ${esc(linkName(view, [from, to]))}">Remove</button>`;
const linkRow = (view, node, side) => id =>
  `<li>${selectButton(`go-${side}`, nodeOf(view.graph, id))}${view.isEditable ? unlinkButton(view, 'unlink', SIDES[side].pair(node.id, id)) : ''}</li>`;
export const nodeOption = selected => node => `<option value="${esc(node.id)}"${node.id === selected ? ' selected' : ''}>${esc(numbered(node))}</option>`;
const linkable = (view, node, side) => view.graph.nodes.filter(other => !refusalOf(view.graph, ...SIDES[side].pair(node.id, other.id)));
const linkPicker = (view, node, side) =>
  `<select id="wf-link-${side}" data-field="link-${side}" aria-label="${SIDES[side].add} ${esc(numbered(node))}"><option value="">${SIDES[side].add}</option>${linkable(view, node, side).map(nodeOption()).join('')}</select>`;
function linkSection(view, node, side) {
  const ids = SIDES[side].ids(view.graph, node.id);
  return `<section><h3>${SIDES[side].title}</h3>${ids.length ? `<ul class="flow-list">${ids.map(linkRow(view, node, side)).join('')}</ul>` : emptyState('No step.')}${view.isEditable ? linkPicker(view, node, side) : ''}</section>`;
}
export const linkSections = (view, node) => linkSection(view, node, 'in') + linkSection(view, node, 'out');
export const nodeDelete = (view, node) => view.isEditable ? `<button data-wf="delete" id="wf-delete" aria-label="Delete step ${esc(numbered(node))}">Delete step</button>` : '';

export const placeOf = node => ({ of: node.id, role: '', name: numbered(node) });
export const placeData = ({ of, role }) => `data-of="${esc(of)}" data-role="${esc(role)}"`;

function teammateSelect(view, place, worker) {
  const linked = linkedTeammates(view.parts, view.known, skillsOf(worker)[0]);
  const others = otherTeammates(view.parts, linked);
  const linkedGroup = linked.length ? `<optgroup label="Links this skill">${options(linked, worker.teammate)}</optgroup>` : '';
  return `<label for="wf-teammate">Teammate<select id="wf-teammate" data-field="teammate" ${placeData(place)} aria-label="Teammate of ${esc(place.name)}, in the details">${chooseFirst(worker)}${linkedGroup}<optgroup label="Other teammates">${options(others, worker.teammate)}</optgroup></select></label>`;
}
const teammateButton = worker => worker.teammate ? `<button class="text-button" data-wf="teammate" id="wf-show-teammate" data-id="${esc(worker.teammate)}">Open ${esc(worker.teammate)}</button>` : '';
export const teammateField = (view, place, worker) => `<div>${view.isEditable ? teammateSelect(view, place, worker) : '<h3>Teammate</h3>'}${teammateButton(worker)}</div>`;

const allMates = (view, skill) => {
  const linked = linkedTeammates(view.parts, view.known, skill);
  return [...linked, ...otherTeammates(view.parts, linked)];
};
export const choiceSection = (view, place, worker, hasSecond = true) => view.isEditable
  ? choicePanel(view, place, worker, hasSecond ? allMates(view, skillsOf(worker)[0]) : null) : choiceFacts(view, worker);

const fewestSkills = worker => Number(isStep(worker) && Boolean(worker.skill));
const openSkill = id => `<button class="text-button" data-wf="skill" id="wf-show-skill-${esc(id)}" data-id="${esc(id)}">Open ${esc(id)}</button>`;
const canDrop = (view, worker) => view.isEditable && skillsOf(worker).length > fewestSkills(worker);
const dropSkill = (view, place, worker, id) => canDrop(view, worker)
  ? `<button class="text-button" data-wf="drop-skill" id="wf-drop-skill-${esc(id)}" ${placeData(place)} data-id="${esc(id)}" aria-label="Remove the skill ${esc(id)} from ${esc(place.name)}">Remove</button>` : '';
const knownSkill = ({ id, description }, drop) => `<div><p class="note wf-about">${esc(description)}</p><div class="wf-skill-line">${openSkill(id)}${drop}</div></div>`;
const unknownText = (view, { of }, id) => problemTexts(view, { id: of }) ? '' : noteLine(`This horch does not know the skill ${id}.`);
const about = (view, place, worker) => id => {
  const [skill, drop] = [skillOf(view.parts, id), dropSkill(view, place, worker, id)];
  return skill ? knownSkill(skill, drop) : unknownText(view, place, id) + drop;
};
const canGrow = (view, worker) => view.isEditable && skillsOf(worker).length < LIMITS.skills;
const growWord = place => place.role === '' ? 'Add a skill to this step' : 'Add a skill';
const growButton = (view, place, worker) => canGrow(view, worker)
  ? `<button data-wf="grow" id="wf-add-to-node" ${placeData(place)} aria-label="${growWord(place)}, ${esc(place.name)}">${growWord(place)}</button>` : '';
export function skillSection(view, place, worker) {
  const ids = skillsOf(worker);
  const list = ids.length ? ids.map(about(view, place, worker)).join('') : noteLine('No skill. The teammate chooses its own.');
  return `<section class="wf-skills"><h3>${ids.length === 1 ? 'Skill' : 'Skills'}</h3>${list}${growButton(view, place, worker)}</section>`;
}

export const instructionsField = (place, worker, { rule = '' } = {}) => {
  const ruleText = rule ? `<span id="wf-instructions-rule">${rule}</span>` : '';
  return `<label for="wf-instructions">Instructions${ruleText}<textarea id="wf-instructions" data-field="instructions" ${placeData(place)} rows="5" maxlength="${LIMITS.instructions}" aria-label="Instructions for ${esc(place.name)}"${rule ? ' aria-describedby="wf-instructions-rule"' : ''}>${esc(worker.instructions)}</textarea></label>`;
};
