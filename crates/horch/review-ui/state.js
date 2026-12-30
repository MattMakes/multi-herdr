import { inRanges, splitLines, stepRanges } from './doc.js';

const MAPS = ['read', 'pick', 'comment', 'keep', 'lines', 'ask', 'open'];

export function emptyDraft() {
  return { at: 0, mode: 'walk', read: {}, pick: {}, comment: {}, keep: {}, lines: {}, ask: {}, open: {}, verdict: null, blob: '', basis: null, older: '' };
}

const isObject = value => value !== null && typeof value === 'object' && !Array.isArray(value);

const objectField = draft => name => [name, isObject(draft[name]) ? draft[name] : {}];

function shaped(source) {
  const draft = { ...emptyDraft(), ...source, ...Object.fromEntries(MAPS.map(objectField(source))) };
  draft.mode = draft.mode === 'full' ? 'full' : 'walk';
  draft.at = Number.isInteger(draft.at) && draft.at >= 0 ? draft.at : 0;
  draft.older = typeof draft.older === 'string' ? draft.older : '';
  return draft;
}

const blobOf = value => value.blob ?? '';

const basisOf = value => value.basis ?? null;

const fits = doc => value => isObject(value) && blobOf(value) === blobOf(doc) && basisOf(value) === basisOf(doc);

const fromOlderBlob = (server, doc) => isObject(server) && blobOf(server) !== blobOf(doc) && basisOf(server) === basisOf(doc);

const lineSpan = (line, note) => (Number.isInteger(note.end) && note.end > +line ? `Lines ${line}-${note.end}` : `Line ${line}`);

const olderLine = ([line, note]) => `${lineSpan(line, note)} (${note.kind}): ${hasText(note.text) ? note.text.trim() : 'Remove this.'}`;

const olderComment = ([step, text]) => `Step ${step}: ${text.trim()}`;

const olderPick = ([decision, option]) => `Pick ${decision}: ${option}`;

const hasTextEntry = ([, text]) => hasText(text);

export function olderNotes(source) {
  const draft = shaped(source);
  return [
    draft.older,
    draft.verdict ? `Verdict: ${draft.verdict}` : '',
    ...Object.entries(draft.comment).filter(hasTextEntry).map(olderComment),
    ...Object.entries(draft.lines).filter(keptLine).map(olderLine),
    ...Object.entries(draft.pick).map(olderPick)
  ]
    .filter(Boolean)
    .join('\n');
}

export function restoreDraft(server, local, doc = {}) {
  const fitsDoc = fits(doc);
  const source = [server, local].find(fitsDoc) ?? {};
  const draft = shaped(source);
  draft.blob = blobOf(doc);
  draft.basis = basisOf(doc);
  draft.older = fromOlderBlob(server, doc) ? olderNotes(server) : draft.older;
  return draft;
}

export const draftBasis = model => (Number.isInteger(model.sent?.round) ? model.sent.round : null);

export const draftKey = ({ slug, target, blob }) => `horch-review:${slug}:${target}:${blob}`;

const asList = value => (Array.isArray(value) ? value : []);

const textOf = value => String(value ?? '');

const rangesIn = lines => step => stepRanges(lines, step);

function walkthroughOf(state, lines) {
  const walk = isObject(state?.walkthrough) ? state.walkthrough : {};
  const steps = asList(walk.steps).filter(isObject);
  return { title: String(walk.title || state?.target || 'Review'), steps, ranges: steps.map(rangesIn(lines)) };
}

const documentOf = state => ({ blob: textOf(state?.blob), slug: textOf(state?.slug), target: textOf(state?.target), round: state?.round ?? null });

const conversationOf = state => ({ thread: asList(state?.thread), sent: isObject(state?.sent) ? state.sent : null });

export function createModel(state) {
  const lines = splitLines(state?.document);
  return { lines, ...walkthroughOf(state, lines), ...documentOf(state), ...conversationOf(state) };
}

export const SEND_TITLE = 'Check and send';
export const DOC_STEP = 'Document text';

export const decisionsOf = step => asList(step.decisions);
export const listsOf = step => asList(step.lists);
export const optionsOf = decision => asList(decision.options);

const isRecommended = option => option.recommended;

export const recommended = decision => optionsOf(decision).findIndex(isRecommended);

