import { GraphCanvas } from '../../canvas/canvas.js';
import { NODE_W, PORT_Y } from '../../canvas/layout.js';
import { rewrite } from '../../canvas/markup.js';
import { revealing, toGraph } from '../../canvas/viewport.js';
import { canvasModel, titleOf } from './cards.js';
import { LIMITS, addPicked, connect, disconnect, link, linkRefusal, nodeOf, removeNode, updateNode } from './graph.js';
import { redo, undo } from './history.js';
import { KEYS_MARKUP, LEAVE_MARKUP, bannerMarkup, chooserMarkup, deleteMarkup, inspectorMarkup, listMarkup, outlineMarkup, startMarkup, toolbarMarkup } from './panels.js';
import { linkedTeammates } from './parts.js';
import { SkillPicker } from './picker.js';
import * as model from './store.js';

const PHONE = '(max-width: 540px)';
const SHELL = `<aside class="rb-picker" aria-label="Workflows"><div data-region="chooser"></div><div class="stack wf-list-body" id="wf-list-body"><div class="stack" data-region="start"></div><label for="wf-filter">Search workflows<input id="wf-filter" type="search" data-field="search" autocomplete="off"></label><div class="stack" data-region="list" role="group" aria-label="Workflows. The arrow keys go from one to the next."></div></div></aside>
<section class="rb-main wf-main" aria-label="Editor"><div class="rb-bar wf-bar" data-region="toolbar"></div><div data-region="banner"></div>
<div class="wf-stage" role="application" aria-label="Workflow canvas. The nodes and links are also a text list below."></div></section>
<aside class="card wf-inspector" aria-label="Details" data-region="inspector"></aside>
<div class="wf-texts"><details class="rb-ideas" id="wf-outline"><summary>Nodes and links as text</summary><div data-region="outline"></div></details><details class="rb-ideas"><summary>Keys of the canvas</summary>${KEYS_MARKUP}</details></div>`;

const REGIONS = { chooser: chooserMarkup, start: startMarkup, list: listMarkup, toolbar: toolbarMarkup, banner: bannerMarkup, outline: outlineMarkup, inspector: inspectorMarkup };

const isLost = (graph, selection) => selection?.edge
  ? !graph.edges.some(edge => edge.from === selection.edge.from && edge.to === selection.edge.to)
  : Boolean(selection) && !nodeOf(graph, selection.node);
const isTyping = target => Boolean(target.closest('input, textarea, select, button, summary'));

const HOOKS = {
  onSelect: (editor, selection) => editor.keepSelection(selection),
  onMove: (editor, id, place, group) => editor.change(updateNode(editor.graph(), id, place), group),
  onConnect: (editor, pair, old) => editor.apply(link(editor.graph(), old, pair), old ? { edge: pair } : editor.store.selection),
  onDropOutside: (editor, point, fixed) => editor.openPicker(point, { ...fixed, isWire: true }),
  onBlank: (editor, point) => editor.openPicker(point, null),
  onView: (editor, viewport) => editor.keepViewport(viewport),
  refusal: (editor, pair, old) => linkRefusal(editor.graph(), old, pair)
};
const boundTo = editor => ([name, run]) => [name, run.bind(null, editor)];
const hooksOf = editor => Object.fromEntries(Object.entries(HOOKS).map(boundTo(editor)));

const FULL = `A workflow has at most ${LIMITS.nodes} nodes.`;
const hasCommandKey = event => event.metaKey || event.ctrlKey;
const commandFor = event => hasCommandKey(event) ? COMMAND_KEYS[event.key.toLowerCase()] : null;
const isPlainKey = event => !hasCommandKey(event) && !event.altKey && !isTyping(event.target);
const runFor = event => commandFor(event) ?? (isPlainKey(event) ? STAGE_KEYS[event.key] : null);

const openNow = (editor, { id, skill }) => id ? editor.openFromList(id) : editor.startWith(skill);
const reading = id => store => model.openWorkflow(store, id);
const closeList = async store => {
  store.isListOpen = false;
};
const openRequest = (store, request) => openNow(store.editor, request);

const twinOf = (fresh, live) => fresh.querySelector(`#${CSS.escape(live.id)}`);
const holds = element => child => child.contains(element);
function rewriteAround(region, live, fresh, twin) {
  if (region === live) return;
  const [kept, copy] = [[...region.children].find(holds(live)), [...fresh.children].find(holds(twin))];
  rewriteAround(kept, live, copy, twin);
  const nodes = [...fresh.childNodes];
  [...region.childNodes].filter(node => node !== kept).forEach(node => node.remove());
  kept.before(...nodes.slice(0, nodes.indexOf(copy)));
  kept.after(...nodes.slice(nodes.indexOf(copy) + 1));
}

