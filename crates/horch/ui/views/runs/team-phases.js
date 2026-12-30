const workflowOf = ({ id }) => id.split('/')[0];
const cardIdOf = phase => phase.node ? `${workflowOf(phase)}/${phase.node}` : phase.id;

const stateOf = phase => phase.state;
const isState = wanted => state => state === wanted;
function stateOfAll(phases) {
  const states = phases.map(stateOf);
  const [first] = states;
  if (states.every(isState(first))) return first;
  return states.some(isState('gate-waiting')) ? 'gate-waiting' : 'active';
}

const isWorking = ({ state }) => ['active', 'gate-waiting'].includes(state);
const isStarted = ({ state }) => state !== 'queued';
const nowIn = phases => phases.find(isWorking) ?? phases.findLast(isStarted) ?? phases[0];
const isTeam = ({ kind }) => kind === 'team';
const tasksOf = phase => phase.tasks;
const hasFailure = ({ failure }) => Boolean(failure);
const failureOf = (phases, members) => [...phases, ...members].find(hasFailure)?.failure ?? null;

function teamOf(id, phases) {
  const work = phases.find(isTeam);
  const now = nowIn(phases);
  return { ...work, id, state: stateOfAll(phases), task: isTeam(now) ? now.tasks[0] : now.task, gate: now.gate, tasks: phases.flatMap(tasksOf), failure: failureOf(phases, work.members) };
}
const cardOf = ([id, phases]) => phases.some(isTeam) ? teamOf(id, phases) : { ...phases[0], id };

const linkKey = ({ from, to }) => `${from} ${to}`;
const withKey = link => [linkKey(link), link];
const isLink = ({ from, to }) => from !== to;
const movedLink = ids => ({ from, to }) => ({ from: ids.get(from), to: ids.get(to) });
const cardId = phase => [phase.id, cardIdOf(phase)];

export function joined(graph) {
  const links = graph.edges.map(movedLink(new Map(graph.nodes.map(cardId)))).filter(isLink);
  return { ...graph, nodes: Object.entries(Object.groupBy(graph.nodes, cardIdOf)).map(cardOf), edges: [...new Map(links.map(withKey)).values()] };
}
