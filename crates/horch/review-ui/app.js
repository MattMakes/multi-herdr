import { createApi, readToken } from './api.js';
import { esc } from './escape.js';
import { barHtml, mainHtml, navHtml, qaHtml, sectionsHtml } from './render.js';
import {
  addLineNote,
  createModel,
  draftKey,
  goTo,
  markRead,
  pollUpdate,
  restoreDraft,
  submitPayload
} from './state.js';

const POLL_MS = 4000;
const SAVE_MS = 500;
const TOAST_MS = 4200;
const FOCUS_KEYS = ['pick', 'flow', 'keep', 'verdict', 'lt', 'lk', 'comment', 'ask', 'go', 'add', 'jump', 'open', 'mode'];

const $ = selector => document.querySelector(selector);
const api = createApi((path, init) => fetch(path, init), readToken(document));
const app = { model: null, draft: null, stale: false, saveTimer: 0, toastTimer: 0 };

function toast(text) {
  const live = $('#live');
  const box = document.createElement('div');
  box.className = 'toast';
  box.textContent = text;
  live.replaceChildren(box);
  clearTimeout(app.toastTimer);
  app.toastTimer = setTimeout(() => live.replaceChildren(), TOAST_MS);
}

function readLocal(key) {
  try {
    return JSON.parse(localStorage.getItem(key) ?? 'null');
  } catch {
    return null;
  }
}

function writeLocal(key, value) {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch {
    return;
  }
}

const failedDraft = () => toast('Could not save to disk. Your review is still kept in this browser.');

function save() {
  writeLocal(draftKey(app.model), app.draft);
  clearTimeout(app.saveTimer);
  app.saveTimer = setTimeout(() => api.draft(app.draft).catch(failedDraft), SAVE_MS);
}

function focusSelector(element) {
  if (!element || element === document.body) return null;
  if (element.id) return `#${CSS.escape(element.id)}`;
  const key = FOCUS_KEYS.find(name => element.dataset?.[name] !== undefined);
  if (!key) return null;
  const attribute = `data-${key}="${CSS.escape(element.dataset[key])}"`;
  return element.type === 'radio' ? `[${attribute}][value="${CSS.escape(element.value)}"]` : `[${attribute}]`;
}

function drawFrame() {
  const { model, draft } = app;
  const main = $('#main');
  main.className = draft.mode === 'full' ? 'wide' : '';
  main.innerHTML = mainHtml(model, draft);
  const nav = navHtml(model, draft);
  $('#prog').textContent = nav.progress;
  $('#nav').className = nav.className;
  $('#nav').innerHTML = nav.html;
  $('#t-walk').setAttribute('aria-pressed', String(draft.mode === 'walk'));
  $('#t-full').setAttribute('aria-pressed', String(draft.mode === 'full'));
  $('#bar').innerHTML = barHtml(model, draft);
}

function draw() {
  const selector = focusSelector(document.activeElement);
  const y = scrollY;
  drawFrame();
  scrollTo(0, y);
  if (selector) document.querySelector(selector)?.focus({ preventScroll: true });
}

function drawTop() {
  drawFrame();
  $('#nav [aria-current]')?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  scrollTo(0, 0);
  $('#main').focus({ preventScroll: true });
}

function refreshChrome() {
  const nav = navHtml(app.model, app.draft);
  $('#prog').textContent = nav.progress;
  const selector = focusSelector(document.activeElement);
  if (app.draft.mode === 'walk') $('#nav').innerHTML = nav.html;
  $('#bar').innerHTML = barHtml(app.model, app.draft);
  if (selector && !document.activeElement?.isConnected) document.querySelector(selector)?.focus({ preventScroll: true });
}

function sendQuestion(button) {
  const { model, draft } = app;
  const step = model.steps[draft.at];
  const text = $('#aq').value.trim();
  if (!step || !text) return;
  button.disabled = true;
  api
    .ask(step.id, text)
    .then(async reply => {
      draft.ask[step.id] = '';
      save();
      await poll();
      $('#aq').value = '';
      button.disabled = false;
      toast(reply.ok ? 'Question sent.' : 'Saved, but the terminal did not answer. Tell the orchestrator there.');
    })
    .catch(() => {
      button.disabled = false;
      toast('Could not send. Is the review server still running?');
    });
}

function sendFailed(button) {
  button.disabled = false;
  const message = $('#sendmsg');
  message.className = 'hint err';
  message.textContent = 'Could not send. Your review is saved in this browser. Check that the review server is running, then try again.';
}

function submit(button) {
  button.disabled = true;
  api
    .submit(submitPayload(app.model, app.draft))
    .then(reply => {
      app.model.sent = { round: reply.round, result: reply.result, path: reply.path };
      drawTop();
      toast(reply.ok ? 'Sent. You can go back to the terminal.' : 'Saved, but the message did not go out. Type "review sent" in the terminal.');
    })
    .catch(() => sendFailed(button));
}

function setMode(mode) {
  app.draft.mode = mode;
  save();
  drawTop();
}

