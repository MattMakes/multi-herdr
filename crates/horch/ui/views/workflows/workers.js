import { isStep } from './kinds.js';
import { isOwn, runsIn, secondOf } from './runs-on.js';

const STEP = {
  read: node => isStep(node) ? node : undefined,
  write: (node, worker) => worker
};
const teamPart = key => ({ read: node => node.team?.[key], write: (node, worker) => ({ ...node, team: { ...node.team, [key]: worker } }) });
const replaceAt = (list, index, item) => list.map((old, at) => at === index ? item : old);
const memberAt = index => ({
  read: node => node.team?.members[index],
  write: (node, worker) => ({ ...node, team: { ...node.team, members: replaceAt(node.team.members, index, worker) } })
});
const FIXED = { '': STEP, planner: teamPart('planner'), combine: teamPart('combine') };
const placeOf = role => FIXED[role] ?? memberAt(Number(role));

export const workerOf = (node, role = '') => placeOf(role).read(node);
export const withWorker = (node, role, worker) => placeOf(role).write(node, worker);

const teamWorkers = ({ members, planner, combine }) => [...members, planner, combine];
export const workersOf = node => (node.team ? teamWorkers(node.team) : [workerOf(node)]).filter(worker => worker?.teammate);

const mateIf = (isWanted, name) => isWanted ? [name] : [];
const matesWithChoice = choices => worker => [
  ...mateIf(isOwn(runsIn(worker, 'run')), worker.teammate), ...mateIf(isOwn(runsIn(worker, 'alt')), secondOf(choices, worker))
];
const matesInPanel = (choices, worker) => worker ? [worker.teammate, secondOf(choices, worker)] : [];
const hasId = wanted => ({ id }) => id === wanted;
const selectedWorker = (graph, selection) => {
  const node = graph.nodes.find(hasId(selection?.node));
  return node && workerOf(node, selection.role);
};
export const matesToAsk = (graph, choices, selection) => [...new Set([
  ...graph.nodes.flatMap(workersOf).flatMap(matesWithChoice(choices)), ...matesInPanel(choices, selectedWorker(graph, selection))
])].filter(Boolean);
