import { Editor, askToLeave } from './workflows/editor.js';
import { checkLater, chooseFile, copyNow, importNow, keepName } from './workflows/share.js';
import { createStore, discard, isDirty, loadStore, removeWorkflow, save } from './workflows/store.js';

const HEAD = { title: 'Workflows', intro: 'Link skills into a named workflow. Then tell the orchestrator to run it by its name.' };
const TAG = 'workflow-editor';
const store = createStore();

const isPageKey = (event, body) => event.target === body && Boolean(store.editor.canvas.pointer);

function fulfilRequest() {
  const { request } = store;
  store.request = null;
  return request && store.editor.fulfil(request);
}

export function requestWorkflow(request) {
  store.request = request;
  return store.editor?.host.isConnected && fulfilRequest();
}

function defineEditor(registry, Base) {
  registry.define(TAG, class extends Base {
    connectedCallback() {
      this.stop = new AbortController();
      store.editor = new Editor(this, store);
      fulfilRequest();
      this.ownerDocument.addEventListener('keydown', this.onPageKey.bind(this), { signal: this.stop.signal });
    }

    onPageKey(event) {
      return isPageKey(event, this.ownerDocument.body) && store.editor.onKey(event);
    }

    disconnectedCallback() {
      this.stop.abort();
    }
  });
}

if (globalThis.customElements) defineEditor(globalThis.customElements, globalThis.HTMLElement);

const load = (ctx, signal) => loadStore(store, ctx, signal);

function render(data, ctx) {
  store.ctx = ctx;
  store.wasWritable = ctx.api.canWrite();
  return `<${TAG} class="rb-layout wf-layout"></${TAG}>`;
}

function live(ctx) {
  store.ctx = ctx;
  if (store.wasWritable === ctx.api.canWrite()) return;
  store.wasWritable = ctx.api.canWrite();
  store.editor.paint();
}

const closeDialog = element => element.closest('dialog').close();

function leaveNow() {
  const go = store.leave;
  store.leave = null;
  go();
}

async function saveAndLeave(element) {
  closeDialog(element);
  const isSaved = await save(store);
  store.editor.paint();
  if (isSaved) leaveNow();
}

function discardAndLeave(element) {
  closeDialog(element);
  discard(store);
  leaveNow();
}

async function deleteNow(element) {
  closeDialog(element);
  await store.editor.run(removeWorkflow);
}

const SHARE_ACTIONS = {
  'wf-copy-now': copyNow, 'wf-import-now': importNow, 'wf-import-file': chooseFile, 'wf-import-text': checkLater, 'wf-import-name': keepName
};
const withStore = ([name, run]) => [name, element => run(store, element)];

export default {
  ...HEAD,
  load,
  render,
  live,
  unsaved: () => store.opened && isDirty(store),
  askToLeave: (ctx, go) => askToLeave(store, go),
  actions: { ...Object.fromEntries(Object.entries(SHARE_ACTIONS).map(withStore)), 'wf-leave-save': saveAndLeave, 'wf-leave-discard': discardAndLeave, 'wf-delete-now': deleteNow }
};
