import { createApi } from './api.js';
import { esc } from './escape.js';
import { barHtml, mainHtml, navHtml, qaHtml, sectionsHtml } from './render.js';
import {
  addLineNote,
  changedSinceSend,
  createModel,
  draftBasis,
  draftKey,
  goTo,
  goToLine,
  markRead,
  pollUpdate,
  recordSend,
  restoreDraft,
  sendNotice,
  submitPayload
} from './state.js';

const POLL_MS = 4000;
const SAVE_MS = 500;
const TOAST_MS = 4200;
const FOCUS_KEYS = ['pick', 'flow', 'keep', 'verdict', 'lt', 'lk', 'comment', 'ask', 'go', 'add', 'jump', 'open', 'mode'];
const KEY_HASH = '#key=';
const STALE_TEXT = 'The document changed. Load it again to see the new text.';
const SENT_ELSEWHERE_TEXT = 'This review was sent from another tab or window. Load it again before you change it.';
const CONFLICT_TEXT = 'Not sent. The review was sent from another tab, or the document changed. Load it again, then try again.';
const READ_ONLY_TEXT = 'This page only reads now. It does not send or save your changes. Run the same horch review command again to open it for writing.';
const DRAFT_FAILED_TEXT = 'Could not save to disk. Your review is still kept in this browser.';
const ASK_FAILED_TEXT = 'Could not send. Is the review server still running?';
const SEND_FAILED_TEXT = 'Could not send. Your review is saved in this browser. Check that the review server is running, then try again.';

const $ = selector => document.querySelector(selector);
const api = createApi((path, init) => fetch(path, init));
const app = { model: null, draft: null, stale: false, sending: false, sentElsewhere: false, saveTimer: 0, toastTimer: 0 };

const clearToast = () => $('#live').replaceChildren();

function toast(text) {
  const box = document.createElement('div');
  box.className = 'toast';
  box.textContent = text;
  $('#live').replaceChildren(box);
  clearTimeout(app.toastTimer);
  app.toastTimer = setTimeout(clearToast, TOAST_MS);
  return box;
}

function againButton() {
  const button = document.createElement('button');
  button.type = 'button';
  button.className = 'btn main';
  button.dataset.again = '';
  button.textContent = 'Load again';
  return button;
}

const offerAgain = box => box.append(document.createElement('br'), againButton());

function toastAgain(text) {
  offerAgain(toast(text));
  clearTimeout(app.toastTimer);
}

function attempt(action, fallback) {
  let result = fallback;
  try {
    result = action();
  } catch {
    result = fallback;
  }
  return result;
}

const parseStored = key => JSON.parse(localStorage.getItem(key) ?? 'null');

const store = (key, value) => localStorage.setItem(key, JSON.stringify(value));

const readLocal = key => attempt(parseStored.bind(undefined, key), null);

const writeLocal = (key, value) => attempt(store.bind(undefined, key, value), undefined);

const failedDraft = error => toast(error.readOnly ? READ_ONLY_TEXT : DRAFT_FAILED_TEXT);

function warnSentElsewhere() {
  app.sentElsewhere = true;
  toastAgain(SENT_ELSEWHERE_TEXT);
}

const savedToDisk = reply => (reply?.stale && !app.sentElsewhere ? warnSentElsewhere() : undefined);

const saveToDisk = () => api.draft(app.draft).then(savedToDisk, failedDraft);

function save() {
  writeLocal(draftKey(app.model), app.draft);
  clearTimeout(app.saveTimer);
  app.saveTimer = app.sending ? 0 : setTimeout(saveToDisk, SAVE_MS);
}

const hasData = element => name => element.dataset?.[name] !== undefined;

const idSelector = element => `#${CSS.escape(element.id)}`;

function dataSelector(element) {
  const key = FOCUS_KEYS.find(hasData(element));
  const attribute = `[data-${key}="${CSS.escape(element.dataset?.[key] ?? '')}"]`;
  const value = element.type === 'radio' ? `[value="${CSS.escape(element.value)}"]` : '';
  return key ? `${attribute}${value}` : null;
}

