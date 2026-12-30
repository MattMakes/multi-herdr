import { emptyState, esc, title } from '../../format.js';
import { columnsOf, sourcesOf, targetsOf } from '../../canvas/layout.js';
import { iconMarkup } from '../../canvas/markup.js';
import { afterText, chooseFirst, factLine, factsOf, linkText, nextText, numbered, options, plannedTeams, plural, sentence, workLines } from './cards.js';
import { LIMITS, nodeOf, refusalOf } from './graph.js';
import { canRedo, canUndo } from './history.js';
import { kindOf, skillsOf, titleOf } from './kinds.js';
import { categoryOf, linkedTeammates, otherTeammates, skillColor, skillOf } from './parts.js';
import { choiceFacts, choicePanel } from './runs-panel.js';

const READ_ONLY = 'This page only reads now. Run <code>horch telemetry open</code> in a terminal to open it for writing.';
const NOT_WRITABLE = 'This page only reads now, so it cannot make a workflow. See the note above the canvas.';
const BUILT_IN = 'Built-in. Make a copy to change it.';
const USE_RULE = 'Required. The orchestrator uses it to find the workflow.';
const STATES = {
  saving: ['cooling', 'Saving…'], conflict: ['exhausted', 'Conflict'], error: ['exhausted', 'Not saved'], dirty: ['tight', 'Unsaved changes'], saved: ['ok', 'Saved'], fresh: ['unknown', 'New']
};
const KEYS = [
  ['Space', 'Add a skill, the orchestrator or a team'], ['← ↑ → ↓', 'Go to the nearest node'], ['Shift + arrows', 'Move the node'],
  ['Enter', 'Go to the details of the node'], ['l', 'Go to “Add a node after” in the details of the node'], ['Delete', 'Delete the node or the link'],
  ['⌘/Ctrl + z', 'Undo. With Shift: redo'], ['⌘/Ctrl + s', 'Save'], ['f', 'Show the whole graph'], ['+ −', 'Zoom'],
  ['○', 'A ring on a wire marks a link of the skill graph. Point at the wire to read the reason.']
];
const SIGNS = [
  ['gate', 'The node waits for your approval.'], ['review', 'A reviewer checks the work of the node.'], ['condition', 'The node runs only for some answers.'],
  ['note', 'The node has instructions.'], ['hint', 'The node has a hint.'], ['problem', 'The node has a problem.']
];
const off = isOff => isOff ? ' disabled' : '';

const problemCount = workflow => workflow.problems ? `<span class="rb-tag rb-tag-bad">${plural(workflow.problems, 'problem')}</span>` : '';
const unproven = workflow => workflow.not_fired ? ' <span class="rb-tag rb-tag-warn">Not proven by a live test</span>' : '';
const useLine = ({ description }) => description ? `<span class="wf-use">${esc(description)}</span>` : '';
const SOURCES = { yours: 'Yours', 'built-in': 'Built-in' };
const isSearched = view => view.search.trim() !== '';
const sourceText = (view, { source }) => isSearched(view) ? ` · ${SOURCES[source]}` : '';
const listItem = (view, tabStop) => workflow =>
  `<li><button class="rb-run" id="wf-open-${esc(workflow.id)}" data-wf="open" data-id="${esc(workflow.id)}" tabindex="${workflow.id === tabStop ? 0 : -1}" aria-pressed="${workflow.id === view.id}"><strong>${esc(workflow.name)}</strong><span class="rb-run-headline">${plural(workflow.nodes, 'node')}${sourceText(view, workflow)} ${problemCount(workflow)}${unproven(workflow)}</span>${useLine(workflow)}</button></li>`;
