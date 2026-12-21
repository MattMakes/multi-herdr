import { esc, fmtSeconds, godFileEvidence, notRecorded, pathList } from './format.js';
import { foldedMap } from './treemap.js';

const CAUSES = {
  append_collision: 'append collision',
  own_too_wide: 'Own too wide',
  serial_chain: 'serial chain',
  shared_edit: 'shared edit',
  exclusive_task: 'exclusive task',
  shared_checkout: 'shared checkout'
};
const NO_WAIT = 'No task waited for a file that another task held.';
const NO_CHAIN = 'No chain of 3 or more tasks shares an Own path.';
const COLUMNS = ['Resource', 'Cost', 'Remedy'];

const planOf = part => part.board.verdicts?.plan ?? {};
const plural = (count, one, many) => count === 1 ? one : many;

const projectLabel = runs => Number.isFinite(runs) ? `project, ${runs} ${plural(runs, 'run', 'runs')}` : 'project';
const selected = (value, scope) => value === scope ? ' selected' : '';
const scopeSelector = (scope, runs) =>
  `<label class="rb-scope" for="rb-scope">Scope <select id="rb-scope" data-action="run-scope">`
  + `<option value="run"${selected('run', scope)}>this run</option><option value="project"${selected('project', scope)}>${esc(projectLabel(runs))}</option></select></label>`;

const verdictText = verdict => verdict?.text ? esc(verdict.text) : notRecorded(verdict?.reason);
const verdictCard = plan =>
  `<section class="card rb-card rb-span-all" id="plan-card-1"><h2>1 · Verdict</h2><p class="rb-say">${verdictText(plan.verdict)}</p></section>`;

const causeName = tag => CAUSES[tag] ?? tag;
const evidenceOf = cause => cause.evidence ? `: ${esc(cause.evidence)}` : '';
const causeLine = cause => `<span class="rb-why"><strong>${esc(causeName(cause.tag))}</strong>${evidenceOf(cause)}</span>`;
const godBadge = resource => resource.break_down_first ? '<br><strong class="rb-bad">break down first</strong>' : '';
const evidenceRow = resource => resource.god_file ? `<tr class="rb-god-row"><td colspan="${COLUMNS.length}">${godFileEvidence(resource.god_file)}</td></tr>` : '';
const breakablePath = path => esc(path).replaceAll('/', '/<wbr>');
const resourceLink = path => `<button class="rb-link" data-action="run-dive" data-dive="${esc(`file:${path}`)}">${breakablePath(path)}</button>`;
const counted = (value, one, many) => `${value} ${plural(value, one, many)}`;
const count = list => (list ?? []).length;
const costLines = resource => [
  `<strong>${esc(fmtSeconds(resource.wait_s))} false wait</strong>`,
  esc(counted(count(resource.tasks), 'task', 'tasks')),
  esc(counted(resource.overlap_pairs ?? 0, 'open overlap', 'open overlaps')),
  esc(counted(count(resource.runs), 'run', 'runs'))
];

const resourceRow = resource =>
  `<tr><td class="rb-wrap">${resourceLink(resource.path)}${godBadge(resource)}</td>`
  + `<td class="rb-wrap rb-n">${costLines(resource).join('<br>')}</td>`
  + `<td class="rb-wrap">${esc(resource.remedy ?? '')}${(resource.causes ?? []).map(causeLine).join('')}</td></tr>${evidenceRow(resource)}`;

const headRow = () => `<tr>${COLUMNS.map(name => `<th scope="col">${name}</th>`).join('')}</tr>`;
const resourceTable = resources =>
  `<div class="rb-table-box"><table class="rb-table"><thead>${headRow()}</thead><tbody>${resources.map(resourceRow).join('')}</tbody></table></div>`;
const resourceBody = resources => resources.length ? resourceTable(resources) : `<p class="note">${NO_WAIT}</p>`;
const totalOf = (plan, resources) => Number.isFinite(plan.resources_total) ? plan.resources_total : resources.length;
const moreNote = (shown, total) => total > shown
  ? `<p class="meta">Top ${shown} of ${total}. Open a box of the resource map for the rest.</p>`
  : '';
const breakDownCard = plan => {
  const resources = plan.resources ?? [];
  const total = totalOf(plan, resources);
  return `<section class="card rb-card" id="plan-card-2"><h2>2 · Break down first <span class="rb-n">${total}</span></h2>${resourceBody(resources)}${moreNote(resources.length, total)}</section>`;
};

const chainLabel = chain => (chain.items ?? []).join(' → ');
const chainItem = chain =>
  `<li><button class="rb-linkable" data-action="run-dive" data-dive="${esc(chain.id)}">`
  + `<span class="rb-what">${esc(chainLabel(chain))}</span>`
  + `<span class="rb-v">${esc(fmtSeconds(chain.cost_s))}</span></button><div class="rb-why rb-chain-paths">shares ${pathList(chain.id, chain.shared_paths ?? [])}</div></li>`;
const chainList = chains => chains.length ? `<div class="rb-table-box"><ol class="rb-rank">${chains.map(chainItem).join('')}</ol></div>` : `<p class="note">${NO_CHAIN}</p>`;
const plainLine = plain => Number.isFinite(plain)
  ? `<p class="meta">${plain} ${plural(plain, 'chain', 'chains')} of 3 or more tasks ${plural(plain, 'shares', 'share')} no file. Their order is real work order, not a file conflict.</p>`
  : '';
const chainsCard = plan => {
  const chains = plan.chains ?? [];
  return `<section class="card rb-card" id="plan-card-3"><h2>3 · Serial chains <span class="rb-n">${chains.length}</span></h2>${chainList(chains)}${plainLine(plan.plain_chains)}</section>`;
};

function render(part) {
  const plan = planOf(part);
  return `<div class="rb-bar">${scopeSelector(part.state.scope, plan.project_runs)}</div>`
    + `<div class="rb-grid rb-grid-plan">${verdictCard(plan)}${breakDownCard(plan)}${chainsCard(plan)}</div>${foldedMap(part)}`;
}

const pickScope = (element, ctx) => ctx.setRuns({ scope: element.value, dive: [] }, { push: true });

export default { render, actions: { 'run-scope': pickScope } };