const hasId = id => item => item.id === id;

const pickedIndex = (decision, draft) => optionsOf(decision).findIndex(hasId(draft.pick[decision.id]));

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

const ITEM_VALUES = ['keep', 'later', 'drop'];

export const itemDefault = item => (ITEM_VALUES.includes(item.default) ? item.default : 'keep');

export function itemValue(draft, list, item) {
  const value = draft.keep[itemKey(list, item)];
  return ITEM_VALUES.includes(value) ? value : itemDefault(item);
}

const CHANGE_TEXT = { keep: 'Bring it in after all', later: 'Later, not in this round', drop: 'Leave it out' };

const changedFrom = (list, draft) => item => itemValue(draft, list, item) !== itemDefault(item);

const changeOf = (list, draft) => item => ({ item, value: itemValue(draft, list, item), text: `${item.label}: ${CHANGE_TEXT[itemValue(draft, list, item)]}` });

const listChanges = (list, draft) => asList(list.items).filter(changedFrom(list, draft)).map(changeOf(list, draft));

const changesIn = draft => list => listChanges(list, draft);

export const keepChanges = (step, draft) => listsOf(step).flatMap(changesIn(draft));

const hasText = value => !!String(value ?? '').trim();

const coversLine = line => ranges => inRanges(ranges, line);

export const lineStep = (model, line) => model.ranges.findIndex(coversLine(line));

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

const isRead = draft => step => !!draft.read[step.id];

export const readCount = (model, draft) => model.steps.filter(isRead(draft)).length;

const anchor = (model, index) => model.ranges[index][0] ?? [1, 1];

const commentNotes = (base, text) => (hasText(text) ? [{ ...base, kind: 'change', text: text.trim() }] : []);

const listNote = base => change => ({ ...base, end: base.start, kind: change.value === 'keep' ? 'change' : 'delete', text: change.text });

const directionNote = (base, draft) => decision => {
  const { option } = choice(decision, draft);
  return { ...base, kind: 'change', text: `${decision.title} ${option.label}. ${option.summary ?? ''}`.trim(), dir: true };
};

function stepNotes(model, index, draft) {
  const step = model.steps[index];
  const [start, end] = anchor(model, index);
  const base = { step: step.title, start, end, go: index };
  const lists = keepChanges(step, draft).map(listNote(base));
  const overrides = decisionsOf(step).filter(overridden(draft)).map(directionNote(base, draft));
  return [...commentNotes(base, draft.comment[step.id]), ...lists, ...overrides];
}

const keptLine = ([, note]) => hasText(note.text) || note.kind === 'delete';

function lineNote(model, [line, note]) {
  const start = +line;
  const end = Number.isInteger(note.end) && note.end >= start ? note.end : start;
  return { step: DOC_STEP, kind: note.kind, start, end, text: hasText(note.text) ? note.text.trim() : 'Remove this.', go: `L${start}` };
}

const directionOf = (index, draft) => decision => {
  const made = choice(decision, draft);
  return { id: decision.id, title: decision.title, answer: made.option ? made.option.label : 'No answer', picked: made.picked, none: !made.option, go: index };
};

const stepNotesOf = (model, draft) => (_, index) => stepNotes(model, index, draft);

const lineNoteOf = model => entry => lineNote(model, entry);

const stepDirectionsOf = draft => (step, index) => decisionsOf(step).map(directionOf(index, draft));

export function collect(model, draft) {
  const notes = model.steps.flatMap(stepNotesOf(model, draft));
  const lines = Object.entries(draft.lines).filter(keptLine).map(lineNoteOf(model));
  return { notes: [...notes, ...lines], directions: model.steps.flatMap(stepDirectionsOf(draft)) };
}

const noteOut = ({ step, kind, start, end, text }) => ({ step, kind, start, end, text });
const directionOut = ({ id, title, answer, picked, none }) => ({ id, title, answer, picked, none });
const titleOf = step => step.title;

export function submitPayload(model, draft) {
  const { notes, directions } = collect(model, draft);
  return {
    blob: model.blob,
    basis: draft.basis,
    verdict: draft.verdict,
    notes: notes.map(noteOut),
    directions: directions.map(directionOut),
    read: model.steps.filter(isRead(draft)).map(titleOf)
  };
}

const contentOf = payload => JSON.stringify({ ...payload, basis: null });