const hasText = (workflow, text) => `${workflow.name} ${workflow.description}`.toLowerCase().includes(text.trim().toLowerCase());
const matching = view => workflow => view.ranked.includes(workflow.id) || hasText(workflow, view.search);
const rankOf = (view, { id }) => view.ranked.includes(id) ? view.ranked.indexOf(id) : view.ranked.length;
const byRank = view => (a, b) => rankOf(view, a) - rankOf(view, b);
const resultGroup = view => ({ heading: 'Results', none: 'No match.', rows: view.list.filter(matching(view)).sort(byRank(view)) });
const GROUPS = [{ source: 'yours', none: 'You have no workflow yet.' }, { source: 'built-in', none: 'No built-in workflow.' }];
const sourceGroup = view => ({ source, none }) => ({ heading: SOURCES[source], none, rows: view.list.filter(workflow => workflow.source === source) });
const groupsOf = view => isSearched(view) ? [resultGroup(view)] : GROUPS.map(sourceGroup(view));
const listItems = (view, { rows, none }, tabStop) => rows.length
  ? `<ul class="rb-runs">${rows.map(listItem(view, tabStop)).join('')}</ul>` : emptyState(none);
const listGroup = (view, tabStop) => group => `<section class="rb-ws"><h2>${group.heading}</h2>${listItems(view, group, tabStop)}</section>`;
const isOpenIn = view => workflow => workflow.id === view.id;
export function listMarkup(view) {
  const groups = groupsOf(view);
  const rows = groups.flatMap(group => group.rows);
  const tabStop = (rows.find(isOpenIn(view)) ?? rows[0])?.id;
  return groups.map(listGroup(view, tabStop)).join('');
}

const nameOf = view => view.graph.name.trim() || 'New workflow';
export const chooserMarkup = view =>
  `<button class="wf-chooser" data-wf="list" id="wf-list" aria-expanded="${view.isListOpen}" aria-controls="wf-list-body"><span>Workflow</span><strong>${esc(nameOf(view))}</strong><svg viewBox="0 0 16 16" aria-hidden="true"><path d="m3 6 5 5 5-5"/></svg></button>`;
const startButton = (view, id, action, text) => `<button data-wf="${action}" id="${id}"${view.isWritable ? '' : ' disabled aria-describedby="wf-new-reason"'}>${text}</button>`;
export const startMarkup = view =>
  `<div class="wf-start">${startButton(view, 'wf-new', 'new', 'New workflow')}${startButton(view, 'wf-import-open', 'import', 'Import')}</div>${view.isWritable ? '' : `<p class="note" id="wf-new-reason">${NOT_WRITABLE}</p>`}`;

const countText = (entries, word) => entries.length ? plural(entries.length, word) : '';
const notesText = view => [countText(view.problems, 'problem'), countText(view.hints, 'hint')].filter(Boolean).join(', ');
const problemsButton = text => `<button class="state state-tight text-button" data-wf="problems" id="wf-problems">${text}</button>`;
const hasNotes = view => view.status === 'idle' && !view.isDirty && notesText(view) !== '';
const savedText = view => view.problems.length ? 'Saved as a draft' : 'Saved';
const cleanState = view => view.id ? 'saved' : 'fresh';
const quietState = view => view.isDirty ? 'dirty' : cleanState(view);
function stateText(view) {
  const [color, text] = STATES[view.status === 'idle' ? quietState(view) : view.status];
  return `<span class="state state-${color}">${text}</span>`;
}
const editState = view => hasNotes(view) ? problemsButton(`${savedText(view)}, ${notesText(view)}`) : stateText(view);
const readState = view => `<span class="state">Read only</span>${view.isBuiltIn ? `<span class="note">${BUILT_IN}</span>` : ''}${notesText(view) ? problemsButton(`${view.problems.length ? 'Draft, ' : ''}${notesText(view)}`) : ''}`;
const noticeText = view => view.notice ? `<span class="wf-notice">${esc(view.notice)}</span>` : '';
export const stateMarkup = view => `${view.isEditable ? editState(view) : readState(view)}${noticeText(view)}`;
export const titleMarkup = view => `<h1 title="${esc(view.graph.name)}">${esc(nameOf(view))}</h1>`;

