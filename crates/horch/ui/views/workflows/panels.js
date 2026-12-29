import { emptyState, esc } from '../../format.js';
import { columnsOf, sourcesOf, targetsOf } from '../../canvas/layout.js';
import { chooseFirst, linkText, options, plural, skillsOf, titleOf } from './cards.js';
import { LIMITS, nodeOf, refusalOf } from './graph.js';
import { canRedo, canUndo } from './history.js';
import { linkedTeammates, otherTeammates, skillOf } from './parts.js';

const READ_ONLY = 'This page only reads now. Run <code>horch telemetry open</code> in a terminal to open it for writing.';
const BUILT_IN = 'This is a built-in workflow. You can read it, but not change it.';
const STATES = {
  saving: ['cooling', 'Saving…'], conflict: ['exhausted', 'Conflict'], error: ['exhausted', 'Not saved'], dirty: ['tight', 'Unsaved changes'], saved: ['ok', 'Saved'], fresh: ['unknown', 'New']
};
const KEYS = [
  ['Space', 'Search for a skill and add it'], ['← ↑ → ↓', 'Go to the nearest node'], ['Shift + arrows', 'Move the node'],
  ['Enter', 'Go to the details of the node'], ['l', 'Link the node to another one'], ['Delete', 'Delete the node or the link'],
  ['⌘/Ctrl + z', 'Undo. With Shift: redo'], ['⌘/Ctrl + s', 'Save'], ['f', 'Show the whole graph'], ['+ −', 'Zoom']
];
const off = isOff => isOff ? ' disabled' : '';

const problemCount = workflow => workflow.problems ? `<span class="rb-tag rb-tag-bad">${plural(workflow.problems, 'problem')}</span>` : '';
const listItem = current => workflow =>
  `<li><button class="rb-run" id="wf-open-${esc(workflow.id)}" data-wf="open" data-id="${esc(workflow.id)}" aria-pressed="${workflow.id === current}"><strong>${esc(workflow.name)}</strong><span class="rb-run-headline">${plural(workflow.nodes, 'node')} ${problemCount(workflow)}</span></button></li>`;
const matching = text => workflow => `${workflow.name} ${workflow.description}`.toLowerCase().includes(text.trim().toLowerCase());
const listRows = (view, source) => view.list.filter(workflow => workflow.source === source).filter(matching(view.search));
const listItems = (view, rows, none) => rows.length
  ? `<ul class="rb-runs">${rows.map(listItem(view.id)).join('')}</ul>` : emptyState(view.search.trim() ? 'No match.' : none);
const listGroup = (view, source, title, none) => `<section class="rb-ws"><h2>${title}</h2>${listItems(view, listRows(view, source), none)}</section>`;
export const listMarkup = view =>
  `${listGroup(view, 'yours', 'Yours', 'You have no workflow yet.')}${listGroup(view, 'built-in', 'Built-in', 'No built-in workflow.')}`;

const cleanState = view => view.id ? 'saved' : 'fresh';
const quietState = view => view.isDirty ? 'dirty' : cleanState(view);
function stateText(view) {
  const [color, text] = STATES[view.status === 'idle' ? quietState(view) : view.status];
  return `<span class="state state-${color}" id="wf-state" role="status">${text}</span>`;
}
const editTools = view => `<button data-wf="undo" id="wf-undo"${off(!canUndo(view.history))}>Undo</button><button data-wf="redo" id="wf-redo"${off(!canRedo(view.history))}>Redo</button><button data-wf="add" id="wf-add">Add skill</button><button class="primary" data-wf="save" id="wf-save"${off(!view.isDirty || view.status === 'saving')}>Save</button>`;
export const toolbarMarkup = view =>
  `<h2 title="${esc(view.graph.name)}">${esc(view.graph.name.trim() || 'New workflow')}</h2>${view.isEditable ? stateText(view) : '<span class="state">Read only</span>'}${view.isEditable ? `<div class="lineup">${editTools(view)}</div>` : ''}`;

const banner = (text, extra = '') => `<div class="override-banner wf-banner">${text}${extra}</div>`;
const CONFLICT = banner('<p role="alert">This workflow changed on disk after you opened it. Your changes are still here.</p>',
  '<div class="lineup"><button data-wf="theirs" id="wf-theirs">Open the version on disk</button><button data-wf="overwrite" id="wf-overwrite">Replace it with mine</button></div>');