function focusSelector(element) {
  const focusable = !!element && element !== document.body;
  const selector = element?.id ? idSelector : dataSelector;
  return focusable ? selector(element) : null;
}

const focusBy = selector => (selector ? document.querySelector(selector)?.focus({ preventScroll: true }) : undefined);

const focusLost = () => !document.activeElement || document.activeElement === document.body;

function drawNav(nav) {
  $('#prog').textContent = nav.progress;
  $('#nav').className = nav.className;
  $('#nav').innerHTML = nav.html;
}

function drawTabs(mode) {
  $('#t-walk').setAttribute('aria-pressed', String(mode === 'walk'));
  $('#t-full').setAttribute('aria-pressed', String(mode === 'full'));
}

function drawFrame() {
  const { model, draft } = app;
  $('#main').className = draft.mode === 'full' ? 'wide' : '';
  $('#main').innerHTML = mainHtml(model, draft);
  drawNav(navHtml(model, draft));
  drawTabs(draft.mode);
  $('#bar').innerHTML = barHtml(model, draft);
}

function draw() {
  const selector = focusSelector(document.activeElement);
  const y = scrollY;
  drawFrame();
  scrollTo(0, y);
  focusBy(selector);
}

function drawTop() {
  drawFrame();
  $('#nav [aria-current]')?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  scrollTo(0, 0);
  $('#main').focus({ preventScroll: true });
}

function refreshChrome() {
  const selector = focusSelector(document.activeElement);
  drawNav(navHtml(app.model, app.draft));
  $('#bar').innerHTML = barHtml(app.model, app.draft);
  focusBy(focusLost() ? selector : null);
}

const applyReply = reply => {
  const update = pollUpdate(app.model, reply, Date.now() / 1000, app.stale);
  app.model.thread = update.thread;
  app.stale = app.stale || update.stale;
  refreshThread(update.changed);
  announce(update);
};

const ignore = () => undefined;

const poll = () => api.thread().then(applyReply, ignore);

function refreshThread(changed) {
  const step = app.model.steps[app.draft.at];
  const holder = $('#qa');
  const shown = changed && app.draft.mode === 'walk' && !!step && !!holder;
  if (shown) holder.innerHTML = qaHtml(app.model.thread, step.id);
}

const answerNotice = update => (update.answeredStep ? `The orchestrator answered your question on "${update.answeredStep}".` : '');

const staleNotice = update => (update.stale ? STALE_TEXT : '');

const noticesOf = update => [[toast, answerNotice(update)], [toastAgain, staleNotice(update)]];

const hasText = ([, text]) => !!text;

const showNotice = ([show, text]) => show(text);

const announce = update => noticesOf(update).filter(hasText).forEach(showNotice);

const unlessSent = (text, typed) => (text === typed ? '' : text);

const isSentBox = (box, stepId, typed) => box?.dataset.ask === stepId && box.value === typed;

function forgetSentQuestion(stepId, typed) {
  const box = $('#aq');
  app.draft.ask[stepId] = unlessSent(app.draft.ask[stepId], typed);
  Object.assign(isSentBox(box, stepId, typed) ? box : {}, { value: '' });
}

async function askAbout(button, step, typed) {
  button.disabled = true;
  const reply = await api.ask(step.id, typed.trim());
  forgetSentQuestion(step.id, typed);
  save();
  await poll();
  button.disabled = false;
  toast(reply.ok ? 'Question sent.' : 'Saved, but the terminal did not answer. Tell the orchestrator there.');
}

function askFailed(button, error) {
  button.disabled = false;
  toast(error.readOnly ? READ_ONLY_TEXT : ASK_FAILED_TEXT);
}

function sendQuestion(button) {
  const step = app.model.steps[app.draft.at];
  const typed = $('#aq').value;
  const failed = askFailed.bind(undefined, button);
  if (step && typed.trim()) askAbout(button, step, typed).catch(failed);
}

const isConflict = error => String(error?.message).includes('409');

const sendFailText = error => (error?.readOnly ? READ_ONLY_TEXT : SEND_FAILED_TEXT);


const onSendScreen = () => app.draft.mode === 'walk' && app.draft.at >= app.model.steps.length;

