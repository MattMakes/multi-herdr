import { esc } from '../../format.js';
import { sourcesOf, targetsOf } from '../../canvas/layout.js';
import { spread } from '../../canvas/spread.js';
import { nodeOf } from './graph.js';
import { kindOf, sizeOf, skillsOf, titleOf } from './kinds.js';
import { knownLink } from './links.js';
import { linkedTeammates, skillColor } from './parts.js';
import { runsText } from './runs-panel.js';
import { teamLook, teamPorts, teamWords } from './team-cards.js';

export const numbered = node => `${titleOf(node)} (${node.id})`;
const closed = text => /[.!?]$/.test(text) ? text : `${text}.`;
export const sentence = text => closed(text.charAt(0).toUpperCase() + text.slice(1));
export const plural = (number, word) => `${number} ${word}${number === 1 ? '' : 's'}`;

const REVIEW_TEXTS = { light: 'Light, 1 round', full: 'Full, at most 3 rounds' };
const GATE_WITHOUT_TEXT = 'the orchestrator asks you before the work goes on';
const FACTS = [
  { kind: 'gate', word: 'Approval', heading: 'Waits for your approval', textOf: ({ gate }) => gate && (gate.ask || GATE_WITHOUT_TEXT) },
  { kind: 'review', word: 'Review', heading: 'Review', textOf: ({ review }) => REVIEW_TEXTS[review] },
  { kind: 'condition', word: 'Condition', heading: 'Runs only when', textOf: ({ when }) => when }
];
const factIn = node => ({ textOf, ...fact }) => ({ ...fact, text: textOf(node) });
export const factsOf = node => FACTS.map(factIn(node)).filter(fact => fact.text);
export const factLine = ({ heading, text }) => `${heading}: ${text}`;

export const namesOf = (graph, ids) => ids.map(id => numbered(nodeOf(graph, id))).join(', ');
export const afterText = (graph, { id }) => sourcesOf(graph, id).length ? `starts after ${namesOf(graph, sourcesOf(graph, id))}` : 'starts at once';
export const nextText = (graph, { id }) => targetsOf(graph, id).length ? `leads to ${namesOf(graph, targetsOf(graph, id))}` : 'leads to no step';
export const skillText = node => skillsOf(node).join(', ') || 'no skill';

const option = selected => name => `<option value="${esc(name)}"${name === selected ? ' selected' : ''}>${esc(name)}</option>`;
export const options = (names, selected) => names.map(option(selected)).join('');

const cardChoices = (view, node) => [...new Set([node.teammate, ...linkedTeammates(view.parts, view.known, node.skill)])].filter(Boolean);
export const chooseFirst = node => node.teammate ? '' : '<option value="" selected>Choose</option>';
const FULL_LISTS_LIMIT = 20;
export const offersAll = view => view.graph.nodes.length <= FULL_LISTS_LIMIT;
const MORE_TEAMMATES = '<option disabled>Focus this list for more teammates</option>';
export const teammateNow = node => chooseFirst(node) + options([node.teammate].filter(Boolean), node.teammate) + MORE_TEAMMATES;
export const teammateChoices = (view, node) => chooseFirst(node) + options(cardChoices(view, node), node.teammate);
const teammatePicker = node =>
  `<label class="cv-field" for="wf-mate-${esc(node.id)}">Teammate<select id="wf-mate-${esc(node.id)}" data-field="teammate" data-of="${esc(node.id)}" aria-label="Teammate of ${esc(numbered(node))}">${teammateNow(node)}</select></label>`;
const plainTeammate = node => `<p class="cv-field">Teammate<span title="${esc(node.teammate)}">${esc(node.teammate)}</span></p>`;
const hasSkillLine = node => Boolean(node.title) || skillsOf(node).length > 1;
const skillLine = node => hasSkillLine(node) ? `<p class="cv-line" title="${esc(skillText(node))}">${esc(skillText(node))}</p>` : '';

const textsFor = (entries, node) => entries.filter(entry => entry.node === node.id).map(entry => sentence(entry.text));
const markOf = (kind, texts) => texts.length ? [{ kind, text: texts.join(' ') }] : [];
const addedText = (view, node) => view.isBuiltIn ? '' : node.instructions;

