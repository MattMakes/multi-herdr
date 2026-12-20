import { blocks, headings } from './doc.js';
import { esc, inline, prose } from './escape.js';
import {
  DOC_STEP,
  SEND_TITLE,
  choice,
  collect,
  decisionsOf,
  itemKey,
  itemValue,
  listsOf,
  noted,
  optionsOf,
  readCount,
  sendState
} from './state.js';

const plural = (count, word) => `${count} ${word}${count === 1 ? '' : 's'}`;

const lineLabel = (a, b) => (b > a ? `lines ${a} to ${b}` : `line ${a}`);

const addButton = (a, b) =>
  `<button type="button" class="add" data-add="${a}" data-end="${b}" aria-label="Comment on ${lineLabel(a, b)}" title="Comment on this">+</button>`;

const KINDS = [['change', 'Change this'], ['question', 'Question'], ['delete', 'Remove this']];

const kindOption = selected => ([value, label]) => `<option value="${value}"${selected === value ? ' selected' : ''}>${label}</option>`;

export function noteHtml(draft, line) {
  const note = draft.lines[line];
  if (!note) return '';
  const label = lineLabel(line, note.end ?? line);
  return `<div class="inl"><div class="row"><label>${label[0].toUpperCase()}${label.slice(1)} <select data-lk="${line}">${KINDS.map(kindOption(note.kind)).join('')}</select></label><button type="button" class="btn" data-ldel="${line}">Discard</button></div><textarea data-lt="${line}" aria-label="Comment on ${label}">${esc(note.text)}</textarea></div>`;
}

const INDENT_STEPS = 4;
const indentClass = spaces => `ind-${Math.min(INDENT_STEPS, Math.floor(spaces / 2))}`;

const headingHtml = block => {
  const level = Math.min(6, Math.max(3, block.depth + 1));
  return `<h${level} id="L${block.a}">${inline(block.text)}</h${level}>`;
};

const cellHtml = tag => cell => `<${tag}>${inline(cell)}</${tag}>`;

const headRow = row => `<tr>${row.map(cellHtml('th')).join('')}<th></th></tr>`;

const bodyRow = draft => ([line, row]) => {
  const note = draft.lines[line] ? `<tr><td colspan="${row.length + 1}">${noteHtml(draft, line)}</td></tr>` : '';
  return `<tr id="L${line}">${row.map(cellHtml('td')).join('')}<td class="act">${addButton(line, line)}</td></tr>${note}`;
};

function tableHtml(block, draft) {
  const head = block.head && block.rows.length ? headRow(block.rows[0][1]) : '';
  const rows = block.head ? block.rows.slice(1) : block.rows;
  return `<div class="tbl"><table>${head}${rows.map(bodyRow(draft)).join('')}</table></div>`;
}

const LEAF = {
  code: block => `<pre><code>${esc(block.text)}</code></pre>`,
  item: block => `<div class="li ${indentClass(block.indent)}"><p>${inline(block.text)}</p></div>`,
  paragraph: block => `<p>${inline(block.text)}</p>`
};

const leafHtml = (block, draft) => `<div class="blk" id="L${block.a}">${LEAF[block.kind](block)}${addButton(block.a, block.b)}</div>${noteHtml(draft, block.a)}`;

const BLOCK_HTML = new Map([
  ['heading', headingHtml],
  ['table', tableHtml]
]);

const blockHtml = draft => block => (BLOCK_HTML.get(block.kind) ?? leafHtml)(block, draft);

export const documentHtml = (model, draft, range) => blocks(model.lines, range).map(blockHtml(draft)).join('');

const textBlock = block => (typeof block === 'string' ? { prose: block } : block ?? {});

const BODY = [
  ['before', block => `<div class="ba"><div><b>Today</b>${prose(block.before)}</div><div><b>After</b>${prose(block.after)}</div></div>`],
  ['code', block => `<pre><code>${esc(block.code)}</code></pre>`],
  ['prose', block => prose(block.prose)]
];

const hasKey = block => ([key]) => key in block;

const bodyBlock = raw => {
  const block = textBlock(raw);
  const match = BODY.find(hasKey(block));
  return match ? match[1](block) : '';
};