function rewriteBesideChoice(region, markup) {
  const live = region.querySelector('select[id]:focus');
  const fresh = region.cloneNode(false);
  fresh.innerHTML = markup;
  const twin = live && twinOf(fresh, live);
  return twin && twin.value === live.value ? rewriteAround(region, live, fresh, twin) : rewrite(region, markup);
}

export class Editor {
  constructor(host, store) {
    Object.assign(this, { host, store, written: {}, picker: null });
    host.innerHTML = SHELL;
    host.querySelector('#wf-filter').value = store.search;
    this.canvas = new GraphCanvas(host.querySelector('.wf-stage'), hooksOf(this));
    host.addEventListener('click', this.onClick.bind(this));
    host.addEventListener('input', this.onInput.bind(this));
    host.addEventListener('keydown', this.onKey.bind(this));
    this.canvas.stage.addEventListener('pointerdown', this.onStageDown.bind(this));
    this.canvas.stage.addEventListener('pointerup', this.revealNode.bind(this));
    host.querySelector('#wf-outline').open = matchMedia(PHONE).matches;
    this.paint();
    this.learn();
  }

  graph() {
    return model.graphOf(this.store);
  }

  keepSelection(selection) {
    const wasOpen = this.isPanelOpen;
    this.store.selection = selection;
    const view = model.viewOf(this.store);
    this.frame(view);
    this.write('toolbar', toolbarMarkup(view));
    this.write('inspector', inspectorMarkup(view));
    this.isRevealWanted = this.isPanelOpen && !wasOpen;
    return this.canvas.gesture || this.revealNode();
  }

  frame(view) {
    this.isPanelOpen = view.isAboutOpen || Boolean(view.selection);
    this.host.classList.toggle('is-panel-open', this.isPanelOpen);
    this.host.classList.toggle('is-list-open', view.isListOpen);
  }

  revealNode() {
    const node = this.isRevealWanted && this.selectedNode();
    this.isRevealWanted = false;
    return node && this.canvas.setViewport(revealing(this.canvas.viewport, node, this.canvas.size()));
  }

  keepViewport(viewport) {
    this.store.viewport = viewport;
  }

  paint(typedIn) {
    const view = model.viewOf(this.store);
    this.frame(view);
    Object.keys(REGIONS).forEach(name => this.write(name, REGIONS[name](view), name === typedIn));
    Object.assign(this.canvas, { selection: view.selection, viewport: view.viewport });
    this.canvas.show(canvasModel(view));
  }

  write(name, markup, keepsDom) {
    const isNew = this.written[name] !== markup;
    this.written[name] = markup;
    return isNew && !keepsDom && rewriteBesideChoice(this.host.querySelector(`[data-region="${name}"]`), markup);
  }

  change(graph, group, typedIn) {
    model.change(this.store, graph, group);
    this.canvas.say('');
    this.settle(typedIn);
  }

  settle(typedIn) {
    this.store.selection = isLost(this.graph(), this.store.selection) ? null : this.store.selection;
    this.paint(typedIn);
    this.learn();
  }

  async learn() {
    const isNew = await model.learnLinks(this.store);
    return isNew && this.store.editor.showLinks();
  }

  showLinks() {
    this.paint();
    this.picker?.refresh();
  }

  apply({ graph, refused }, selection) {
    return refused ? this.refuse(refused) : this.accept(graph, selection);
  }

  refuse(reason) {
    this.canvas.say(reason);
    this.written.inspector = null;
    this.paint();
  }

  accept(graph, selection) {
    this.store.selection = selection;
    this.change(graph);
  }

  travel(move) {
    return model.canEdit(this.store) && this.goBackTo(move(this.store.history));
  }

  goBackTo(history) {
    model.setHistory(this.store, history);
    this.canvas.say('');
    this.settle();
  }

  select(selection) {
    this.canvas.choose(selection);
  }

  selectedNode() {
    return nodeOf(this.graph(), this.store.selection?.node);
  }

  openPicker(point, near) {
    return model.canEdit(this.store) && this.pickOrRefuse(point, near);
  }

  pickOrRefuse(point, near) {
    return this.graph().nodes.length < LIMITS.nodes ? this.showPicker(point, near) : this.canvas.say(FULL);
  }

  showPicker(point, near) {
    this.closePicker();
    const node = nodeOf(this.graph(), near?.id);
    this.picker = new SkillPicker(this.canvas, {
      store: this.store, point, spot: toGraph(this.canvas.viewport, point), near: node && { ...near, skill: node.skill }, onPick: this.addSkill.bind(this)
    });
  }

