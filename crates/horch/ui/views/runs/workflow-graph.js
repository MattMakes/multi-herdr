import { GraphCanvas } from '../../canvas/canvas.js';
import { placed, sourcesOf, targetsOf } from '../../canvas/layout.js';
import { esc } from './format.js';
import { joined } from './team-phases.js';

const TAG = 'run-graph';
const STATES = {
  queued: ['Queued', '<circle cx="8" cy="8" r="5.2"/>'],
  'gate-waiting': ['Waits at a gate', '<path d="M5.5 3.5v9M10.5 3.5v9"/>'],
  active: ['Running', '<path class="rb-solid" d="M5 3.2v9.6L13 8z"/>'],
  completed: ['Done', '<path d="m3 8.5 3.4 3.4L13 4.6"/>'],
  failed: ['Failed', '<path d="m4 4 8 8M12 4l-8 8"/>'],
  cancelled: ['Cancelled', '<circle cx="8" cy="8" r="5.6"/><path d="m4.2 4.2 7.6 7.6"/>']
};
const STATE_IDS = Object.keys(STATES);
const NOW_ONLY = 'This graph shows the run as it is now, not at the chosen time.';

const plural = (count, noun) => `${count} ${noun}${count === 1 ? '' : 's'}`;
const stateId = node => node.failure ? 'failed' : node.state;
const stateOf = node => STATES[stateId(node)] ?? STATES.queued;
const isTeam = node => node.kind === 'team';
const isOrchestrator = node => node.kind === 'orchestrator';
const ORCHESTRATOR_WORKS = 'The orchestrator works on it';
const stateText = node => isOrchestrator(node) && stateId(node) === 'active' ? ORCHESTRATOR_WORKS : stateOf(node)[0];
const stateClass = node => `rb-phase-${stateId(node)}`;
const stateIcon = node => `<svg viewBox="0 0 16 16" aria-hidden="true">${stateOf(node)[1]}</svg>`;
const stateMark = node => `<span class="rb-phase-state ${stateClass(node)}">${stateIcon(node)}${esc(stateText(node))}</span>`;

const inState = id => node => stateId(node) === id;
const CREW_WORDS = [['failed', 'failed', 'failed'], ['active', 'works', 'work'], ['queued', 'waits for a free place', 'wait for a free place'], ['gate-waiting', 'waits at a gate', 'wait at a gate'], ['cancelled', 'cancelled', 'cancelled']];
const crewWord = members => ([id, one, many]) => {
  const { length } = members.filter(inState(id));
  return length ? `${length} ${length === 1 ? one : many}` : '';
};
const doneText = ({ members }) => members.length ? `${members.filter(inState('completed')).length} of ${members.length} done` : 'No member has started';
const crewText = ({ members }) => CREW_WORDS.map(crewWord(members)).filter(Boolean).join(', ');

const taskButton = (task, id = '') => `<button class="rb-small"${id && ` id="${esc(id)}"`} data-action="run-dive" data-dive="task:${esc(task)}" aria-label="Open task ${esc(task)}">${esc(task)}</button>`;
const moreTasks = node => node.tasks.length > 1 ? ` of ${node.tasks.length} tasks` : '';
const teammateOf = node => node.teammate || 'no teammate';
const teamText = node => [doneText(node), crewText(node)].filter(Boolean).join('. ');
const NAMES = { orchestrator: 'Orchestrator', team: 'Team' };
const isTitleOf = ({ title }) => skill => title.startsWith(`${skill} by `);
const titleSkill = node => node.skills.find(isTitleOf(node));
const textAfter = ({ title }, name) => title.startsWith(`${name}: `) ? title.slice(name.length + 2) : '';
const named = node => ({ ...node, title: NAMES[node.kind] ?? titleSkill(node) ?? node.title, text: textAfter(node, NAMES[node.kind]) });
const isNotTitle = ({ title }) => skill => skill !== title;
const whoWorks = node => isOrchestrator(node) ? node.text || 'The orchestrator does this step' : [teammateOf(node), ...node.skills.filter(isNotTitle(node))].join(' · ');
const workText = node => isTeam(node) ? teamText(node) : whoWorks(node);
const memberMark = member => `<span class="rb-member ${stateClass(member)}">${stateIcon(member)}</span>`;
const goalLine = ({ text }) => text ? `<p class="cv-line" title="${esc(text)}">${esc(text)}</p>` : '';
const teamLines = node => `${goalLine(node)}<p class="rb-members">${node.members.map(memberMark).join('')}<span>${doneText(node)}</span></p><p class="cv-text rb-crew-text">${crewText(node)}</p>`;
const workLine = node => `<p class="cv-line" title="${esc(workText(node))}">${esc(workText(node))}</p>`;
const taskLink = node => isTeam(node) ? taskButton(node.task) : taskButton(node.task) + moreTasks(node);
const footOf = node =>
  `${isTeam(node) ? teamLines(node) : workLine(node)}<div class="rb-phase-foot">${stateMark(node)}<span>${taskLink(node)}</span></div>`;

