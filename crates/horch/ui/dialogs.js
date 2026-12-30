import { esc } from './format.js';
import { PLAIN_KEYS, VIEWS } from './state.js';

const TOAST_MS = 4000;
const UNDO_MS = 8000;

const otherKey = key => key ? ` (also g Shift+${key})` : '';
const viewShortcut = ([, name, key, other]) => [`g ${key}`, `${name}${otherKey(other)}`];
const plainShortcut = ([key, , text]) => [key, text];
const VIEW_SHORTCUTS = VIEWS.map(viewShortcut);
const ACTION_SHORTCUTS = [
  ...PLAIN_KEYS.map(plainShortcut),
  ['Esc', 'Close a dialog, else go back 1 level of a deep dive, else remove the newest filter'],
  ['Enter', 'Activate a focused chart mark or row'],
  ['← →', 'Move the time brush by 1 day']
];

const keyCap = key => `<kbd>${esc(key)}</kbd>`;
const keyCaps = keys => keys.split(' ').map(keyCap).join(' ');
const shortcutRow = ([keys, text]) => `<dt>${keyCaps(keys)}</dt><dd>${esc(text)}</dd>`;
const shortcutGroup = (name, rows) => `<section><h3>${name}</h3><dl class="help-list">${rows.map(shortcutRow).join('')}</dl></section>`;

export const helpMarkup = () => `<div class="drawer-head"><h2 id="help-title">Keyboard shortcuts</h2><button data-close="help">Close</button></div>
${shortcutGroup('Views', VIEW_SHORTCUTS)}${shortcutGroup('Actions', ACTION_SHORTCUTS)}`;

const backButton = back => back ? `<div><button class="text-button" data-teammate-drawer="${esc(back)}">← Back to ${esc(back)}</button></div>` : '';
export const drawerMarkup = (html, back) => `<div class="stack">${backButton(back)}${html}</div>`;

const isOutside = (rect, event) =>
  event.clientX < rect.left || event.clientX > rect.right || event.clientY < rect.top || event.clientY > rect.bottom;
const backdropClick = event => event.target === event.currentTarget && isOutside(event.currentTarget.getBoundingClientRect(), event);
const closeOnBackdrop = event => backdropClick(event) && event.currentTarget.close();

const sortButtons = dialog => [...dialog.querySelectorAll('[data-sort]')];
const focusedSort = dialog => sortButtons(dialog).indexOf(dialog.ownerDocument.activeElement);
const focusQuietly = element => element?.focus({ preventScroll: true });

const isFocusFree = ({ activeElement, body }, dialog) => !activeElement || activeElement === body || dialog.contains(activeElement);

function focusStart(dialog) {
  dialog.scrollTop = 0;
  focusQuietly(dialog.querySelector('[data-close]'));
}

const undoButton = doc => Object.assign(doc.createElement('button'), { textContent: 'Undo', className: 'undo' });
const messageSpan = (doc, message) => Object.assign(doc.createElement('span'), { textContent: message });
const toastContent = (doc, message, undo) => undo ? [messageSpan(doc, message), undoButton(doc)] : [messageSpan(doc, message)];

export class Dialogs {
  constructor(doc) {
    this.doc = doc;
    this.drawer = doc.getElementById('drawer');
    this.modal = doc.getElementById('modal');
    this.help = doc.getElementById('help');
    this.toastBox = doc.getElementById('toast');
    this.returnFocus = new Map();
    this.drawerKey = null;
    this.toastTimer = null;
    this.undo = null;
    [this.drawer, this.modal, this.help].forEach(this.wire, this);
    this.toastBox.addEventListener('click', this.onToastClick.bind(this));
  }

  wire(dialog) {
    dialog.addEventListener('click', closeOnBackdrop);
    dialog.addEventListener('close', this.onClose.bind(this, dialog));
  }

  onClose(dialog) {
    return dialog.open || this.finishClose(dialog);
  }

  finishClose(dialog) {
    const target = this.returnFocus.get(dialog);
    this.returnFocus.delete(dialog);
    this.drawerKey = dialog === this.drawer ? null : this.drawerKey;
    if (target?.isConnected && isFocusFree(this.doc, dialog)) focusQuietly(target);
  }

  show(dialog, html) {
    const opening = !dialog.open;
    dialog.innerHTML = html;
    return opening && this.reveal(dialog);
  }

  reveal(dialog) {
    this.returnFocus.set(dialog, this.doc.activeElement);
    dialog.showModal();
  }

  showDrawer(key, html, back) {
    const same = this.drawer.open && this.drawerKey === key;
    const index = same ? focusedSort(this.drawer) : -1;
    this.drawerKey = key;
    this.show(this.drawer, drawerMarkup(html, back));
    return same ? focusQuietly(sortButtons(this.drawer)[index]) : focusStart(this.drawer);
  }

  closeDrawer() {
    return this.drawer.open && this.drawer.close();
  }

  openModal(html) {
    this.show(this.modal, html);
    this.modal.setAttribute('aria-label', this.modal.querySelector('h2')?.textContent ?? 'Dialog');
    this.modal.querySelector('input,select,textarea,button')?.focus();
    return this.modal;
  }

  toggleHelp() {
    return this.help.open ? this.help.close() : this.show(this.help, helpMarkup());
  }

  openDialog() {
    return this.doc.querySelector('dialog[open]');
  }

  toast(message, { undo } = {}) {
    this.toastBox.replaceChildren(...toastContent(this.doc, message, undo));
    this.toastBox.hidden = false;
    this.undo = undo ?? null;
    clearTimeout(this.toastTimer);
    this.toastTimer = setTimeout(this.hideToast.bind(this), undo ? UNDO_MS : TOAST_MS);
  }

  hideToast() {
    this.toastBox.hidden = true;
    this.undo = null;
  }

  onToastClick(event) {
    const undo = event.target.closest('.undo') ? this.undo : null;
    return undo && this.runUndo(undo);
  }

  runUndo(undo) {
    this.hideToast();
    undo();
  }
}