const LABEL_LENGTH = 200;
const shortened = text => text.length > LABEL_LENGTH ? `${text.slice(0, LABEL_LENGTH)}…` : text;
const promptText = ({ orchestrator: { prompt } }) => prompt.trim() ? `prompt: ${prompt.trim()}` : 'no prompt yet';
const runsPhrase = (view, node) => runsText(view, node) ? [`runs on ${runsText(view, node)}`] : [];
const WORK_LINES = {
  step: (view, node) => [`teammate ${node.teammate || 'missing'}`, ...runsPhrase(view, node), `skills ${skillText(node)}`],
  orchestrator: (view, node) => [promptText(node)],
  team: (view, node) => teamWords(view, node)
};
export const workLines = (view, node) => WORK_LINES[kindOf(node)](view, node);

export const isMarked = (view, { id }) => Boolean(view.selection?.many?.includes(id));
const labelOf = (view, node) => [
  numbered(node), ...isMarked(view, node) ? ['selected for a team'] : [],...workLines(view, node).map(shortened), afterText(view.graph, node), nextText(view.graph, node),
  ...factsOf(node).map(factLine), ...textsFor(view.problems, node).map(text => `Problem: ${text}`)
].join('; ');

const marksOf = (view, node) => [
  ...markOf('note', addedText(view, node) ? ['Has instructions'] : []), ...markOf('hint', textsFor(view.hints, node)), ...markOf('problem', textsFor(view.problems, node))
];
const portOf = (label, ids) => ({ label, isLinked: ids.length > 0 });
export const plannedTeams = (graph, { id }) => targetsOf(graph, id).map(target => nodeOf(graph, target)).filter(node => node.team?.planner.by === 'orchestrator');
const PORT_WORDS = {
  step: () => ['After', 'Report'],
  orchestrator: (graph, node) => ['Reports', plannedTeams(graph, node).length ? 'Tasks' : 'Decision'],
  team: (graph, node) => teamPorts(graph, node)
};
function portsOf(graph, node) {
  const [before, after] = PORT_WORDS[kindOf(node)](graph, node);
  return { in: portOf(before, sourcesOf(graph, node.id)), out: portOf(after, targetsOf(graph, node.id)) };
}
const teammateLine = (view, node) => view.isEditable ? teammatePicker(node) : plainTeammate(node);

const runsLine = text => text ? `<p class="cv-line cv-runs" title="${esc(text)}">${esc(text)}</p>` : '';

const isProblem = mark => mark.kind === 'problem';
const tagOf = fact => ({ kind: fact.kind, word: fact.word, text: factLine(fact) });
export const textOr = (text, none) => text.trim() ? `<p class="cv-text" title="${esc(text)}">${esc(text)}</p>` : `<p class="cv-text cv-empty">${none}</p>`;
const colorOf = (view, node) => kindOf(node) === 'step' ? skillColor(view.parts, skillsOf(node)[0]) : `cv-color-${kindOf(node)}`;
const LOOKS = {
  step: (view, node) => ({ foot: skillLine(node) + teammateLine(view, node) + runsLine(runsText(view, node)) }),
  orchestrator: (view, { orchestrator }) => ({ icon: 'orchestrator', foot: textOr(orchestrator.prompt, 'No prompt yet') }),
  team: (view, node) => teamLook(view, node)
};
function cardOf(view, node) {
  const marks = marksOf(view, node);
  return {
    id: node.id, x: node.x, y: node.y, ...sizeOf(node), shape: kindOf(node), title: titleOf(node), label: labelOf(view, node), color: colorOf(view, node),
    isAlert: marks.some(isProblem),
    marks,
    tags: factsOf(node).map(tagOf),
    ports: portsOf(view.graph, node),
    ...LOOKS[kindOf(node)](view, node)
  };
}

const firstLink = (view, from, to) => skillsOf(from).flatMap(a => skillsOf(to).map(b => knownLink(view.known, a, b))).find(Boolean) ?? '';
export const linkText = (view, edge) => firstLink(view, nodeOf(view.graph, edge.from), nodeOf(view.graph, edge.to));
const wireOf = view => edge => ({ ...edge, color: colorOf(view, nodeOf(view.graph, edge.from)), tip: linkText(view, edge) });

const EMPTY_HINTS = { true: 'Add a step to start: choose “Add” above.', false: 'This workflow has no step.' };
export const cardsOf = view => view.graph.nodes.map(node => cardOf(view, node));
export const canvasModel = view => ({
  nodes: spread(cardsOf(view)), wires: view.graph.edges.map(wireOf(view)), isEditable: view.isEditable,
  hint: view.graph.nodes.length ? '' : EMPTY_HINTS[view.isEditable]
});