const marksOf = node => [
  ...node.gate ? [{ kind: 'hint', text: `Gate: ${node.gate}` }] : [],
  ...node.failure ? [{ kind: 'problem', text: `Failed: ${node.failure}` }] : []
];
const portOf = (label, ids) => ({ label, isLinked: ids.length > 0 });
const goalAnd = (node, text) => node.text ? [node.text, text] : [text];
const whoText = node => goalAnd(node, isTeam(node) ? teamText(node) : teammateOf(node)).join(', ');
const labelOf = (graph, node) => [node.title, stateText(node), whoText(node), `starts after ${plural(sourcesOf(graph, node.id).length, 'step')}`, `Enter opens ${node.task}`].join(', ');
const TEAM_H = 216;
const LOOKS = { team: { shape: 'team', icon: 'team', h: TEAM_H }, orchestrator: { shape: 'orchestrator', icon: 'orchestrator' } };
const lookOf = node => LOOKS[node.kind] ?? {};
const withHeight = node => ({ ...node, h: lookOf(node).h });
const cardOf = graph => node => ({
  ...lookOf(node), id: node.id, x: node.x, y: node.y, title: node.title, label: labelOf(graph, node), color: stateClass(node), isAlert: Boolean(node.failure), marks: marksOf(node),
  ports: { in: portOf('After', sourcesOf(graph, node.id)), out: portOf('Report', targetsOf(graph, node.id)) },
  foot: footOf(node)
});

const hasId = id => node => node.id === id;
const nodeOf = (graph, id) => graph.nodes.find(hasId(id));
const wireOf = graph => edge => ({ ...edge, color: stateClass(nodeOf(graph, edge.from)), tip: '' });
const canvasModel = graph => ({ nodes: placed({ ...graph, nodes: graph.nodes.map(withHeight) }).nodes.map(cardOf(graph)), wires: graph.edges.map(wireOf(graph)) });

const kept = { stage: null, canvas: null, run: '' };

const openTask = node => node.querySelector('[data-action="run-dive"]').click();
const onClick = ({ target }) => !target.closest('button') && target.closest('[data-node]') && openTask(target.closest('[data-node]'));
const onKey = ({ key, target }) => key === 'Enter' && target.dataset.node && openTask(target);

function createCanvas(document) {
  const stage = document.createElement('div');
  stage.id = 'rb-graph-stage';
  stage.setAttribute('role', 'application');
  stage.setAttribute('aria-label', 'Workflow graph of this run. The steps are also a text list below.');
  stage.addEventListener('click', onClick);
  stage.addEventListener('keydown', onKey);
  return { stage, canvas: new GraphCanvas(stage, { noun: 'step' }) };
}

const renewed = (document, run) => Object.assign(kept, createCanvas(document), { run });
const canvasFor = (document, run) => run === kept.run ? kept : renewed(document, run);

function defineGraph(registry, Base) {
  registry.define(TAG, class extends Base {
    connectedCallback() {
      const { stage, canvas } = canvasFor(this.ownerDocument, this.dataset.run);
      this.append(stage);
      canvas.show(JSON.parse(this.dataset.model));
    }

    disconnectedCallback() {
      kept.canvas.cancelGesture();
    }
  });
}