const isAboutShown = view => view.isAboutOpen && !view.selection;
const aboutButton = view => `<button class="wf-about-button" data-wf="about" id="wf-about" aria-pressed="${isAboutShown(view)}">Details</button>`;
const editTools = view => `<button data-wf="undo" id="wf-undo"${off(!canUndo(view.history))}>Undo</button><button data-wf="redo" id="wf-redo"${off(!canRedo(view.history))}>Redo</button><button data-wf="add" id="wf-add">Add</button><button class="primary" data-wf="save" id="wf-save"${off(!view.isDirty || view.status === 'saving')}>Save</button>`;
const copyButton = view => `<button${view.isBuiltIn ? ' class="primary"' : ''} data-wf="copy" id="wf-copy"${view.isWritable ? '' : ' disabled aria-describedby="wf-read-only"'}>Make a copy</button>`;
const shareTools = view => `${copyButton(view)}<button data-wf="export" id="wf-export">Export JSON</button><button data-wf="copy-json" id="wf-copy-json">Copy JSON</button>`;
export const toolbarMarkup = view => `${view.isEditable ? editTools(view) : ''}${view.id ? shareTools(view) : ''}${aboutButton(view)}`;

const banner = (text, extra = '') => `<div class="override-banner wf-banner">${text}${extra}</div>`;
const CONFLICT = banner('<p role="alert">This workflow changed on disk after you opened it. Your changes are still here.</p>',
  '<div class="lineup"><button data-wf="theirs" id="wf-theirs">Open the version on disk</button><button data-wf="overwrite" id="wf-overwrite">Replace it with mine</button></div>');
const FAILURES = { conflict: () => CONFLICT, error: view => view.field ? '' : banner(`<p class="form-error" role="alert">${esc(view.message)}</p>`) };
export const bannerMarkup = view => `${view.isWritable ? '' : banner(`<p id="wf-read-only">${READ_ONLY}</p>`)}${FAILURES[view.status]?.(view) ?? ''}`;

const panelHead = text => `<div class="wf-panel-head"><h2 tabindex="-1" id="wf-panel-title">${text}</h2><button class="text-button" data-wf="close" id="wf-close" aria-label="Close the details">Close</button></div>`;
const factOf = (name, text) => `<section><h3>${name}</h3><p class="wf-fact">${esc(text || 'None')}</p></section>`;
const nameError = view => view.field === 'name' ? `<p class="form-error" id="wf-name-error" role="alert">${esc(view.message)}</p>` : '';
const nameInvalid = view => view.field === 'name' ? ' aria-invalid="true" aria-describedby="wf-name-error"' : '';
const selectButton = (place, node) => `<button class="text-button" id="wf-${place}-${esc(node.id)}" data-wf="select" data-id="${esc(node.id)}">${esc(numbered(node))}</button>`;
const entryTarget = (view, place, entry) => nodeOf(view.graph, entry.node) ? selectButton(place, nodeOf(view.graph, entry.node)) : '';
const entryRow = (view, place) => (entry, index) => `<li>${entryTarget(view, `${place}-${index}`, entry)}<span>${esc(sentence(entry.text))}</span></li>`;
const entryList = (view, entries, place, title, note) => entries.length
  ? `<section class="wf-entries"><h3>${title}</h3><p class="note">${note}</p><ul class="flow-list">${entries.map(entryRow(view, place)).join('')}</ul></section>` : '';
const problemList = view => entryList(view, view.problems, 'problem', 'Problems', 'The orchestrator does not offer this workflow until they are gone.');
const hintList = view => entryList(view, view.hints, 'hint', 'Hints at the last save', 'The workflow also runs with them.');
const deleteWorkflow = view => view.isEditable && view.id ? '<button data-wf="ask-delete" id="wf-ask-delete">Delete workflow</button>' : '';

const originName = view => view.list.find(({ id }) => id === view.graph.fork_of)?.name ?? view.graph.fork_of;
const originLine = view => view.graph.fork_of
  ? `<section><h3>Copy of ${esc(originName(view))}</h3><p class="note">Rules, checks, gates, reviews and questions come from it, also after an update of horch.</p><button class="text-button" data-wf="open" id="wf-origin" data-id="${esc(view.graph.fork_of)}">Open the original</button></section>` : '';