  openPickerForSelection(point) {
    const node = this.selectedNode();
    this.openPicker(point, node ? { id: node.id, side: 'out', isWire: false } : null);
  }

  closePicker() {
    this.picker?.close();
    this.picker = null;
  }

  async addSkill(row, picker) {
    this.closePicker();
    await model.learnLinks(this.store, [row.id]);
    const teammate = picker.teammate || (linkedTeammates(this.store.parts, this.store.known, row.id)[0] ?? '');
    return row.place === 'replace' ? this.replaceSkill(picker.near.id, row.id, teammate) : this.addNode(row, picker, teammate);
  }

  replaceSkill(id, skill, teammate) {
    this.change(updateNode(this.graph(), id, { skill, teammate }));
    this.canvas.goTo(id);
  }

  addNode(row, picker, teammate) {
    const added = addPicked(this.graph(), row, picker, teammate);
    this.change(added);
    this.canvas.goTo(added.nodes.at(-1).id);
  }

  deleteSelection() {
    const { selection } = this.store;
    if (!selection || !model.canEdit(this.store)) return;
    const { node, edge } = selection;
    const notice = node ? `Deleted ${titleOf(this.selectedNode())}. Undo brings it back.` : 'Deleted the link.';
    this.change(node ? removeNode(this.graph(), node) : disconnect(this.graph(), edge.from, edge.to));
    this.canvas.say(notice);
    this.canvas.focus();
  }

  onStageDown(event) {
    return !event.target.closest('.wf-picker') && this.closePicker();
  }

  onClick(event) {
    const option = event.target.closest('[data-pick]');
    return option ? this.picker.pick(Number(option.dataset.pick)) : this.press(event.target.closest('[data-wf]'));
  }

  press(button) {
    return button && CLICKS[button.dataset.wf](this, button.dataset);
  }

  onInput({ target }) {
    return target.id === 'wf-search' ? this.picker.search() : FIELDS[target.dataset.field]?.(this, target.value, target.dataset);
  }

  onKey(event) {
    const step = event.target.closest('[data-region="list"]') && LIST_STEPS[event.key];
    return step ? this.runKey(event, step) : this.onEditorKey(event);
  }

  onEditorKey(event) {
    return this.picker?.box.contains(event.target) ? this.onPickerKey(event) : this.onStageKey(event);
  }

  onStageKey(event) {
    const run = runFor(event);
    return run && this.runKey(event, run);
  }

  onPickerKey(event) {
    const run = PICKER_KEYS[event.key];
    return run ? this.runKey(event, run) : event.stopPropagation();
  }

  runKey(event, run) {
    event.preventDefault();
    event.stopPropagation();
    run(this, event);
  }

  escape() {
    return this.canvas.gesture ? this.canvas.cancelGesture() : this.deselect();
  }

  deselect() {
    this.select(null);
    this.canvas.focus();
  }

  stepInList(by) {
    const rows = [...this.host.querySelectorAll('[data-region="list"] .rb-run')];
    const index = rows.findIndex(row => row.tabIndex === 0);
    const next = rows[Math.max(0, Math.min(rows.length - 1, index + by))];
    rows[index].tabIndex = -1;
    next.tabIndex = 0;
    next.focus();
  }

  toggleList() {
    this.store.isListOpen = !this.store.isListOpen;
    this.paint();
  }

  showAbout() {
    this.store.isAboutOpen = true;
    this.select(null);
    this.focusField('wf-panel-title');
  }

  hidePanel() {
    this.store.isAboutOpen = false;
    this.deselect();
  }

  toggleAbout() {
    return this.store.isAboutOpen && !this.store.selection ? this.hidePanel() : this.showAbout();
  }

  focusPanel() {
    return this.store.selection ? this.focusField('wf-panel-title') : this.showAbout();
  }

  async openFromList(id) {
    const { isListOpen } = this.store;
    await this.run(id === this.store.id ? closeList : reading(id));
    return isListOpen && !this.store.isListOpen && this.store.editor.showCanvas();
  }

  showCanvas() {
    this.host.querySelector('.wf-main').scrollIntoView();
    this.canvas.focus();
  }

  focusField(id) {
    this.host.querySelector(`#${id}`)?.focus();
  }

  async run(work) {
    const pending = work(this.store);
    this.store.editor.paint();
    await pending.catch(error => this.store.ctx.toast(error.message));
    this.store.editor.written.inspector = null;
    this.store.editor.settle();
  }

  async save() {
    return model.canEdit(this.store) && model.isDirty(this.store) && this.saveNow();
  }