function showSendFailure(text) {
  const message = $('#sendmsg');
  message.className = 'hint err';
  message.textContent = text;
}

const showConflict = () => toastAgain(CONFLICT_TEXT);

function showFailure(error) {
  const show = onSendScreen() ? showSendFailure : toast;
  show(sendFailText(error));
}

function sendFailed(button, error) {
  app.sending = false;
  button.disabled = false;
  save();
  const show = isConflict(error) ? showConflict : showFailure;
  show(error);
}

const arrivedWhole = reply => reply.ok && !changedSinceSend(app.model, app.draft);

const keepDraftAfter = reply => (arrivedWhole(reply) ? writeLocal(draftKey(app.model), null) : save());

function submitted(sent, reply) {
  app.sending = false;
  recordSend(app.model, app.draft, reply, sent);
  keepDraftAfter(reply);
  if (onSendScreen()) drawTop();
  toast(sendNotice(reply));
}

function submit(button) {
  if (app.sending) return;
  button.disabled = true;
  clearTimeout(app.saveTimer);
  app.sending = true;
  const sent = submitPayload(app.model, app.draft);
  api
    .submit(sent)
    .then(submitted.bind(undefined, sent))
    .catch(sendFailed.bind(undefined, button));
}

function setMode(mode) {
  app.draft.mode = mode;
  save();
  drawTop();
}

function go(target, data) {
  goTo(app.model, app.draft, data.go);
  save();
  drawTop();
}

function editLine(target, data) {
  const line = Number(data.go.slice(1));
  goToLine(app.model, app.draft, line);
  save();
  drawTop();
  const note = $(`[data-lt="${line}"]`);
  note.focus({ preventScroll: true });
  note.scrollIntoView({ block: 'center' });
}

function next() {
  markRead(app.model, app.draft);
  save();
  drawTop();
}

function discardNote(target, data) {
  delete app.draft.lines[data.ldel];
  save();
  draw();
}

function addNote(target, data) {
  const start = +data.add;
  const end = +data.end;
  addLineNote(app.draft, start, Number.isInteger(end) ? end : start);
  save();
  draw();
  focusBy(`[data-lt="${start}"]`);
}

function showHeading(heading) {
  heading.hidden = false;
  heading.scrollIntoView();
}

function jump(target, data) {
  const heading = $(`#L${CSS.escape(data.jump)}`);
  return heading && showHeading(heading);
}

function dismissOlder() {
  app.draft.older = '';
  save();
  draw();
}

const CLICKS = [
  [(t, d) => d.again !== undefined, loadAgain],
  [(t, d) => d.go?.startsWith('L'), editLine],
  [(t, d) => d.go !== undefined, go],
  [t => t.id === 'next', next],
  [(t, d) => t.id === 't-walk' || d.mode === 'walk', () => setMode('walk')],
  [t => t.id === 't-full', () => setMode('full')],
  [(t, d) => d.jump !== undefined, jump],
  [(t, d) => d.add !== undefined, addNote],
  [(t, d) => d.ldel !== undefined, discardNote],
  [(t, d) => d.older === 'dismiss', dismissOlder],
  [t => t.id === 'ask', sendQuestion],
  [t => t.id === 'submit', submit]
];

const clickMatches = target => ([when]) => when(target, target.dataset);

function onClick(event) {
  const target = app.model ? event.target.closest?.('button') : null;
  const match = target ? CLICKS.find(clickMatches(target)) : null;
  match?.[1](target, target.dataset);
}

function setPick(target) {
  app.draft.pick[target.dataset.pick] = target.value;
  save();
  refreshChrome();
}

function setFlow(target) {
  app.draft.keep[target.dataset.flow] = target.value;
  save();
  target.closest('.wf')?.classList.toggle('off', target.value !== 'keep');
  refreshChrome();
}

function setKeep(target) {
  app.draft.keep[target.dataset.keep] = target.checked ? 'keep' : 'drop';
  save();
  draw();
}

function setKind(target) {
  app.draft.lines[target.dataset.lk].kind = target.value;
  save();
}