const workflowFields = view => `<label for="wf-name">Name<input id="wf-name" data-field="name" maxlength="${LIMITS.name}" autocomplete="off" value="${esc(view.graph.name)}"${nameInvalid(view)}></label>${nameError(view)}
<label for="wf-description">When to use it<span id="wf-description-rule">${USE_RULE}</span><textarea id="wf-description" data-field="description" rows="4" maxlength="${LIMITS.description}" aria-required="true" aria-describedby="wf-description-rule">${esc(view.graph.description)}</textarea></label>`;
const workflowFacts = view => factOf('Name', view.graph.name) + factOf('When to use it', view.graph.description);
const workflowPanel = view => `${panelHead('Workflow')}${view.isEditable ? workflowFields(view) : workflowFacts(view)}
<p class="note">${plural(view.graph.nodes.length, 'node')}, ${plural(view.graph.edges.length, 'link')}</p>${originLine(view)}${problemList(view)}${hintList(view)}${deleteWorkflow(view)}`;

const SIDES = {
  in: { ids: sourcesOf, title: 'Starts after', add: 'Add a node before', pair: (node, other) => [other, node] },
  out: { ids: targetsOf, title: 'Leads to', add: 'Add a node after', pair: (node, other) => [node, other] }
};
const linkName = (view, [from, to]) => `from ${numbered(nodeOf(view.graph, from))} to ${numbered(nodeOf(view.graph, to))}`;
const unlinkButton = (view, place, [from, to]) =>
  `<button class="text-button" id="wf-${place}-${esc(from)}-${esc(to)}" data-wf="unlink" data-from="${esc(from)}" data-to="${esc(to)}" aria-label="Remove the link ${esc(linkName(view, [from, to]))}">Remove</button>`;
const linkRow = (view, node, side) => id =>
  `<li>${selectButton(`go-${side}`, nodeOf(view.graph, id))}${view.isEditable ? unlinkButton(view, 'unlink', SIDES[side].pair(node.id, id)) : ''}</li>`;
const nodeOption = selected => node => `<option value="${esc(node.id)}"${node.id === selected ? ' selected' : ''}>${esc(numbered(node))}</option>`;
const linkable = (view, node, side) => view.graph.nodes.filter(other => !refusalOf(view.graph, ...SIDES[side].pair(node.id, other.id)));
const linkPicker = (view, node, side) =>
  `<select id="wf-link-${side}" data-field="link-${side}" aria-label="${SIDES[side].add} ${esc(numbered(node))}"><option value="">${SIDES[side].add}</option>${linkable(view, node, side).map(nodeOption()).join('')}</select>`;
const linkSection = (view, node, side) => {
  const ids = SIDES[side].ids(view.graph, node.id);
  return `<section><h3>${SIDES[side].title}</h3>${ids.length ? `<ul class="flow-list">${ids.map(linkRow(view, node, side)).join('')}</ul>` : emptyState('No node.')}${view.isEditable ? linkPicker(view, node, side) : ''}</section>`;
};

function teammateSelect(view, node) {
  const linked = linkedTeammates(view.parts, view.known, node.skill);
  const others = otherTeammates(view.parts, linked);
  return `<label for="wf-teammate">Teammate<select id="wf-teammate" data-field="teammate" data-of="${esc(node.id)}" aria-label="Teammate of ${esc(numbered(node))}, in the details">${chooseFirst(node)}<optgroup label="Links this skill">${options(linked, node.teammate)}</optgroup><optgroup label="Other teammates">${options(others, node.teammate)}</optgroup></select></label>`;
}
const teammateButton = node => node.teammate ? `<button class="text-button" data-wf="teammate" id="wf-show-teammate" data-id="${esc(node.teammate)}">Open ${esc(node.teammate)}</button>` : '';
const teammateField = (view, node) => `<div>${view.isEditable ? teammateSelect(view, node) : '<h3>Teammate</h3>'}${teammateButton(node)}</div>`;