const FAILURES = { conflict: () => CONFLICT, error: view => view.field ? '' : banner(`<p class="form-error" role="alert">${esc(view.message)}</p>`) };
const readReason = view => view.isWritable ? BUILT_IN : READ_ONLY;
export const bannerMarkup = view => `${view.isEditable ? '' : banner(`<p>${readReason(view)}</p>`)}${FAILURES[view.status]?.(view) ?? ''}`;

const locked = view => view.isEditable ? '' : ' readonly';
const nameError = view => view.field === 'name' ? `<p class="form-error" id="wf-name-error" role="alert">${esc(view.message)}</p>` : '';
const nameInvalid = view => view.field === 'name' ? ' aria-invalid="true" aria-describedby="wf-name-error"' : '';
const selectButton = node => `<button class="text-button" data-wf="select" data-id="${esc(node.id)}">${esc(titleOf(node))}</button>`;
const entryTarget = (view, entry) => nodeOf(view.graph, entry.node) ? selectButton(nodeOf(view.graph, entry.node)) : '';
const entryRow = view => entry => `<li>${entryTarget(view, entry)}<span>${esc(entry.text)}</span></li>`;
const entryList = (view, entries, title, note) => entries.length
  ? `<section class="wf-entries"><h3>${title}</h3><p class="note">${note}</p><ul class="flow-list">${entries.map(entryRow(view)).join('')}</ul></section>` : '';
const problemList = view => entryList(view, view.problems, 'Problems at the last save', 'The orchestrator does not offer this workflow until they are gone.');
const hintList = view => entryList(view, view.hints, 'Hints at the last save', 'The workflow also runs with them.');
const deleteWorkflow = view => view.isEditable && view.id ? '<button data-wf="ask-delete" id="wf-ask-delete">Delete workflow</button>' : '';

const workflowPanel = view => `<h2 tabindex="-1" id="wf-panel-title">Workflow</h2>
<label for="wf-name">Name<input id="wf-name" data-field="name" maxlength="${LIMITS.name}" autocomplete="off" value="${esc(view.graph.name)}"${nameInvalid(view)}${locked(view)}></label>${nameError(view)}
<label for="wf-description">When to use it<textarea id="wf-description" data-field="description" rows="4" maxlength="${LIMITS.description}"${locked(view)}>${esc(view.graph.description)}</textarea></label>
<p class="note">${plural(view.graph.nodes.length, 'node')}, ${plural(view.graph.edges.length, 'link')}</p>${problemList(view)}${hintList(view)}${deleteWorkflow(view)}`;

const SIDES = {
  in: { ids: sourcesOf, title: 'Starts after', add: 'Add a node before', pair: (node, other) => [other, node] },
  out: { ids: targetsOf, title: 'Leads to', add: 'Add a node after', pair: (node, other) => [node, other] }
};
const numbered = node => `${titleOf(node)} (${node.id})`;
const unlinkButton = (view, [from, to]) =>
  `<button class="text-button" data-wf="unlink" data-from="${esc(from)}" data-to="${esc(to)}" aria-label="Remove the link from ${esc(titleOf(nodeOf(view.graph, from)))} to ${esc(titleOf(nodeOf(view.graph, to)))}">Remove</button>`;
const linkRow = (view, node, side) => id =>
  `<li>${selectButton(nodeOf(view.graph, id))}${view.isEditable ? unlinkButton(view, SIDES[side].pair(node.id, id)) : ''}</li>`;
const nodeOption = selected => node => `<option value="${esc(node.id)}"${node.id === selected ? ' selected' : ''}>${esc(numbered(node))}</option>`;
const linkable = (view, node, side) => view.graph.nodes.filter(other => !refusalOf(view.graph, ...SIDES[side].pair(node.id, other.id)));
const linkPicker = (view, node, side) =>
  `<select id="wf-link-${side}" data-field="link-${side}" aria-label="${SIDES[side].add}"><option value="">${SIDES[side].add}</option>${linkable(view, node, side).map(nodeOption()).join('')}</select>`;
const linkSection = (view, node, side) => {
  const ids = SIDES[side].ids(view.graph, node.id);
  return `<section><h3>${SIDES[side].title}</h3>${ids.length ? `<ul class="flow-list">${ids.map(linkRow(view, node, side)).join('')}</ul>` : emptyState('No node.')}${view.isEditable ? linkPicker(view, node, side) : ''}</section>`;
};