function setVerdict(target) {
  app.draft.verdict = target.value;
  save();
  draw();
}

const CHANGES = [
  ['pick', setPick],
  ['flow', setFlow],
  ['keep', setKeep],
  ['lk', setKind],
  ['verdict', setVerdict]
];

const handlerFor = (handlers, target) => handlers.find(([key]) => hasData(target)(key))?.[1];

function onChange(event) {
  const handler = app.model ? handlerFor(CHANGES, event.target) : null;
  handler?.(event.target);
}

const matchesFind = query => element => {
  element.hidden = !!query && !element.textContent.toLowerCase().includes(query);
};

const followRow = note => {
  note.hidden = note.previousElementSibling.hidden;
};

const FOUND_PARTS = '#full .blk, #full tr[id], #full h3, #full h4, #full h5, #full h6';

function find(target) {
  const query = target.value.trim().toLowerCase();
  document.querySelectorAll(FOUND_PARTS).forEach(matchesFind(query));
  document.querySelectorAll('#full .blk + .inl, #full tr[id] + tr:not([id])').forEach(followRow);
}

function setComment(target) {
  app.draft.comment[target.dataset.comment] = target.value;
  save();
  refreshChrome();
}

function setAsk(target) {
  app.draft.ask[target.dataset.ask] = target.value;
  save();
}

function setLineText(target) {
  app.draft.lines[target.dataset.lt].text = target.value;
  save();
  refreshChrome();
}

const INPUTS = [
  ['comment', setComment],
  ['ask', setAsk],
  ['lt', setLineText]
];

const inputHandler = target => (target.id === 'find' ? find : handlerFor(INPUTS, target));

function onInput(event) {
  const handler = app.model ? inputHandler(event.target) : null;
  handler?.(event.target);
}

function toggleSpec(target) {
  const step = app.model.steps[app.draft.at];
  const holder = $('#spt');
  app.draft.open[`doc:${step.id}`] = target.open;
  save();
  if (target.open && !holder.innerHTML) holder.innerHTML = sectionsHtml(app.model, app.draft, app.draft.at);
}

function toggleDetails(target) {
  app.draft.open[target.dataset.open] = target.open;
  save();
}

const toggleHandler = target => (target.id === 'spx' ? toggleSpec : hasData(target)('open') ? toggleDetails : null);

function onToggle(event) {
  const handler = app.model ? toggleHandler(event.target) : null;
  handler?.(event.target);
}

function takeKey() {
  const { hash, pathname, search } = location;
  const key = hash.startsWith(KEY_HASH) ? hash.slice(KEY_HASH.length) : '';
  if (key) history.replaceState(null, '', `${pathname}${search}`);
  return key;
}

const warnReadOnly = () => toast(READ_ONLY_TEXT);

const unlock = key => api.unlock(key).catch(warnReadOnly);

async function load() {
  const state = await api.state();
  app.model = createModel(state);
  app.draft = restoreDraft(state.draft, readLocal(draftKey(app.model)), { blob: app.model.blob, basis: draftBasis(app.model) });
  document.title = `${app.model.title}: review`;
  $('#title').textContent = app.model.title;
  draw();
}

const loadAgainFailed = () => toastAgain('Could not load the review. Check that the review server is running, then try again.');

function loadAgain() {
  if (app.sending) return;
  clearTimeout(app.saveTimer);
  clearToast();
  Object.assign(app, { stale: false, sentElsewhere: false });
  load().catch(loadAgainFailed);
}

async function start() {
  const key = takeKey();
  await (key ? unlock(key) : warnReadOnly());
  await load();
  setInterval(poll, POLL_MS);
}

const unlockAgain = key => (key ? unlock(key) : undefined);

const onHashChange = () => unlockAgain(takeKey());

function loadFailed(error) {
  $('#main').innerHTML = `<h2>The document did not load</h2><p class="err">${esc(error.message)}</p>`;
}

addEventListener('click', onClick);
addEventListener('change', onChange);
addEventListener('input', onInput);
addEventListener('toggle', onToggle, true);
addEventListener('hashchange', onHashChange);
start().catch(loadFailed);