const allMates = (view, skill) => {
  const linked = linkedTeammates(view.parts, view.known, skill);
  return [...linked, ...otherTeammates(view.parts, linked)];
};
const placeOf = node => ({ of: node.id, role: '', name: numbered(node) });
const choiceSection = (view, node) => view.isEditable ? choicePanel(view, placeOf(node), node, allMates(view, node.skill)) : choiceFacts(view, node);

const entryTexts = (entries, node, className) => entries.filter(entry => entry.node === node.id).map(entry => `<p class="${className}">${esc(sentence(entry.text))}</p>`).join('');
const problemTexts = (view, node) => entryTexts(view.problems, node, 'form-error');
const openSkill = id => `<button class="text-button" data-wf="skill" id="wf-show-skill-${esc(id)}" data-id="${esc(id)}">Open ${esc(id)}</button>`;
const canDrop = (view, node) => view.isEditable && skillsOf(node).length > 1;
const dropSkill = (view, node, id) => canDrop(view, node)
  ? `<button class="text-button" data-wf="drop-skill" id="wf-drop-skill-${esc(id)}" data-of="${esc(node.id)}" data-id="${esc(id)}" aria-label="Remove the skill ${esc(id)} from ${esc(numbered(node))}">Remove</button>` : '';
const knownSkill = (view, node, { id, description }) => `<div><p class="note wf-about">${esc(description)}</p><div class="wf-skill-line">${openSkill(id)}${dropSkill(view, node, id)}</div></div>`;
const unknownText = (view, node, id) => problemTexts(view, node) ? '' : `<p class="note">This horch does not know the skill ${esc(id)}.</p>`;
const unknownSkill = (view, node, id) => `${unknownText(view, node, id)}${dropSkill(view, node, id)}`;
const about = (view, node) => id => skillOf(view.parts, id) ? knownSkill(view, node, skillOf(view.parts, id)) : unknownSkill(view, node, id);
const canGrow = (view, node) => view.isEditable && skillsOf(node).length < LIMITS.skills;
const growButton = (view, node) => canGrow(view, node)
  ? `<button data-wf="grow" id="wf-add-to-node" data-id="${esc(node.id)}" aria-label="Add a skill to this node, ${esc(numbered(node))}">Add a skill to this node</button>` : '';
const skillSection = (view, node) => `<section class="wf-skills"><h3>${skillsOf(node).length > 1 ? 'Skills' : 'Skill'}</h3>${skillsOf(node).map(about(view, node)).join('')}${growButton(view, node)}</section>`;
const categoryLine = (view, id) => categoryOf(view.parts, id)
  ? `<p class="note"><i class="swatch ${skillColor(view.parts, id)}"></i>Category: ${esc(title(categoryOf(view.parts, id)))}</p>` : '';
const nodeHints = texts => texts ? `<section class="wf-hints"><h3>Hints</h3>${texts}</section>` : '';

const FIXED_NOTE = 'You can change the teammate, the model, the skills, the instructions and the links. The other parts come from the original.';
const fixedNote = (view, node) => view.isEditable && node.phase ? `<p class="note">${FIXED_NOTE}</p>` : '';
const factSection = ({ kind, heading, text }) => `<section class="wf-sign"><h3>${iconMarkup(kind)}${heading}</h3><p class="wf-fact">${esc(text)}</p></section>`;
const LONG_FACTS = [['Goal', 'goal'], ['Rule', 'rule'], ['Done when', 'done_when']];
const longFacts = node => LONG_FACTS.filter(([, key]) => node[key]).map(([heading, key]) => factOf(heading, node[key])).join('');

