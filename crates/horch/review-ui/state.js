import { inRanges, splitLines, stepRanges } from './doc.js';

const MAPS = ['read', 'pick', 'comment', 'keep', 'lines', 'ask', 'open'];

export function emptyDraft() {
  return { at: 0, mode: 'walk', read: {}, pick: {}, comment: {}, keep: {}, lines: {}, ask: {}, open: {}, verdict: null };
}

const isObject = value => value !== null && typeof value === 'object' && !Array.isArray(value);

export function restoreDraft(server, local) {
  const source = isObject(server) ? server : isObject(local) ? local : {};
  const draft = { ...emptyDraft(), ...source };
  MAPS.forEach(name => {
    if (!isObject(draft[name])) draft[name] = {};
  });
  draft.mode = draft.mode === 'full' ? 'full' : 'walk';
  draft.at = Number.isInteger(draft.at) && draft.at >= 0 ? draft.at : 0;
  return draft;
}

export const draftKey = ({ slug, target, blob }) => `horch-review:${slug}:${target}:${blob}`;

const asList = value => (Array.isArray(value) ? value : []);

export function createModel(state) {
  const walk = isObject(state?.walkthrough) ? state.walkthrough : {};
  const lines = splitLines(state?.document);
  const steps = asList(walk.steps).filter(isObject);
  return {
    lines,
    title: String(walk.title || state?.target || 'Review'),
    steps,
    ranges: steps.map(step => stepRanges(lines, step)),
    blob: String(state?.blob ?? ''),
    slug: String(state?.slug ?? ''),
    target: String(state?.target ?? ''),
    round: state?.round ?? null,
    thread: asList(state?.thread),
    sent: isObject(state?.sent) ? state.sent : null
  };
}

export const SEND_TITLE = 'Check and send';
export const DOC_STEP = 'Document text';

export const decisionsOf = step => asList(step.decisions);
export const listsOf = step => asList(step.lists);
export const optionsOf = decision => asList(decision.options);

export const recommended = decision => optionsOf(decision).findIndex(option => option.recommended);

const pickedIndex = (decision, draft) => optionsOf(decision).findIndex(option => option.id === draft.pick[decision.id]);

export function choice(decision, draft) {
  const at = pickedIndex(decision, draft);
  const index = at >= 0 ? at : recommended(decision);
  return { index, picked: at >= 0, option: optionsOf(decision)[index] ?? null };
}

const overridden = draft => decision => {
  const made = choice(decision, draft);
  return made.picked && recommended(decision) >= 0 && made.index !== recommended(decision);
};

export const itemKey = (list, item) => `${list.id}:${item.id}`;
export const itemDefault = item => (['keep', 'later', 'drop'].includes(item.default) ? item.default : 'keep');

export function itemValue(draft, list, item) {
  const value = draft.keep[itemKey(list, item)];
  return value === 'keep' || value === 'later' || value === 'drop' ? value : itemDefault(item);
}

const CHANGE_TEXT = { keep: 'Bring it in after all', later: 'Later, not in this round', drop: 'Leave it out' };

const listChanges = (list, draft) =>
  asList(list.items)
    .filter(item => itemValue(draft, list, item) !== itemDefault(item))
    .map(item => ({ item, value: itemValue(draft, list, item), text: `${item.label}: ${CHANGE_TEXT[itemValue(draft, list, item)]}` }));

export const keepChanges = (step, draft) => listsOf(step).flatMap(list => listChanges(list, draft));

const hasText = value => !!String(value ?? '').trim();

export function lineStep(model, line) {
  const at = model.ranges.findIndex(ranges => inRanges(ranges, line));
  return at < 0 ? -1 : at;
}

const lineNoteIn = (model, index) => ([line, note]) => hasText(note.text) && lineStep(model, +line) === index;