export const bodyHtml = step => (Array.isArray(step.body) ? step.body : [step.body]).filter(Boolean).map(bodyBlock).join('');

const optionHtml = (decision, current) => option =>
  `<label class="opt"><input type="radio" name="d-${esc(decision.id)}" data-pick="${esc(decision.id)}" value="${esc(option.id)}"${current === option.id ? ' checked' : ''}><span><strong>${esc(option.label)}${option.recommended ? ' <span class="rec">Recommended</span>' : ''}</strong>${option.summary ? `<small>${esc(option.summary)}</small>` : ''}</span></label>`;

export function decisionHtml(decision, draft) {
  const why = decision.why ? `<p class="why">${esc(decision.why)}</p>` : '';
  const made = choice(decision, draft);
  const current = made.picked ? made.option.id : null;
  return `<fieldset><legend>${esc(decision.title)}</legend>${why}${optionsOf(decision).map(optionHtml(decision, current)).join('')}</fieldset>`;
}

const usedBy = item => (Array.isArray(item.used_by) ? item.used_by : []);

function checkItem(list, item, draft) {
  const key = itemKey(list, item);
  const value = itemValue(draft, list, item);
  const users = usedBy(item);
  const alert = value === 'drop' && users.length ? `<span class="alert">Used by ${esc(users.join(', '))}.</span>` : '';
  const summary = item.summary ? `<span class="who">${inline(item.summary)}</span>` : '';
  return `<li class="${value === 'drop' ? 'off' : ''}"><input type="checkbox" id="k-${esc(key)}" data-keep="${esc(key)}"${value === 'keep' ? ' checked' : ''}><label for="k-${esc(key)}"><strong>${esc(item.label)}</strong>${summary}${alert}</label></li>`;
}

const SEGMENTS = [['keep', 'Keep'], ['later', 'Later'], ['drop', 'Drop']];

const segmentHtml = (key, value) => ([id, label]) =>
  `<label><input type="radio" name="f-${esc(key)}" data-flow="${esc(key)}" value="${id}"${value === id ? ' checked' : ''}>${label}</label>`;

function segmentItem(list, item, draft) {
  const key = itemKey(list, item);
  const value = itemValue(draft, list, item);
  const detail = item.detail
    ? `<details data-open="${esc(key)}"${draft.open[key] ? ' open' : ''}><summary class="hint">Show details</summary>${prose(item.detail)}</details>`
    : '';
  const summary = item.summary ? `<span class="hint">${inline(item.summary)}</span>` : '';
  return `<section class="wf${value === 'keep' ? '' : ' off'}"><header><div><h4>${esc(item.label)}</h4>${summary}</div><div class="seg" role="radiogroup" aria-label="${esc(item.label)}">${SEGMENTS.map(segmentHtml(key, value)).join('')}</div></header>${detail}</section>`;
}

const itemsOf = list => (Array.isArray(list.items) ? list.items : []);

const itemWith = (render, list, draft) => item => render(list, item, draft);

const segmentListHtml = (list, draft) => itemsOf(list).map(itemWith(segmentItem, list, draft)).join('');

const checkListHtml = (list, draft) => `<ul class="list">${itemsOf(list).map(itemWith(checkItem, list, draft)).join('')}</ul>`;

const LIST_HTML = new Map([['keep_later_drop', segmentListHtml]]);

export function listHtml(list, draft) {
  const title = list.title ? `<h3>${esc(list.title)}</h3>` : '';
  const body = LIST_HTML.get(list.kind) ?? checkListHtml;
  return `${title}${body(list, draft)}`;
}

const answerHtml = item =>
  item.answer ? `<strong>Orchestrator:</strong> ${esc(item.answer)}` : '<span class="hint">Sent. The answer will show up here.</span>';

const forStep = stepId => item => item.step === stepId;

const questionHtml = item => `<div class="qa"><p><strong>You asked:</strong> ${esc(item.text)}</p><p>${answerHtml(item)}</p></div>`;

export const qaHtml = (thread, stepId) => thread.filter(forStep(stepId)).map(questionHtml).join('');