const CLICKS = [
  [(t, d) => d.go !== undefined, (t, d) => { goTo(app.model, app.draft, d.go); save(); drawTop(); }],
  [t => t.id === 'next', () => { markRead(app.model, app.draft); save(); drawTop(); }],
  [(t, d) => t.id === 't-walk' || d.mode === 'walk', () => setMode('walk')],
  [t => t.id === 't-full', () => setMode('full')],
  [(t, d) => d.jump !== undefined, (t, d) => $(`#L${CSS.escape(d.jump)}`)?.scrollIntoView()],
  [(t, d) => d.add !== undefined, (t, d) => addNote(+d.add, +d.end)],
  [(t, d) => d.ldel !== undefined, (t, d) => { delete app.draft.lines[d.ldel]; save(); draw(); }],
  [t => t.id === 'ask', t => sendQuestion(t)],
  [t => t.id === 'submit', t => submit(t)]
];

function addNote(start, end) {
  addLineNote(app.draft, start, Number.isInteger(end) ? end : start);
  save();
  draw();
  $(`[data-lt="${start}"]`)?.focus({ preventScroll: true });
}

function onClick(event) {
  const target = event.target.closest('button');
  if (!target || !app.model) return;
  const match = CLICKS.find(([when]) => when(target, target.dataset));
  match?.[1](target, target.dataset);
}

function setVerdict(target) {
  app.draft.verdict = target.value;
  save();
  draw();
}

function setFlow(target) {
  app.draft.keep[target.dataset.flow] = target.value;
  save();
  target.closest('.wf')?.classList.toggle('off', target.value !== 'keep');
  refreshChrome();
}

const CHANGES = [
  ['pick', target => { app.draft.pick[target.dataset.pick] = target.value; save(); refreshChrome(); }],
  ['flow', setFlow],
  ['keep', target => { app.draft.keep[target.dataset.keep] = target.checked ? 'keep' : 'drop'; save(); draw(); }],
  ['lk', target => { app.draft.lines[target.dataset.lk].kind = target.value; save(); }],
  ['verdict', setVerdict]
];

function onChange(event) {
  const target = event.target;
  if (!app.model) return;
  CHANGES.find(([key]) => target.dataset?.[key] !== undefined)?.[1](target);
}

const matchesFind = query => element => {
  element.hidden = !!query && !element.textContent.toLowerCase().includes(query);
};

function find(value) {
  const query = value.trim().toLowerCase();
  document.querySelectorAll('#full .blk, #full tr[id]').forEach(matchesFind(query));
  document.querySelectorAll('#full .blk + .inl, #full tr[id] + tr:not([id])').forEach(note => {
    note.hidden = note.previousElementSibling.hidden;
  });
  document.querySelectorAll('#full h3, #full h4, #full h5, #full h6').forEach(heading => {
    heading.hidden = !!query;
  });
}

const INPUTS = [
  ['comment', target => { app.draft.comment[target.dataset.comment] = target.value; save(); refreshChrome(); }],
  ['ask', target => { app.draft.ask[target.dataset.ask] = target.value; save(); }],
  ['lt', target => { app.draft.lines[target.dataset.lt].text = target.value; save(); refreshChrome(); }]
];

function onInput(event) {
  const target = event.target;
  if (!app.model) return;
  if (target.id === 'find') return find(target.value);
  INPUTS.find(([key]) => target.dataset?.[key] !== undefined)?.[1](target);
}

function onToggle(event) {
  const target = event.target;
  if (!app.model) return;
  if (target.id === 'spx') {
    const step = app.model.steps[app.draft.at];
    app.draft.open[`doc:${step.id}`] = target.open;
    save();
    const holder = $('#spt');
    if (target.open && !holder.innerHTML) holder.innerHTML = sectionsHtml(app.model, app.draft, app.draft.at);
    return;
  }
  if (target.dataset?.open !== undefined) {
    app.draft.open[target.dataset.open] = target.open;
    save();
  }
}

async function poll() {
  try {
    const reply = await api.thread();
    const update = pollUpdate(app.model, reply, Date.now() / 1000, app.stale);
    app.model.thread = update.thread;
    const step = app.model.steps[app.draft.at];
    if (update.changed && app.draft.mode === 'walk' && step && $('#qa')) $('#qa').innerHTML = qaHtml(app.model.thread, step.id);
    if (update.answeredStep) toast(`The orchestrator answered your question on "${update.answeredStep}".`);
    if (update.stale) {
      app.stale = true;
      toast('The document changed. Reload the page to see the new text.');
    }
  } catch {
    return;
  }
}

async function start() {
  const state = await api.state();
  app.model = createModel(state);
  app.draft = restoreDraft(state.draft, readLocal(draftKey(app.model)));
  document.title = `${app.model.title}: review`;
  $('#title').textContent = app.model.title;
  draw();
  setInterval(poll, POLL_MS);
}

function loadFailed(error) {
  $('#main').innerHTML = `<h2>The document did not load</h2><p class="err">${esc(error.message)}</p>`;
}

addEventListener('click', onClick);
addEventListener('change', onChange);
addEventListener('input', onInput);
addEventListener('toggle', onToggle, true);
start().catch(loadFailed);
