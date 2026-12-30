import { esc } from './format.js';

const KIB = 1024;
const SHOWN_KIB = 256;
const REFUSALS = {
  403: 'The run board does not show this file.',
  404: 'The file is not on disk, and the task ledger has no copy of it.'
};
const FAILED = 'Could not load the file.';

const store = { opened: null, shownRun: '' };

const kibText = bytes => `${Math.ceil(bytes / KIB)} KiB`;
const truncation = data => data.truncated ? `<p class="note">Showing the first ${SHOWN_KIB} KiB of ${kibText(data.total_bytes)}.</p>` : '';
const closeButton = () => '<button class="rb-small" data-action="run-file-close" aria-label="Close the file">Close</button>';
const head = (path, badges) => `<div class="rb-file-head"><h2>${esc(path)}</h2>${badges}${closeButton()}</div>`;
const badges = data => `<span class="rb-pill">${esc(data.source)}</span><span class="rb-pill rb-pill-dim">${esc(data.kind)}</span>`;

const content = view => `${head(view.path, badges(view.data))}${truncation(view.data)}<pre class="rb-file">${esc(view.data.content)}</pre>`;
const refusal = view =>
  `${head(view.path, '')}<p class="form-error" role="alert">${esc(REFUSALS[view.error.status] ?? FAILED)} ${esc(view.error.message)}</p>`;
const loading = view => `${head(view.path, '')}<p class="note" role="status">Loading the file.</p>`;

const shape = view => view.error ? refusal : (view.data ? content : loading);
const render = view => `<div class="card rb-card">${shape(view)(view)}</div>`;

const keyOf = (run, task) => `${run} ${task ?? ''}`;

function panel(run, task) {
  store.shownRun = run;
  return store.opened?.key === keyOf(run, task) ? render(store.opened.view) : '';
}

const hasValue = ([, value]) => Boolean(value);
const requestOf = dataset => Object.fromEntries([['path', dataset.path], ['task', dataset.task], ['source', dataset.source]].filter(hasValue));
const rootOf = element => element.closest('[data-part="runs"]');
const panelOf = element => rootOf(element).querySelector('#rb-file-panel');

function show(element, opened) {
  store.opened = opened;
  panelOf(element).innerHTML = render(opened.view);
}

const loaded = (opened, data) => ({ ...opened, view: { path: opened.view.path, data } });
const refused = (opened, error) => ({ ...opened, view: { path: opened.view.path, error: { status: error.status, message: error.message } } });

function present(element, next) {
  show(element, next);
  panelOf(element).focus();
}

const settle = (element, opened, next) => store.opened === opened && present(element, next);

async function open(element, ctx) {
  const run = ctx.state.runs.run || store.shownRun;
  const opened = { key: keyOf(run, element.dataset.task), view: { path: element.dataset.path } };
  show(element, opened);
  const next = await ctx.api.runFile(run, requestOf(element.dataset)).then(data => loaded(opened, data), error => refused(opened, error));
  settle(element, opened, next);
}

function close(element) {
  const root = rootOf(element);
  store.opened = null;
  root.querySelector('#rb-file-panel').innerHTML = '';
  root.querySelector('#rb-dive-files').focus();
}

export default { render, panel, actions: { 'run-file-open': open, 'run-file-close': close } };
