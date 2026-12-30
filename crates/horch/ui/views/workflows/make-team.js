import { GRID, freePlace, snap } from '../../canvas/layout.js';
import { numbered } from './cards.js';
import { LIMITS, nextId, nodeOf, reaches, removeNode } from './graph.js';
import { isStep, sizeOf, sized, skillsOf } from './kinds.js';
import { MOST_MEMBERS } from './team.js';

export const toggled = (ids = [], id) => ids.includes(id) ? ids.filter(other => other !== id) : [...ids, id];

const PARTS_START = 'Give the members these parts:';
const teammateOf = step => step.teammate;
const byTeammate = steps => Object.values(Object.groupBy(steps, teammateOf));
const allSkills = steps => [...new Set(steps.flatMap(skillsOf))];
const modelOf = ({ runs_on: { harness = '', model = '', effort = '' } = {} }) => [harness, model, effort].join(' ');
const partOf = step => `- ${step.teammate} with ${skillsOf(step).join(', ')}: ${step.instructions.trim()}`;
const hasText = step => Boolean(step.instructions?.trim());
function promptOf(steps) {
  const parts = steps.filter(hasText).map(partOf);
  return parts.length ? [PARTS_START, ...parts].join('\n') : '';
}

const waits = graph => (first, later) => first !== later && reaches(graph, first.id, later.id);
function dependency(graph, steps) {
  const isLater = waits(graph);
  const later = steps.find(step => steps.some(first => isLater(first, step)));
  return later && { later, first: steps.find(first => isLater(first, later)) };
}

const hasManySkills = steps => allSkills(steps).length > LIMITS.skills;
const hasManyModels = steps => new Set(steps.map(modelOf)).size > 1;
const fromOriginal = step => Boolean(step.phase);
const REFUSALS = [
  (graph, steps) => !steps.every(isStep) && 'A team is made from only steps with a skill.',
  (graph, steps) => steps.length > MOST_MEMBERS && `${MOST_MEMBERS} members is the most.`,
  (graph, steps) => {
    const found = dependency(graph, steps);
    return found && `${numbered(found.later)} starts after ${numbered(found.first)}. Members of a team work at the same time.`;
  },
  (graph, steps) => {
    const step = steps.find(fromOriginal);
    return step && `${numbered(step)} comes from the original with its own rule and checks, and a team would lose them.`;
  },
  (graph, steps) => {
    const same = byTeammate(steps).find(hasManyModels);
    return same && `${same[0].teammate} runs on different models in these steps. A team can hold a teammate only once, so choose 1 model for it first.`;
  },
  (graph, steps) => {
    const same = byTeammate(steps).find(hasManySkills);
    return same && `${same[0].teammate} would have ${allSkills(same).length} skills. A team can hold a teammate only once, with at most ${LIMITS.skills} skills.`;
  },
  (graph, steps) => promptOf(steps).length > LIMITS.prompt && `The instructions of these steps are together longer than ${LIMITS.prompt} characters. Make them shorter first.`
];
const stepsIn = (graph, ids) => ids.map(id => nodeOf(graph, id));
export function teamRefusal(graph, ids) {
  const steps = stepsIn(graph, ids);
  return REFUSALS.map(refuse => refuse(graph, steps)).find(Boolean) || '';
}

const unapproved = ({ approved, ...runs }) => runs;
const memberOf = steps => ({
  teammate: steps[0].teammate, count: steps.length, skills: allSkills(steps), ...steps[0].runs_on ? { runs_on: unapproved(steps[0].runs_on) } : {}
});
const plannerOf = steps => {
  const prompt = promptOf(steps);
  return { by: 'orchestrator', ...prompt ? { prompt } : {} };
};
const teamOf = steps => ({ goal: '', way: 'split', planner: plannerOf(steps), members: byTeammate(steps).map(memberOf) });

const average = numbers => numbers.reduce((sum, number) => sum + number, 0) / numbers.length;
function placeFor(others, steps, size) {
  const wanted = { x: Math.min(...steps.map(({ x }) => x)), y: snap(average(steps.map(({ y }) => y))) };
  return freePlace(others.map(sized), { ...wanted, w: size.w, h: size.h + GRID });
}

const renamed = (ids, id) => end => ids.includes(end) ? id : end;
const isLink = ({ from, to }) => from !== to;
const linkKey = ({ from, to }) => `${from} ${to}`;
function linksWith(edges, ids, id) {
  const endOf = renamed(ids, id);
  const links = edges.map(({ from, to }) => ({ from: endOf(from), to: endOf(to) })).filter(isLink);
  return [...new Map(links.map(link => [linkKey(link), link])).values()];
}

const isApproved = step => Boolean(step.runs_on?.approved);
const hasSecond = step => Boolean(step.fallback);
const noticeFor = steps => [
  `Made a team of ${steps.length}. Write its goal.`, steps.some(isApproved) ? 'The team is new, so approve the model again.' : '',
  steps.some(hasSecond) ? 'A member has no second choice, so that choice is gone.' : ''
].filter(Boolean).join(' ');

export function makeTeam(graph, ids) {
  const steps = stepsIn(graph, ids);
  const work = { team: teamOf(steps) };
  const rest = ids.reduce(removeNode, graph);
  const id = nextId(graph);
  const node = { id, ...work, ...placeFor(rest.nodes, steps, sizeOf(work)) };
  return { graph: { ...graph, nodes: [...rest.nodes, node], edges: linksWith(graph.edges, ids, id) }, id, notice: noticeFor(steps) };
}
