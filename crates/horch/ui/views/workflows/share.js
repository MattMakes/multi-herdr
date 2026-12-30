import { IMPORT_DIALOG, byHandDialog, copyDialog, leftToRight, previewMarkup, readyText, refusalMarkup, refusedText } from './share-panels.js';
import { adopt, copyName, graphOf, isDirty, nameRefusal } from './store.js';

const FILE_LIMIT = 2 * 1024 * 1024;
const CHECK_WAIT_MS = 250;
const TOO_LARGE = 'the file is larger than 2 MiB, so it is not a workflow file: choose another one';
const NOT_SAVED = 'Save first: the JSON holds the saved workflow.';

export function openCopy(store) {
  const { name } = graphOf(store);
  const dialog = store.ctx.openDialog(copyDialog({ from: store.id, source: name, name: copyName(store, name) }));
  dialog.querySelector('#wf-copy-name').select();
}

export const copyNow = (store, form) => submit(store, form, name => store.ctx.api.forkWorkflow({ from: form.dataset.from, name }), 'The copy is saved. You can edit it now.');

export const importNow = (store, form) => submit(store, form, name => store.ctx.api.importWorkflow({ text: store.incoming.checked.text, name }), 'The import is saved. You can edit it now.');

const submit = (store, form, send, notice) => {
  const name = form.elements.name.value;
  const refused = nameRefusal(store, name);
  return refused ? showNameError(form, refused) : sendName(store, form, send(name.trim()), notice);
};

function showNameError(form, message) {
  const field = form.elements.name;
  const error = form.querySelector(`#${field.id}-error`);
  field.setAttribute('aria-invalid', String(Boolean(message)));
  Object.assign(error, { textContent: message, hidden: !message });
  return message && field.focus();
}

const asError = error => ({ error });
async function answerOf(form, reply) {
  const button = form.querySelector('.primary');
  button.disabled = true;
  const answer = await reply.catch(asError);
  button.disabled = false;
  return answer;
}

async function sendName(store, form, reply, notice) {
  const dialog = form.closest('dialog');
  showNameError(form, '');
  const answer = await answerOf(form, reply);
  return answer.error ? showNameError(form, answer.error.message) : openAnswer(store, dialog, answer, notice);
}

async function openAnswer(store, dialog, answer, notice) {
  dialog.close();
  await store.editor.run(() => adopt(store, answer));
  store.editor.tell(notice);
  store.editor.showCanvas();
}

const readSaved = async (store, use) => isDirty(store) ? store.editor.tell(NOT_SAVED) : use(store, store.ctx.api.exportWorkflow(store.id));

export const exportJson = store => readSaved(store, saveFile);
export const copyJson = store => readSaved(store, copyFile);

async function saveFile(store, reading) {
  const file = await reading;
  store.ctx.download(file);
  store.editor.tell(`Exported ${file.name}.`);
}

const textOf = file => file.text;
const nothing = () => null;
const itself = error => error;
async function copyFile(store, reading) {
  const refusal = store.ctx.copyLater(reading.then(textOf)).then(nothing, itself);
  const { text } = await reading;
  const error = await refusal;
  return error ? copyByHand(store, text, error) : store.editor.tell('Copied the JSON.');
}

function copyByHand(store, text, error) {
  const dialog = store.ctx.openDialog(byHandDialog({ text, reason: error.message }));
  const field = dialog.querySelector('#wf-by-hand');
  field.setSelectionRange(0, field.value.length, 'backward');
  field.scrollTop = 0;
}

export function openImport(store) {
  store.incoming = { turn: 0, timer: 0, checked: null, isNamed: false };
  const dialog = store.ctx.openDialog(IMPORT_DIALOG);
  dialog.ondragover = allowDrop;
  dialog.ondrop = event => takeDrop(store, event);
}

const formIn = dialog => dialog.querySelector('#wf-import-form');
function allowDrop(event) {
  event.preventDefault();
  formIn(event.currentTarget)?.classList.add('is-dropping');
}

function takeDrop(store, event) {
  event.preventDefault();
  const form = formIn(event.currentTarget);
  const [file] = event.dataTransfer.files;
  form?.classList.remove('is-dropping');
  return form && file && readFile(store, form, file);
}

export const chooseFile = (store, field) => field.files.length ? readFile(store, field.form, field.files[0]) : null;

async function readFile(store, form, file) {
  const isTooLarge = file.size > FILE_LIMIT;
  const text = isTooLarge ? '' : leftToRight(await file.text());
  form.querySelector('#wf-import-text').value = text;
  return isTooLarge ? refuseFile(store, form) : checkNow(store, form, text);
}

function refuseFile(store, form) {
  forget(store);
  showAnswer(store, form, { refused: [{ node: null, text: TOO_LARGE }] });
}

export function turnField(field) {
  const text = leftToRight(field.value);
  if (text === field.value) return text;
  const place = leftToRight(field.value.slice(0, field.selectionStart)).length;
  field.value = text;
  field.setSelectionRange(place, place);
  return text;
}

export function checkLater(store, field) {
  const { form } = field;
  const value = turnField(field);
  forget(store);
  showWaiting(form, value);
  store.incoming.timer = setTimeout(checkNow, CHECK_WAIT_MS, store, form, value);
}

export const keepName = store => Object.assign(store.incoming, { isNamed: true });

function forget({ incoming }) {
  clearTimeout(incoming.timer);
  Object.assign(incoming, { turn: incoming.turn + 1, checked: null });
}

async function checkNow(store, form, text) {
  forget(store);
  showWaiting(form, text);
  const answer = text.trim() ? await judge(store, text) : null;
  return answer && form.isConnected && showAnswer(store, form, answer);
}

const refusedBy = error => ({ refused: error.problems.length ? error.problems : [{ node: null, text: error.message }] });
export async function judge(store, text) {
  forget(store);
  const { incoming } = store;
  const { turn } = incoming;
  const answer = await store.ctx.api.checkImport({ text }).catch(refusedBy);
  if (turn !== incoming.turn) return null;
  incoming.checked = answer.refused ? null : { text };
  return answer;
}

function showWaiting(form, text) {
  setReady(form, false);
  form.querySelector('#wf-import-status').textContent = text.trim() ? 'Checking the text…' : '';
  form.querySelector('#wf-import-result').replaceChildren();
}

function setReady(form, isReady) {
  form.elements.name.disabled = !isReady;
  form.querySelector('.primary').disabled = !isReady;
}

const showAnswer = (store, form, answer) => answer.refused ? showRefusal(form, answer.refused) : showPreview(store, form, answer);

function showRefusal(form, problems) {
  setReady(form, false);
  form.querySelector('#wf-import-text').setAttribute('aria-invalid', 'true');
  form.querySelector('#wf-import-status').textContent = refusedText(problems);
  form.querySelector('#wf-import-result').innerHTML = refusalMarkup(problems);
}

function showPreview(store, form, answer) {
  const { name } = form.elements;
  setReady(form, true);
  form.querySelector('#wf-import-text').removeAttribute('aria-invalid');
  form.querySelector('#wf-import-status').textContent = readyText(answer);
  form.querySelector('#wf-import-result').innerHTML = previewMarkup(answer, store.list);
  name.value = store.incoming.isNamed ? name.value : answer.suggested_name;
}