function askHtml(model, draft, step) {
  const open = draft.ask[step.id] || model.thread.some(forStep(step.id));
  return `<details class="ask"${open ? ' open' : ''}><summary class="hint">Need an answer before you decide? Ask now</summary><div class="cbox"><textarea id="aq" data-ask="${esc(step.id)}" aria-label="Question for the orchestrator">${esc(draft.ask[step.id] ?? '')}</textarea><div class="row"><button type="button" class="btn" id="ask">Send question</button><span class="hint">The answer shows up on this page. You can keep going.</span></div></div></details><div id="qa">${qaHtml(model.thread, step.id)}</div>`;
}

export const sectionsHtml = (model, draft, index) => model.ranges[index].map(range => documentHtml(model, draft, range)).join('<hr>');

function exactHtml(model, draft, index) {
  if (!model.ranges[index].length) return '';
  const key = `doc:${model.steps[index].id}`;
  const open = !!draft.open[key];
  return `<details class="spec" id="spx"${open ? ' open' : ''}><summary>Exact document text for this step</summary><p class="hint">Use + to comment on a line.</p><div id="spt">${open ? sectionsHtml(model, draft, index) : ''}</div></details>`;
}

const leadHtml = step => (step.lead ? `<p class="lead">${inline(step.lead)}</p>` : '');

const decisionWith = draft => decision => decisionHtml(decision, draft);

const listWith = draft => list => listHtml(list, draft);

const choicesHtml = (step, draft) => decisionsOf(step).map(decisionWith(draft)).join('') + listsOf(step).map(listWith(draft)).join('');

const commentHtml = (step, draft) =>
  `<div class="cbox"><label for="cm">Anything to change or add?</label><textarea id="cm" data-comment="${esc(step.id)}" placeholder="Optional. Goes into your review.">${esc(draft.comment[step.id] ?? '')}</textarea></div>`;

export function stepHtml(model, draft) {
  const step = model.steps[draft.at];
  const head = `<h2>${esc(step.title)}</h2>${leadHtml(step)}${bodyHtml(step)}`;
  return `${head}${choicesHtml(step, draft)}${commentHtml(step, draft)}${askHtml(model, draft, step)}${exactHtml(model, draft, draft.at)}`;
}

const sentHtml = sent =>
  sent ? `<div class="qa"><p><strong>Round ${esc(sent.round)} was sent.</strong> The orchestrator has it and carries on in the terminal.</p></div>` : '';

const chip = (step, index) => `<button type="button" class="btn chip" data-go="${index}">${esc(step.title)}</button>`;

const unreadChip = draft => (step, index) => (draft.read[step.id] ? '' : chip(step, index));

function unreadHtml(model, draft) {
  const chips = model.steps.map(unreadChip(draft)).filter(Boolean);
  const all = '<p class="lead">You have been through every step.</p>';
  return chips.length ? `<p class="lead">You have not read ${chips.length} of ${model.steps.length} steps: ${chips.join(' ')}</p>` : all;
}

const noteWhere = note => (note.step === DOC_STEP ? `${note.step}, ${lineLabel(note.start, note.end)}` : note.step);

const noteRow = note =>
  `<div class="sum"><div><p>${esc(note.text)}</p><p class="hint">${esc(noteWhere(note))}</p></div><button type="button" class="btn" data-go="${note.go}">Edit</button></div>`;

const RECOMMENDATION = ' <span class="hint">recommendation, you picked nothing</span>';

const directionRow = direction =>
  `<div class="sum"><div><p class="hint">${esc(direction.title)}</p><p><strong>${esc(direction.answer)}</strong>${direction.picked || direction.none ? '' : RECOMMENDATION}</p></div><button type="button" class="btn" data-go="${direction.go}">Change</button></div>`;

const verdicts = hasNotes => [
  ['approve', 'Approve and start', hasNotes ? 'The orchestrator applies your changes and choices, then starts the next step. No second review.' : 'The orchestrator starts the next step.'],
  ['revise', 'Change it and show me again', 'The orchestrator applies your changes, then shows you the document again.'],
  ['stop', 'Stop here', 'Nothing starts. The orchestrator asks you first.']
];

const verdictHtml = current => ([value, label, text]) =>
  `<label class="opt"><input type="radio" name="verdict" data-verdict="${value}" value="${value}"${current === value ? ' checked' : ''}><span><strong>${label}</strong><small>${text}</small></span></label>`;