export function noted(model, index, draft) {
  const step = model.steps[index];
  return (
    hasText(draft.comment[step.id]) ||
    keepChanges(step, draft).length > 0 ||
    decisionsOf(step).some(overridden(draft)) ||
    Object.entries(draft.lines).some(lineNoteIn(model, index))
  );
}

export const readCount = (model, draft) => model.steps.filter(step => draft.read[step.id]).length;

const anchor = (model, index) => model.ranges[index][0] ?? [1, 1];

function stepNotes(model, index, draft) {
  const step = model.steps[index];
  const [start, end] = anchor(model, index);
  const base = { step: step.title, start, end, go: index };
  const comment = hasText(draft.comment[step.id]) ? [{ ...base, kind: 'change', text: draft.comment[step.id].trim() }] : [];
  const lists = keepChanges(step, draft).map(change => ({ ...base, end: start, kind: change.value === 'keep' ? 'change' : 'delete', text: change.text }));
  const overrides = decisionsOf(step)
    .filter(overridden(draft))
    .map(decision => {
      const { option } = choice(decision, draft);
      return { ...base, kind: 'change', text: `${decision.title} ${option.label}. ${option.summary ?? ''}`.trim(), dir: true };
    });
  return [...comment, ...lists, ...overrides];
}

const keptLine = ([, note]) => hasText(note.text) || note.kind === 'delete';

function lineNote(model, [line, note]) {
  const start = +line;
  const end = Number.isInteger(note.end) && note.end >= start ? note.end : start;
  const at = lineStep(model, start);
  return { step: DOC_STEP, kind: note.kind, start, end, text: hasText(note.text) ? note.text.trim() : 'Remove this.', go: at < 0 ? 0 : at };
}

function stepDirections(step, index, draft) {
  return decisionsOf(step).map(decision => {
    const made = choice(decision, draft);
    return { id: decision.id, title: decision.title, answer: made.option ? made.option.label : 'No answer', picked: made.picked, none: !made.option, go: index };
  });
}

export function collect(model, draft) {
  const notes = model.steps.flatMap((_, index) => stepNotes(model, index, draft));
  Object.entries(draft.lines).filter(keptLine).forEach(entry => notes.push(lineNote(model, entry)));
  const directions = model.steps.flatMap((step, index) => stepDirections(step, index, draft));
  return { notes, directions };
}

const noteOut = ({ step, kind, start, end, text }) => ({ step, kind, start, end, text });
const directionOut = ({ id, title, answer, picked, none }) => ({ id, title, answer, picked, none });

export function submitPayload(model, draft) {
  const { notes, directions } = collect(model, draft);
  return {
    blob: model.blob,
    verdict: draft.verdict,
    notes: notes.map(noteOut),
    directions: directions.map(directionOut),
    read: model.steps.filter(step => draft.read[step.id]).map(step => step.title)
  };
}

export function markRead(model, draft) {
  const step = model.steps[draft.at];
  if (step) draft.read[step.id] = true;
  draft.at = Math.min(model.steps.length, draft.at + 1);
}

export const goTo = (model, draft, index) => {
  draft.mode = 'walk';
  draft.at = Math.max(0, Math.min(model.steps.length, Number(index) || 0));
};

export function addLineNote(draft, start, end) {
  draft.lines[start] ??= { kind: 'change', text: '', end };
}

const latestAnswer = thread => thread.filter(item => item.answer).sort((a, b) => b.answered_at - a.answered_at)[0];

export function pollUpdate(model, reply, now, staleSeen) {
  const thread = asList(reply?.thread);
  const changed = JSON.stringify(thread) !== JSON.stringify(model.thread);
  const fresh = changed && thread.some(item => item.answer && item.answered_at > now - 8);
  const latest = fresh ? latestAnswer(thread) : null;
  const step = latest ? model.steps.find(s => s.id === latest.step) : null;
  const stale = !staleSeen && !!model.blob && typeof reply?.blob === 'string' && reply.blob !== model.blob;
  return { thread, changed, answeredStep: latest ? (step?.title ?? latest.step) : null, stale };
}