export const changedSinceSend = (model, draft) => draft.sentContent !== contentOf(submitPayload(model, draft));

export function recordSend(model, draft, reply, sent = submitPayload(model, draft)) {
  model.sent = { round: reply.round, result: reply.result, path: reply.path, ok: reply.ok };
  draft.sentContent = contentOf(sent);
  draft.basis = reply.round;
}

const repeatNotice = reply =>
  reply.retried
    ? `The notice for round ${reply.round} went out this time.`
    : `Round ${reply.round} was already sent. Nothing new went out.`;

const failedRepeatNotice = reply => `Your notes are saved in ${reply.path}, but the notice did not go out again. Send tries again.`;

const newNotice = reply =>
  reply.ok ? 'Sent. You can go back to the terminal.' : 'Saved, but the message did not go out. Type "review sent" in the terminal.';

const NOTICES = { arrived: repeatNotice, failed: failedRepeatNotice, new: newNotice };

const noticeCase = reply => (reply.repeat ? (reply.ok ? 'arrived' : 'failed') : 'new');

export const sendNotice = reply => NOTICES[noticeCase(reply)](reply);

const SEND_CASES = {
  first: { ready: true, label: 'Send review', hint: 'Goes to the orchestrator in your terminal.' },
  none: { ready: false, label: 'Send review', hint: 'Pick one of the three first.' },
  done: { ready: false, label: 'Sent', hint: round => `Round ${round} is sent. Change a note or the verdict to send a new round.` },
  retry: { ready: true, label: 'Send the notice again', hint: round => `Round ${round} is saved, but its notice did not go out. Send tries the notice again.` },
  again: { ready: true, label: round => `Send as round ${round + 1}`, hint: round => `Round ${round} was sent. This sends a new round ${round + 1}.` }
};

const deliveredCase = model => (model.sent.ok === false ? 'retry' : 'done');

const sentCase = (model, draft) => (changedSinceSend(model, draft) ? 'again' : deliveredCase(model));

const verdictCase = (model, draft) => (model.sent ? sentCase(model, draft) : 'first');

const sendCase = (model, draft) => (draft.verdict ? verdictCase(model, draft) : 'none');

const textFor = (value, round) => (typeof value === 'function' ? value(round) : value);

export function sendState(model, draft) {
  const found = SEND_CASES[sendCase(model, draft)];
  const round = Number(model.sent?.round) || 0;
  return { ready: found.ready, label: textFor(found.label, round), hint: textFor(found.hint, round) };
}

export function markRead(model, draft) {
  const step = model.steps[draft.at];
  Object.assign(draft.read, step ? { [step.id]: true } : {});
  draft.at = Math.min(model.steps.length, draft.at + 1);
}

export const goTo = (model, draft, index) => {
  draft.mode = 'walk';
  draft.at = Math.max(0, Math.min(model.steps.length, Number(index) || 0));
};

export function goToLine(model, draft, line) {
  const at = lineStep(model, line);
  if (at < 0) {
    draft.mode = 'full';
    return;
  }
  goTo(model, draft, at);
  draft.open[`doc:${model.steps[at].id}`] = true;
}

export function addLineNote(draft, start, end) {
  draft.lines[start] ??= { kind: 'change', text: '', end };
}

const newestFirst = (a, b) => b.answered_at - a.answered_at;

const isAnswered = item => !!item.answer;

const latestAnswer = thread => thread.filter(isAnswered).sort(newestFirst)[0];

const freshAnswer = now => item => isAnswered(item) && item.answered_at > now - 8;

function answeredStep(model, thread, now) {
  const latest = thread.some(freshAnswer(now)) ? latestAnswer(thread) : null;
  const step = latest ? model.steps.find(hasId(latest.step)) : null;
  return latest ? (step?.title ?? latest.step) : null;
}

const isStale = (model, reply, seen) => !seen && !!model.blob && typeof reply?.blob === 'string' && reply.blob !== model.blob;

export function pollUpdate(model, reply, now, staleSeen) {
  const thread = asList(reply?.thread);
  const changed = JSON.stringify(thread) !== JSON.stringify(model.thread);
  return { thread, changed, answeredStep: changed ? answeredStep(model, thread, now) : null, stale: isStale(model, reply, staleSeen) };
}
