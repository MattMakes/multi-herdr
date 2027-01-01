import { esc } from '../../format.js';
import { columnsOf } from '../../canvas/layout.js';
import { afterText, factLine, factsOf, numbered, plural, sentence, workLines } from './cards.js';
import { LIMITS } from './graph.js';
import { kindOf } from './kinds.js';

const actions = (keepId, submitId, text, isOff) =>
  `<div class="dialog-actions"><button type="button" data-close="modal" id="${keepId}">Cancel</button><button class="primary" id="${submitId}"${isOff ? ' disabled' : ''}>${text}</button></div>`;
const nameField = (id, label, value, extra = '') =>
  `<label for="${id}">${label}<input id="${id}" name="name" maxlength="${LIMITS.name}" autocomplete="off" value="${esc(value)}" aria-describedby="${id}-error"${extra}></label><p class="form-error" id="${id}-error" role="alert" hidden></p>`;

export const copyDialog = ({ from, source, name }) =>
  `<form data-action="wf-copy-now" data-from="${esc(from)}" id="wf-copy-form"><h2>Make a copy of ${esc(source)}</h2><p class="note">The copy opens for editing. The original stays as it is.</p>
${nameField('wf-copy-name', 'Name of the copy', name)}${actions('wf-copy-cancel', 'wf-copy-now', 'Make the copy')}</form>`;

export const IMPORT_DIALOG = `<form data-action="wf-import-now" id="wf-import-form"><h2>Import a workflow</h2>
<label class="wf-drop" for="wf-import-file"><span>Choose a workflow file, or drop it here</span><input type="file" id="wf-import-file" accept=".json,application/json" data-action="wf-import-file"></label>
<label for="wf-import-text">Or paste the JSON<textarea id="wf-import-text" rows="6" spellcheck="false" data-action="wf-import-text" aria-describedby="wf-import-status"></textarea></label>
<p class="note" id="wf-import-status" role="status"></p><div id="wf-import-result"></div>
${nameField('wf-import-name', 'Name of the workflow', '', ' data-action="wf-import-name" disabled')}${actions('wf-import-cancel', 'wf-import-now', 'Import', true)}</form>`;

const escapeInJson = char => `\\u${char.charCodeAt(0).toString(16).toUpperCase().padStart(4, '0')}`;
export const leftToRight = text => text.replace(/\p{Bidi_Control}/gu, escapeInJson);

const jsonNote = refusal => refusal
  ? `The browser refused the clipboard: ${esc(sentence(refusal))} The text below is selected. Press ⌘C or Ctrl+C.` : 'This text is on your clipboard now.';
export const jsonDialog = ({ text, refusal }) =>
  `<div class="stack"><h2>${refusal ? 'Copy the JSON by hand' : 'Copied the JSON'}</h2><p id="wf-json-note">${jsonNote(refusal)}</p>
<textarea id="wf-json" class="wf-json" rows="12" readonly aria-label="JSON of the workflow" aria-describedby="wf-json-note">${esc(leftToRight(text))}</textarea><div class="dialog-actions"><button data-close="modal" id="wf-json-close">Close</button></div></div>`;

const codeOf = char => `[U+${char.codePointAt(0).toString(16).toUpperCase().padStart(4, '0')}]`;
const shown = text => esc(String(text ?? '').replace(/\p{Cf}/gu, codeOf));

const placeOf = ({ node }) => node ? `<strong>Step ${shown(node)}:</strong> ` : '';
const problemItem = problem => `<li>${placeOf(problem)}${shown(sentence(problem.text))}</li>`;
const problemItems = problems => `<ul class="wf-problem-list">${problems.map(problemItem).join('')}</ul>`;
export const refusalMarkup = problems => `<section class="wf-refusal"><h3>Repair this first</h3>${problemItems(problems)}</section>`;

const originOf = (graph, list) => list.find(({ id }) => id === graph.fork_of)?.name ?? graph.fork_of;
const originNote = (graph, list) => graph.fork_of
  ? `<p class="note">Copy of ${shown(originOf(graph, list))}. The rules, checks and gates come from the built-in workflow of your horch, not from this file.</p>` : '';
const draftNote = problems => problems.length ? `<section class="wf-draft"><h3>It imports as a draft</h3><p class="note">The orchestrator does not offer it until these problems are gone.</p>${problemItems(problems)}</section>` : '';
const hintNote = hints => hints.length ? `<section><h3>Hints</h3>${problemItems(hints)}</section>` : '';
const textBlock = text => text ? `<p class="wf-their-text">${shown(text)}</p>` : '<p class="note">No instructions.</p>';
const NO_CHOICES = { choices: new Map() };
const THEIR_WORK = {
  step: node => ({ lines: workLines(NO_CHOICES, node), texts: [node.instructions] }),
  orchestrator: node => ({ lines: ['the orchestrator does this step'], texts: [node.orchestrator.prompt] }),
  team: node => {
    const [, ...lines] = workLines(NO_CHOICES, node);
    const { goal, planner, combine } = node.team;
    return { lines, texts: [goal, planner.prompt, planner.instructions, combine?.instructions].filter(Boolean) };
  }
};
const noteLine = text => `<p class="note">${shown(text)}</p>`;
function previewRow(graph, node) {
  const { lines, texts } = THEIR_WORK[kindOf(node)](node);
  const work = [...lines, afterText(graph, node)].map(sentence).join(' ');
  return `<li><strong>${shown(numbered(node))}</strong>${noteLine(work)}${factsOf(node).map(factLine).map(noteLine).join('')}${texts.map(textBlock).join('')}</li>`;
}
const previewNode = graph => node => previewRow(graph, node);

export const previewMarkup = ({ graph, problems, hints }, list) =>
  `<section class="wf-preview"><h3>${shown(graph.name)}</h3><p class="wf-warning">Agents will follow this text. Read all of it, and import it only when you trust it.</p>
<p>${shown(graph.description || 'No text for “When to use it”.')}</p>${originNote(graph, list)}${draftNote(problems)}${hintNote(hints)}<ol class="wf-preview-nodes">${columnsOf(graph).flat().map(previewNode(graph)).join('')}</ol></section>`;

const sizeText = graph => `${plural(graph.nodes.length, 'step')}, ${plural(graph.edges.length, 'link')}`;
export const readyText = ({ graph, problems }) => problems.length
  ? `The text is correct: ${sizeText(graph)}. It has ${plural(problems.length, 'problem')}, so it imports as a draft.` : `The text is correct: ${sizeText(graph)}. Nothing is saved yet.`;
export const refusedText = problems => `The text cannot be imported: ${plural(problems.length, 'problem')}.`;