if (globalThis.customElements) defineGraph(globalThis.customElements, globalThis.HTMLElement);

const countOf = nodes => id => [id, nodes.filter(inState(id)).length];
const hasCount = ([, count]) => count > 0;
const countText = ([id, count]) => `<span class="rb-count rb-phase-${id}">${count} ${STATES[id][0].toLowerCase()}</span>`;
const counts = nodes => `<p class="rb-counts"><strong>${plural(nodes.length, 'step')}</strong> ${STATE_IDS.map(countOf(nodes)).filter(hasCount).map(countText).join(' · ')}</p>`;

const nameOf = workflow => workflow.name;
const stepName = graph => id => `step ${graph.nodes.findIndex(hasId(id)) + 1}, ${nodeOf(graph, id).title}`;
const afterText = (graph, node) => sourcesOf(graph, node.id).map(stepName(graph)).join('; ');
const startText = (graph, node) => afterText(graph, node) ? `Starts after ${afterText(graph, node)}` : 'Starts first';
const detail = (label, text) => text ? `<span class="meta">${label}: ${esc(text)}</span>` : '';
const listButton = node => task => taskButton(task, `rb-phase-${node.id}-${task}`);
const memberItem = node => member =>
  `<li><div class="rb-phase-line"><span>${esc(teammateOf(member))}</span>${stateMark(member)}<span class="rb-phase-tasks">${listButton(node)(member.task)}</span></div>${detail('Failed', member.failure)}</li>`;
const memberList = node => isTeam(node) && node.members.length ? `<ul class="rb-crew">${node.members.map(memberItem(node)).join('')}</ul>` : '';
const membersOf = node => node.members ?? [];
const isNoMemberTask = node => task => !membersOf(node).some(member => member.task === task);
const ownFailure = node => membersOf(node).some(member => member.failure === node.failure) ? null : node.failure;
const phaseItem = graph => node =>
  `<li><div class="rb-phase-line"><strong>${esc(node.title)}</strong>${stateMark(node)}<span class="rb-phase-tasks">${node.tasks.filter(isNoMemberTask(node)).map(listButton(node)).join('')}</span></div>${isTeam(node) && node.text ? `<span class="meta">${esc(node.text)}</span>` : ''}<span class="meta">${esc(workText(node))}</span><span class="meta">${esc(startText(graph, node))}</span>${detail('Gate', node.gate)}${detail('Failed', ownFailure(node))}${memberList(node)}</li>`;

const note = state => state.as_of ? `<p class="note">${esc(NOW_ONLY)}</p>` : '';
const withNames = graph => ({ ...graph, nodes: graph.nodes.map(named) });
const graphCard = ({ graph, state }) => stepsCard(withNames(joined(graph)), state);
const stepsCard = (graph, state) =>
  `<section class="card rb-card rb-graph-card"><div class="rb-head"><h2>${esc(graph.workflows.map(nameOf).join(' · '))}</h2>${counts(graph.nodes)}</div>${note(state)}
<${TAG} class="rb-graph" data-run="${esc(state.run)}" data-model="${esc(JSON.stringify(canvasModel(graph)))}"></${TAG}></section>
<section class="card rb-card"><h2>Steps</h2><ol class="rb-phases">${graph.nodes.map(phaseItem(graph)).join('')}</ol></section>`;
const failedCard = error => `<section class="card rb-card"><p class="form-error" role="alert">Could not load the workflow of this run: ${esc(error)}</p><button data-command="retry-view">Retry</button></section>`;

const NO_GRAPH = { graph: { workflows: [], nodes: [], edges: [] }, graphError: '' };
const loaded = graph => ({ graph, graphError: '' });
const notLoaded = error => ({ ...NO_GRAPH, graphError: error.message });
const load = (ctx, run, signal) => ctx.api.runWorkflow(run, {}, signal).then(loaded, notLoaded);
const isPresent = part => part.graph.nodes.length > 0 || Boolean(part.graphError);
const render = part => part.graphError ? failedCard(part.graphError) : graphCard(part);

export default { NO_GRAPH, isPresent, load, render };