const ADDED_RULE = 'The agent gets this text after the rule of the original.';
const addedRule = node => node.phase ? `<span id="wf-instructions-rule">${ADDED_RULE}</span>` : '';
const instructionsField = node => `<label for="wf-instructions">Instructions${addedRule(node)}<textarea id="wf-instructions" data-field="instructions" data-of="${esc(node.id)}" rows="5" maxlength="${LIMITS.instructions}" aria-label="Instructions for ${esc(numbered(node))}"${node.phase ? ' aria-describedby="wf-instructions-rule"' : ''}>${esc(node.instructions)}</textarea></label>`;
const instructionsFact = (view, node) => view.isBuiltIn ? '' : factOf('Instructions', node.instructions);
const nodeDelete = (view, node) => view.isEditable ? `<button data-wf="delete" id="wf-delete" aria-label="Delete node ${esc(numbered(node))}">Delete node</button>` : '';
const nodeNotes = (view, node) => `<div id="wf-problem-texts">${problemTexts(view, node)}</div>${nodeHints(entryTexts(view.hints, node, 'note'))}${fixedNote(view, node)}${factsOf(node).map(factSection).join('')}`;
const linkSections = (view, node) => linkSection(view, node, 'in') + linkSection(view, node, 'out');
const stepPanel = (view, node) => `${panelHead(esc(titleOf(node)))}${categoryLine(view, skillsOf(node)[0])}
${nodeNotes(view, node)}
${teammateField(view, node)}${choiceSection(view, node)}${skillSection(view, node)}
${view.isEditable ? instructionsField(node) : instructionsFact(view, node)}
${linkSections(view, node)}${longFacts(node)}${nodeDelete(view, node)}`;

const requiredText = ({ of, field, label, rule, value, rows }) =>
  `<label for="wf-${field}">${label}<span id="wf-${field}-rule">${rule}</span><textarea id="wf-${field}" data-field="${field}" data-of="${esc(of)}" rows="${rows}" maxlength="${LIMITS.prompt}" aria-required="true" aria-describedby="wf-${field}-rule">${esc(value)}</textarea></label>`;
const ORCHESTRATOR_NOTE = 'The orchestrator does this step itself. No worker starts. The next steps wait until it is done.';
const promptField = ({ id, orchestrator: { prompt } }) =>
  requiredText({ of: id, field: 'prompt', label: 'Prompt', rule: 'Required. It gets this text and the reports.', value: prompt, rows: 7 });
const tasksLine = ({ team: { goal } }) => `Tasks for the team “${goal.trim() || 'no goal yet'}”.`;
function passedOn(view, node) {
  const teams = plannedTeams(view.graph, node);
  const isOnlyTasks = teams.length > 0 && teams.length === targetsOf(view.graph, node.id).length;
  return [...teams.map(tasksLine), ...isOnlyTasks ? [] : ['A decision with reasons. The next steps read it.']];
}
const noteLine = text => `<p class="note">${esc(text)}</p>`;
const orchestratorPanel = (view, node) => `${panelHead('Orchestrator')}${noteLine(ORCHESTRATOR_NOTE)}${nodeNotes(view, node)}
${view.isEditable ? promptField(node) : factOf('Prompt', node.orchestrator.prompt)}
<section class="wf-choice"><h3>What it passes on</h3>${passedOn(view, node).map(noteLine).join('')}${noteLine('To let it plan the work of a team, link a team after it.')}</section>
${noteLine('This step is not your approval. A gate still asks you.')}${linkSections(view, node)}${nodeDelete(view, node)}`;

const PANELS = { step: stepPanel, orchestrator: orchestratorPanel };
const nodePanel = (view, node) => PANELS[kindOf(node)](view, node);

const endPicker = (view, edge, end, label) =>
  `<label for="wf-end-${end}">${label}<select id="wf-end-${end}" data-field="end-${end}">${view.graph.nodes.map(nodeOption(edge[end])).join('')}</select></label>`;
const endField = (view, edge, end, label) => view.isEditable ? endPicker(view, edge, end, label) : factOf(label, numbered(nodeOf(view.graph, edge[end])));
const reasonOf = text => text ? `<section><h3>In the skill graph</h3><p class="note">${esc(text)}</p></section>` : '';
const linkDelete = (view, { from, to }) => view.isEditable ? `<button data-wf="delete" id="wf-delete" aria-label="Delete link ${esc(linkName(view, [from, to]))}">Delete link</button>` : '';
const linkPanel = (view, edge) => `${panelHead('Link')}<p class="note">The second node starts after the first one is done, and reads its report.</p>
${reasonOf(linkText(view, edge))}${endField(view, edge, 'from', 'First')}${endField(view, edge, 'to', 'Second')}${linkDelete(view, edge)}`;