export function sendHtml(model, draft) {
  const { notes, directions } = collect(model, draft);
  const own = notes.filter(note => !note.dir);
  const comments = own.length ? own.map(noteRow).join('') : '<p>None.</p>';
  const choices = directions.length ? directions.map(directionRow).join('') : '<p>None.</p>';
  const send = sendState(model, draft);
  return `<h2>${SEND_TITLE}</h2>${sentHtml(model.sent)}${unreadHtml(model, draft)}<h3>Your comments and changes</h3>${comments}<h3>Your choices</h3>${choices}<fieldset><legend>What should happen next?</legend>${verdicts(notes.length > 0).map(verdictHtml(draft.verdict)).join('')}</fieldset><div class="row"><button type="button" class="btn main" id="submit"${send.ready ? '' : ' disabled'}>${esc(send.label)}</button><span class="hint" id="sendmsg">${esc(send.hint)}</span></div>`;
}

const olderHtml = draft =>
  draft.older
    ? `<div class="qa older"><p><strong>You have notes from an older version of this document.</strong> The document changed, so they are not attached to lines. Copy what you still need.</p><textarea readonly aria-label="Notes from the older version">${esc(draft.older)}</textarea><div class="row"><button type="button" class="btn" data-older="dismiss">Dismiss</button></div></div>`
    : '';

export const fullHtml = (model, draft) =>
  `<h2>Full document</h2><input class="find" id="find" type="search" placeholder="Find in the document" aria-label="Find in the document"><div id="full">${documentHtml(model, draft, [1, model.lines.length])}</div>`;

export function mainHtml(model, draft) {
  const walkScreen = draft.at >= model.steps.length ? sendHtml : stepHtml;
  const screen = draft.mode === 'full' ? fullHtml : walkScreen;
  return `${olderHtml(draft)}${screen(model, draft)}`;
}

const MARKS = { note: '!', ok: '✓', none: '' };

function walkItem(model, draft, index) {
  const step = model.steps[index] ?? { id: '', title: SEND_TITLE };
  const changed = index < model.steps.length && noted(model, index, draft);
  const state = changed ? 'note' : draft.read[step.id] ? 'ok' : 'none';
  const current = draft.at === index ? ' aria-current="step"' : '';
  const extra = changed ? '<span class="vh"> (has your changes)</span>' : '';
  return `<li><button type="button" data-go="${index}"${current}><span class="mark ${state}" aria-hidden="true">${MARKS[state]}</span><span>${esc(step.title)}${extra}</span></button></li>`;
}

const jumpItem = heading =>
  `<li><button type="button" class="${heading.depth === 2 ? 'h2' : 'h3'}" data-jump="${heading.line}"><span>${inline(heading.text)}</span></button></li>`;

const jumpNav = model => ({ className: 'nav sub', html: headings(model.lines).map(jumpItem).join('') });

const walkItemOf = (model, draft) => (_, index) => walkItem(model, draft, index);

const walkNav = (model, draft) => ({ className: 'nav walk', html: Array.from({ length: model.steps.length + 1 }, walkItemOf(model, draft)).join('') });

export function navHtml(model, draft) {
  const progress = `${readCount(model, draft)} of ${model.steps.length} steps read`;
  const nav = draft.mode === 'full' ? jumpNav(model) : walkNav(model, draft);
  return { progress, ...nav };
}

export function barHtml(model, draft) {
  if (draft.mode === 'full') {
    return `<span class="grow hint">${plural(Object.keys(draft.lines).length, 'line comment')}</span><button type="button" class="btn main" data-mode="walk">Back to the walkthrough</button>`;
  }
  const back = `<button type="button" class="btn" data-go="${draft.at - 1}"${draft.at ? '' : ' disabled'}>Back</button>`;
  if (draft.at >= model.steps.length) return `${back}<span class="grow"></span>`;
  const next = noted(model, draft.at, draft) ? 'Save and next' : 'Looks good, next';
  return `${back}<span class="grow hint">Saved as you go</span><button type="button" class="btn" data-go="${model.steps.length}">Skip to send</button><button type="button" class="btn main" id="next">${next}</button>`;
}