function teammateSelect(view, node) {
  const linked = linkedTeammates(view.parts, view.known, node.skill);
  const others = otherTeammates(view.parts, linked);
  return `<label for="wf-teammate">Teammate<select id="wf-teammate" data-field="teammate" data-of="${esc(node.id)}">${chooseFirst(node)}<optgroup label="Links this skill">${options(linked, node.teammate)}</optgroup><optgroup label="Other teammates">${options(others, node.teammate)}</optgroup></select></label>`;
}
const teammateButton = node => node.teammate ? `<button class="text-button" data-wf="teammate" data-id="${esc(node.teammate)}">Open ${esc(node.teammate)}</button>` : '';
const teammateField = (view, node) => `<div>${view.isEditable ? teammateSelect(view, node) : '<h3>Teammate</h3>'}${teammateButton(node)}</div>`;
const about = view => id => `<div><p class="note wf-about">${esc(skillOf(view.parts, id)?.description ?? 'This horch does not know the skill.')}</p><button class="text-button" data-wf="skill" data-id="${esc(id)}">Open ${esc(id)}</button></div>`;
const entryTexts = (entries, node, className) => entries.filter(entry => entry.node === node.id).map(entry => `<p class="${className}">${esc(entry.text)}</p>`).join('');
const nodeHints = texts => texts ? `<section class="wf-hints"><h3>Hints</h3>${texts}</section>` : '';
const nodePanel = (view, node) => `<h2 tabindex="-1" id="wf-panel-title">${esc(titleOf(node))}</h2>
${entryTexts(view.problems, node, 'form-error')}${skillsOf(node).map(about(view)).join('')}${nodeHints(entryTexts(view.hints, node, 'note'))}
${teammateField(view, node)}
<label for="wf-instructions">Instructions<textarea id="wf-instructions" data-field="instructions" data-of="${esc(node.id)}" rows="5" maxlength="${LIMITS.instructions}"${locked(view)}>${esc(node.instructions)}</textarea></label>
${linkSection(view, node, 'in')}${linkSection(view, node, 'out')}${view.isEditable ? '<button data-wf="delete" id="wf-delete">Delete node</button>' : ''}`;

const endPicker = (view, edge, end, label) =>
  `<label for="wf-end-${end}">${label}<select id="wf-end-${end}" data-field="end-${end}"${off(!view.isEditable)}>${view.graph.nodes.map(nodeOption(edge[end])).join('')}</select></label>`;
const reasonOf = text => text ? `<section><h3>In the skill graph</h3><p class="note">${esc(text)}</p></section>` : '';
const linkPanel = (view, edge) => `<h2 tabindex="-1" id="wf-panel-title">Link</h2><p class="note">The second node starts after the first one is done, and reads its report.</p>
${reasonOf(linkText(view, edge))}${endPicker(view, edge, 'from', 'First')}${endPicker(view, edge, 'to', 'Second')}${view.isEditable ? '<button data-wf="delete" id="wf-delete">Delete link</button>' : ''}`;

const nodeOrWorkflow = (view, node) => node ? nodePanel(view, node) : workflowPanel(view);
export const inspectorMarkup = view =>
  view.selection?.edge ? linkPanel(view, view.selection.edge) : nodeOrWorkflow(view, nodeOf(view.graph, view.selection?.node));

const namesOf = (view, ids) => ids.map(id => titleOf(nodeOf(view.graph, id))).join(', ');
const afterText = (view, ids) => ids.length ? `Starts after ${namesOf(view, ids)}.` : 'Starts at once.';
const outlineRow = view => node => `<li>${selectButton(node)} ${esc(node.teammate || 'No teammate')}. ${esc(afterText(view, sourcesOf(view.graph, node.id)))}</li>`;
export const outlineMarkup = view => view.graph.nodes.length
  ? `<ol class="wf-outline">${columnsOf(view.graph).flat().map(outlineRow(view)).join('')}</ol>` : emptyState('No node yet.');

const keyRow = ([key, text]) => `<dt><kbd>${key}</kbd></dt><dd>${text}</dd>`;
export const KEYS_MARKUP = `<dl class="help-list">${KEYS.map(keyRow).join('')}</dl>`;

const dialog = (heading, text, buttons) => `<div class="stack"><h2>${heading}</h2><p>${text}</p><div class="dialog-actions">${buttons}</div></div>`;
export const LEAVE_MARKUP = dialog('Save your changes first?', 'This workflow has changes that are not saved.',
  '<button data-close="modal">Keep editing</button><button data-action="wf-leave-discard">Discard changes</button><button class="primary" data-action="wf-leave-save">Save and leave</button>');
export const deleteMarkup = name => dialog(`Delete ${esc(name)}?`, 'The file is removed from this computer. You cannot undo this.',
  '<button data-close="modal">Keep it</button><button class="primary" data-action="wf-delete-now">Delete workflow</button>');