const nodeOrWorkflow = (view, node) => node ? nodePanel(view, node) : workflowPanel(view);
export const inspectorMarkup = view =>
  view.selection?.edge ? linkPanel(view, view.selection.edge) : nodeOrWorkflow(view, nodeOf(view.graph, view.selection?.node));

const textButton = (action, id, data, label, text) => `<button class="text-button" data-wf="${action}" id="${esc(id)}" ${data} aria-label="${esc(label)}">${esc(text)}</button>`;
const ofNode = ({ id }) => `data-id="${esc(id)}"`;
const nodeTools = node => textButton('add-after', `wf-text-add-${node.id}`, ofNode(node), `Add after ${numbered(node)}`, 'Add after')
  + textButton('remove', `wf-text-delete-${node.id}`, ofNode(node), `Delete ${numbered(node)}`, 'Delete');
const line = text => `<p>${esc(sentence(text))}</p>`;
const addedLine = (view, node) => node.instructions && !view.isBuiltIn ? line(`Instructions: ${node.instructions}`) : '';
const nodeLines = (view, node) => [...workLines(view, node), afterText(view.graph, node), nextText(view.graph, node), ...factsOf(node).map(factLine)].map(line).join('');
const outlineRow = view => node =>
  `<li>${textButton('edit', `wf-text-${node.id}`, ofNode(node), `Details of ${numbered(node)}`, numbered(node))}${nodeLines(view, node)}${addedLine(view, node)}${problemTexts(view, node)}${view.isEditable ? `<div class="wf-text-tools">${nodeTools(node)}</div>` : ''}</li>`;

const ofLink = ({ from, to }) => `data-from="${esc(from)}" data-to="${esc(to)}"`;
const linkItem = view => edge => {
  const name = linkName(view, [edge.from, edge.to]);
  const [from, to] = [nodeOf(view.graph, edge.from), nodeOf(view.graph, edge.to)].map(numbered);
  return `<li>${textButton('edit-link', `wf-text-link-${edge.from}-${edge.to}`, ofLink(edge), `Details of the link ${name}`, `${from} → ${to}`)}${view.isEditable ? unlinkButton(view, 'text-unlink', [edge.from, edge.to]) : ''}</li>`;
};
const linkList = view => view.graph.edges.length ? `<h3>Links</h3><ul class="flow-list">${view.graph.edges.map(linkItem(view)).join('')}</ul>` : '';
export const outlineMarkup = view => view.graph.nodes.length
  ? `<div class="wf-outline"><ol>${columnsOf(view.graph).flat().map(outlineRow(view)).join('')}</ol>${linkList(view)}</div>` : emptyState('No node yet.');

const keyRow = ([key, text]) => `<dt><kbd>${key}</kbd></dt><dd>${text}</dd>`;
const signRow = ([kind, text]) => `<dt class="wf-sign-key cv-mark-${kind}">${iconMarkup(kind)}</dt><dd>${text}</dd>`;
export const KEYS_MARKUP = `<dl class="help-list">${KEYS.map(keyRow).join('')}${SIGNS.map(signRow).join('')}</dl>`;

const dialog = (heading, text, buttons) => `<div class="stack"><h2>${heading}</h2><p>${text}</p><div class="dialog-actions">${buttons}</div></div>`;
export const LEAVE_MARKUP = dialog('Save your changes first?', 'This workflow has changes that are not saved.',
  '<button data-close="modal" id="wf-leave-keep">Keep editing</button><button data-action="wf-leave-discard" id="wf-leave-discard">Discard changes</button><button class="primary" data-action="wf-leave-save" id="wf-leave-save">Save and leave</button>');
export const deleteMarkup = name => dialog(`Delete ${esc(name)}?`, 'The file is removed from this computer. You cannot undo this.',
  '<button data-close="modal" id="wf-delete-keep">Keep it</button><button class="primary" data-action="wf-delete-now" id="wf-delete-now">Delete workflow</button>');
