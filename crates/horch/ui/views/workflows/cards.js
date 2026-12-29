import { esc } from '../../format.js';
import { sourcesOf, targetsOf } from '../../canvas/layout.js';
import { nodeOf } from './graph.js';
import { knownLink } from './links.js';
import { linkedTeammates, skillColor } from './parts.js';

export const skillsOf = node => node.skills ?? [node.skill];
export const titleOf = node => node.title ?? node.skill;
export const plural = (number, word) => `${number} ${word}${number === 1 ? '' : 's'}`;

const option = selected => name => `<option value="${esc(name)}"${name === selected ? ' selected' : ''}>${esc(name)}</option>`;
export const options = (names, selected) => names.map(option(selected)).join('');

const cardChoices = (view, node) => [...new Set([node.teammate, ...linkedTeammates(view.parts, view.known, node.skill)])].filter(Boolean);
export const chooseFirst = node => node.teammate ? '' : '<option value="" selected>Choose</option>';
const teammatePicker = (view, node) =>
  `<label class="cv-field" for="wf-mate-${esc(node.id)}">Teammate<select id="wf-mate-${esc(node.id)}" data-field="teammate" data-of="${esc(node.id)}">${chooseFirst(node)}${options(cardChoices(view, node), node.teammate)}</select></label>`;
const plainTeammate = node => `<p class="cv-field">Teammate<span title="${esc(node.teammate)}">${esc(node.teammate)}</span></p>`;
const skillLine = node => node.title ? `<p class="cv-line" title="${esc(skillsOf(node).join(', '))}">${esc(skillsOf(node).join(', ') || 'No skill')}</p>` : '';

const textsFor = (entries, node) => entries.filter(entry => entry.node === node.id).map(entry => entry.text);
const markOf = (kind, texts) => texts.length ? [{ kind, text: texts.join(' ') }] : [];

const labelOf = (graph, node) => [
  titleOf(node), node.teammate || 'no teammate', `starts after ${plural(sourcesOf(graph, node.id).length, 'node')}`, `leads to ${plural(targetsOf(graph, node.id).length, 'node')}`
].join(', ');

function cardOf(view, node) {
  const problems = textsFor(view.problems, node);
  return {
    id: node.id, x: node.x, y: node.y, title: titleOf(node), label: labelOf(view.graph, node), color: skillColor(view.parts, skillsOf(node)[0]),
    isAlert: problems.length > 0,
    marks: [...markOf('note', node.instructions ? ['Has instructions'] : []), ...markOf('hint', textsFor(view.hints, node)), ...markOf('problem', problems)],
    ports: { in: { label: 'After', isLinked: sourcesOf(view.graph, node.id).length > 0 }, out: { label: 'Report', isLinked: targetsOf(view.graph, node.id).length > 0 } },
    foot: skillLine(node) + (view.isEditable ? teammatePicker(view, node) : plainTeammate(node))
  };
}

const firstLink = (view, from, to) => skillsOf(from).flatMap(a => skillsOf(to).map(b => knownLink(view.known, a, b))).find(Boolean) ?? '';
export const linkText = (view, edge) => firstLink(view, nodeOf(view.graph, edge.from), nodeOf(view.graph, edge.to));
const wireOf = view => edge => ({ ...edge, color: skillColor(view.parts, skillsOf(nodeOf(view.graph, edge.from))[0]), tip: linkText(view, edge) });

const EMPTY_HINTS = { true: 'Press Space or double-click to add the first skill.', false: 'This workflow has no node.' };
export const canvasModel = view => ({
  nodes: view.graph.nodes.map(node => cardOf(view, node)), wires: view.graph.edges.map(wireOf(view)), isEditable: view.isEditable,
  hint: view.graph.nodes.length ? '' : EMPTY_HINTS[view.isEditable]
});