  async saveNow() {
    await this.run(model.save);
    return this.store.field === 'name' && this.store.editor.askForName();
  }

  askForName() {
    this.showAbout();
    this.focusField('wf-name');
  }

  leaveFor(go) {
    return model.isDirty(this.store) ? askToLeave(this.store, go) : go();
  }

  fulfil(request) {
    return this.leaveFor(openRequest.bind(null, this.store, request));
  }

  startWith(skill) {
    if (!model.canWrite(this.store)) return this.canvas.say('This page only reads now, so it cannot start a workflow.');
    model.startNew(this.store);
    this.paint();
    return this.addSkill({ id: skill, place: null }, { near: null, spot: { x: 0, y: PORT_Y }, teammate: '' });
  }
}

export function askToLeave(store, go) {
  store.leave = go;
  store.ctx.openDialog(LEAVE_MARKUP);
}

const backToCanvas = editor => {
  editor.closePicker();
  editor.canvas.focus();
};
const PICKER_KEYS = {
  ArrowDown: editor => editor.picker.step(1), ArrowUp: editor => editor.picker.step(-1), Enter: editor => editor.picker.pickFound(), Escape: backToCanvas, Tab: backToCanvas
};
const LIST_STEPS = {
  ArrowDown: editor => editor.stepInList(1), ArrowUp: editor => editor.stepInList(-1),
  Home: editor => editor.stepInList(-Infinity), End: editor => editor.stepInList(Infinity)
};
const COMMAND_KEYS = {
  z: (editor, event) => editor.travel(event.shiftKey ? redo : undo), y: editor => editor.travel(redo), s: editor => editor.save()
};
const middleOf = canvas => ({ x: canvas.middle().x - NODE_W / 2, y: canvas.middle().y / 2 });
const STAGE_KEYS = {
  ' ': editor => editor.openPickerForSelection(editor.canvas.pointer ?? middleOf(editor.canvas)),
  Enter: editor => editor.focusPanel(), l: editor => editor.focusField('wf-link-out'),
  Delete: editor => editor.deleteSelection(), Backspace: editor => editor.deleteSelection(), Escape: editor => editor.escape()
};

const openNew = editor => {
  model.startNew(editor.store);
  editor.store.editor.settle();
  editor.store.editor.focusField('wf-name');
};
const CLICKS = {
  open: (editor, { id }) => editor.fulfil({ id }),
  new: editor => editor.leaveFor(() => openNew(editor)),
  list: editor => editor.toggleList(),
  about: editor => editor.toggleAbout(),
  problems: editor => editor.showAbout(),
  close: editor => editor.hidePanel(),
  undo: editor => editor.travel(undo),
  redo: editor => editor.travel(redo),
  add: editor => editor.openPickerForSelection(middleOf(editor.canvas)),
  save: editor => editor.save(),
  theirs: editor => editor.run(store => model.openWorkflow(store, store.id)),
  overwrite: editor => editor.run(model.overwrite),
  select: (editor, { id }) => editor.canvas.goTo(id),
  unlink: (editor, { from, to }) => editor.change(disconnect(editor.graph(), from, to)),
  delete: editor => editor.deleteSelection(),
  skill: (editor, { id }) => editor.store.ctx.openSkill(id),
  teammate: (editor, { id }) => editor.store.ctx.openTeammate(id),
  'ask-delete': editor => editor.store.ctx.openDialog(deleteMarkup(editor.graph().name))
};

const typeInto = (editor, patch, group) => editor.change({ ...editor.graph(), ...patch }, group, 'inspector');
const moveEnd = (editor, end, id) => {
  const { edge } = editor.store.selection;
  const next = { ...edge, [end]: id };
  editor.apply(link(editor.graph(), edge, next), { edge: next });
};
const linkNodes = (editor, from, to) => editor.apply(connect(editor.graph(), from, to), editor.store.selection);
const FIELDS = {
  search(editor, value) {
    editor.store.search = value;
    editor.paint();
  },
  name: (editor, value) => typeInto(editor, { name: value }, 'name'),
  description: (editor, value) => typeInto(editor, { description: value }, 'description'),
  instructions: (editor, value, { of }) => editor.change(updateNode(editor.graph(), of, { instructions: value }), `instructions:${of}`, 'inspector'),
  teammate: (editor, value, { of }) => editor.change(updateNode(editor.graph(), of, { teammate: value })),
  'link-in': (editor, value) => linkNodes(editor, value, editor.store.selection.node),
  'link-out': (editor, value) => linkNodes(editor, editor.store.selection.node, value),
  'end-from': (editor, value) => moveEnd(editor, 'from', value),
  'end-to': (editor, value) => moveEnd(editor, 'to', value)
};
