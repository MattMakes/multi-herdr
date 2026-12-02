import { esc } from './format.js';

const TOAST_MS = 4000;
const UNDO_MS = 8000;

export const SHORTCUTS = [
  ['/', 'Focus the filter bar'],
  ['g o', 'Overview'],
  ['g p', 'Pools'],
  ['g t', 'Teammates'],
  ['g s', 'Sessions'],
  ['g e', 'Explore'],
  ['g y or g Shift+S', 'System'],
  ['r', 'Refresh the collector'],
  ['?', 'Show or hide this help'],
  ['Esc', 'Close a dialog, else remove the newest filter'],
  ['Enter', 'Activate a focused chart mark or row'],
  ['← →', 'Move the time brush by 1 day']
];

const shortcutRow = ([keys, text]) => `<dt><kbd>${esc(keys)}</kbd></dt><dd>${esc(text)}</dd>`;

export const helpMarkup = () => `<div class="drawer-head"><h2 id="help-title">Keyboard shortcuts</h2><button data-close="help">Close</button></div>
<dl class="help-list">${SHORTCUTS.map(shortcutRow).join('')}</dl>`;

const backButton = back => back ? `<div><button class="text-button" data-teammate-drawer="${esc(back)}">← Back to ${esc(back)}</button></div>` : '';
export const drawerMarkup = (html, back) => `<div class="stack">${backButton(back)}${html}</div>`;

const isOutside = (rect, event) =>
  event.clientX < rect.left || event.clientX > rect.right || event.clientY < rect.top || event.clientY > rect.bottom;

function closeOnBackdrop(event) {
  const dialog = event.currentTarget;
  if (event.target === dialog && isOutside(dialog.getBoundingClientRect(), event)) dialog.close();
}

function restoreFocus(dialog, focus) {
  const target = focus.get(dialog);
  focus.delete(dialog);
  if (target?.isConnected) target.focus({ preventScroll: true });
}

function wire(dialog, focus) {
  dialog.addEventListener('click', closeOnBackdrop);
  dialog.addEventListener('close', () => restoreFocus(dialog, focus));
}

function show(dialog, html, focus) {
  if (!dialog.open) focus.set(dialog, dialog.ownerDocument.activeElement);
  dialog.innerHTML = html;
  if (!dialog.open) dialog.showModal();
}

const sortButtons = dialog => [...dialog.querySelectorAll('[data-sort]')];
const focusedSort = dialog => sortButtons(dialog).indexOf(dialog.ownerDocument.activeElement);

function keepSortFocus(dialog, index) {
  sortButtons(dialog)[index]?.focus({ preventScroll: true });
}

function focusStart(dialog) {
  dialog.scrollTop = 0;
  dialog.querySelector('[data-close]')?.focus({ preventScroll: true });
}

function toastContent(doc, message, undo) {
  const text = doc.createElement('span');
  text.textContent = message;
  if (!undo) return [text];
  const button = doc.createElement('button');
  button.textContent = 'Undo';
  button.dataset.undo = '';
  return [text, button];
}

export function createDialogs(doc) {
  const focus = new Map();
  const drawer = doc.getElementById('drawer');
  const modal = doc.getElementById('modal');
  const help = doc.getElementById('help');
  const toastBox = doc.getElementById('toast');
  const route = { key: null, timer: null, undo: null };
  for (const dialog of [drawer, modal, help]) wire(dialog, focus);

  function showDrawer(key, html, back) {
    const same = drawer.open && route.key === key;
    const index = same ? focusedSort(drawer) : -1;
    route.key = key;
    show(drawer, drawerMarkup(html, back), focus);
    if (same) keepSortFocus(drawer, index);
    else focusStart(drawer);
  }

  function openModal(html) {
    show(modal, html, focus);
    modal.querySelector('input,select,textarea,button')?.focus();
    return modal;
  }

  function toggleHelp() {
    if (help.open) help.close();
    else show(help, helpMarkup(), focus);
  }

  function hideToast() {
    toastBox.hidden = true;
    route.undo = null;
  }

  function toast(message, { undo } = {}) {
    toastBox.replaceChildren(...toastContent(doc, message, undo));
    toastBox.hidden = false;
    route.undo = undo ?? null;
    clearTimeout(route.timer);
    route.timer = setTimeout(hideToast, undo ? UNDO_MS : TOAST_MS);
  }

  function undoToast() {
    const undo = route.undo;
    hideToast();
    undo?.();
  }

  toastBox.addEventListener('click', event => event.target.closest('[data-undo]') && undoToast());
  drawer.addEventListener('close', () => { route.key = null; });

  return {
    showDrawer,
    closeDrawer: () => drawer.open && drawer.close(),
    drawerOpen: () => drawer.open,
    openModal,
    toggleHelp,
    toast,
    openDialog: () => doc.querySelector('dialog[open]')
  };
}
