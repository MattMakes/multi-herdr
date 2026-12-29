import { GraphCanvas } from '../../canvas/canvas.js';
import { COLUMN, NODE_W, PORT_Y, ROW, freePlace, snap, sourcesOf, targetsOf } from '../../canvas/layout.js';
import { toGraph } from '../../canvas/viewport.js';
import { canvasModel, titleOf } from './cards.js';
import { LIMITS, addNode, connect, disconnect, link, linkRefusal, nodeOf, removeNode, updateNode } from './graph.js';
import { redo, undo } from './history.js';
import { KEYS_MARKUP, LEAVE_MARKUP, bannerMarkup, deleteMarkup, inspectorMarkup, listMarkup, outlineMarkup, toolbarMarkup } from './panels.js';
import { linkedTeammates } from './parts.js';
import { SkillPicker } from './picker.js';
import * as model from './store.js';

const SHELL = `<aside class="rb-picker" aria-label="Workflows"><button data-wf="new" id="wf-new">New workflow</button><label for="wf-filter">Search workflows<input id="wf-filter" type="search" data-field="search" autocomplete="off"></label><div class="stack" data-region="list"></div></aside>
<section class="rb-main wf-main" aria-label="Editor"><div class="rb-bar wf-bar" data-region="toolbar"></div><div data-region="banner"></div>
<div class="wf-stage" role="application" aria-label="Workflow canvas. The nodes and links are also a text list below."></div>
<details class="rb-ideas"><summary>Nodes and links as text</summary><div data-region="outline"></div></details><details class="rb-ideas"><summary>Keys of the canvas</summary>${KEYS_MARKUP}</details></section>
<aside class="card wf-inspector" aria-label="Details" data-region="inspector"></aside>`;

const REGIONS = { list: listMarkup, toolbar: toolbarMarkup, banner: bannerMarkup, outline: outlineMarkup, inspector: inspectorMarkup };

const viewOf = store => ({
  ...store, graph: model.graphOf(store), problems: model.problemsOf(store), hints: model.hintsOf(store), isDirty: model.isDirty(store),
  isEditable: model.canEdit(store), isWritable: model.canWrite(store)
});

const isLost = (graph, selection) => selection?.edge
  ? !graph.edges.some(edge => edge.from === selection.edge.from && edge.to === selection.edge.to)
  : Boolean(selection) && !nodeOf(graph, selection.node);
const isTyping = target => Boolean(target.closest('input, textarea, select, button, summary'));

const beside = (graph, node, side) => side === 'in'
  ? { x: node.x - COLUMN, y: node.y + ROW * sourcesOf(graph, node.id).length }
  : { x: node.x + COLUMN, y: node.y + ROW * targetsOf(graph, node.id).length };

export class Editor {
  constructor(host, store) {
    Object.assign(this, { host, store, written: {}, picker: null });
    host.innerHTML = SHELL;
    host.querySelector('#wf-filter').value = store.search;
    this.canvas = new GraphCanvas(host.querySelector('.wf-stage'), this.canvasHooks());
    host.addEventListener('click', this.onClick.bind(this));
    host.addEventListener('input', this.onInput.bind(this));
    host.addEventListener('keydown', this.onKey.bind(this));
    this.canvas.stage.addEventListener('pointerdown', this.onStageDown.bind(this));
    this.paint();
    this.learn();
  }

  canvasHooks() {
    return {
      onSelect: selection => this.keepSelection(selection),
      onMove: (id, place, group) => this.change(updateNode(this.graph(), id, place), group),
      onConnect: (pair, old) => this.apply(link(this.graph(), old, pair), old ? { edge: pair } : this.store.selection),
      onDropOutside: (point, fixed) => this.openPicker(point, { ...fixed, isWire: true }),
      onBlank: point => this.openPicker(point, null),
      onView: viewport => this.keepViewport(viewport),
      refusal: (pair, old) => linkRefusal(this.graph(), old, pair)
    };
  }

  graph() {
    return model.graphOf(this.store);
  }

  keepSelection(selection) {
    this.store.selection = selection;
    this.write('inspector', inspectorMarkup(viewOf(this.store)));
  }

  keepViewport(viewport) {
    this.store.viewport = viewport;
  }

  paint(typedIn) {
    const view = viewOf(this.store);
    Object.keys(REGIONS).forEach(name => this.write(name, REGIONS[name](view), name === typedIn));
    Object.assign(this.canvas, { selection: view.selection, viewport: view.viewport });
    this.canvas.show(canvasModel(view));
  }

  write(name, markup, keepsDom) {
    if (this.written[name] === markup) return;
    this.written[name] = markup;
    if (!keepsDom) this.rewrite(this.host.querySelector(`[data-region="${name}"]`), markup);
  }

  rewrite(region, markup) {
    const active = this.host.ownerDocument.activeElement;
    const focused = region.contains(active) ? active.id : '';
    region.innerHTML = markup;
    if (focused) this.host.querySelector(`#${CSS.escape(focused)}`)?.focus({ preventScroll: true });
  }

  change(graph, group, typedIn) {
    model.change(this.store, graph, group);
    if (this.store.status === 'error') Object.assign(this.store, { status: 'idle', message: '', field: '' });
    this.settle(typedIn);
  }

  settle(typedIn) {
    if (isLost(this.graph(), this.store.selection)) this.store.selection = null;
    this.paint(typedIn);
    this.learn();
  }

  async learn() {
    if (!await model.learnLinks(this.store)) return;
    this.store.editor.paint();
    this.store.editor.picker?.refresh();
  }

  apply({ graph, refused }, selection) {
    if (refused) {
      this.canvas.say(refused);
      this.written.inspector = null;
      return this.paint();
    }
    this.store.selection = selection;
    this.change(graph);
  }

  travel(move) {
    if (!model.canEdit(this.store)) return;
    model.setHistory(this.store, move(this.store.history));
    this.settle();
  }

  select(selection) {
    this.canvas.choose(selection);
  }

  selectedNode() {
    return nodeOf(this.graph(), this.store.selection?.node);
  }

  openPicker(point, near) {
    if (!model.canEdit(this.store)) return;
    if (this.graph().nodes.length >= LIMITS.nodes) return this.canvas.say(`A workflow has at most ${LIMITS.nodes} nodes.`);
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

  addNode(row, { near, spot }, teammate) {
    const side = row.place ?? (near?.isWire ? near.side : null);
    const graph = this.graph();
    const isAtSpot = !side || (near.isWire && side === near.side);
    const place = isAtSpot ? { x: side === 'in' ? spot.x - NODE_W : spot.x, y: spot.y - PORT_Y } : beside(graph, nodeOf(graph, near.id), side);
    const added = addNode(graph, { skill: row.id, teammate, ...freePlace(graph.nodes, { x: snap(place.x), y: snap(place.y) }) });
    const { id } = added.nodes.at(-1);
    const pair = side === 'in' ? [id, near?.id] : [near?.id, id];
    this.change(side ? connect(added, ...pair).graph : added);
    this.canvas.goTo(id);
  }

  deleteSelection() {
    const { selection } = this.store;
    if (!selection || !model.canEdit(this.store)) return;
    const { node, edge } = selection;
    this.canvas.say(node ? `Deleted ${titleOf(this.selectedNode())}. Undo brings it back.` : 'Deleted the link.');
    this.change(node ? removeNode(this.graph(), node) : disconnect(this.graph(), edge.from, edge.to));
    this.canvas.focus();
  }

  onStageDown(event) {
    if (!event.target.closest('.wf-picker')) this.closePicker();
  }

  onClick(event) {
    const option = event.target.closest('[data-pick]');
    if (option) return this.picker.pick(Number(option.dataset.pick));
    const button = event.target.closest('[data-wf]');
    if (button) CLICKS[button.dataset.wf](this, button.dataset);
  }

  onInput({ target }) {
    if (target.id === 'wf-search') return this.picker.search();
    FIELDS[target.dataset.field]?.(this, target.value, target.dataset);
  }

  onKey(event) {
    if (this.picker?.box.contains(event.target)) return this.onPickerKey(event);
    const command = COMMAND_KEYS[event.key.toLowerCase()];
    if ((event.metaKey || event.ctrlKey) && command) return this.runKey(event, command);
    const run = event.metaKey || event.ctrlKey || event.altKey || isTyping(event.target) ? null : STAGE_KEYS[event.key];
    if (run) this.runKey(event, run);
  }

  onPickerKey(event) {
    const run = PICKER_KEYS[event.key];
    if (run) return this.runKey(event, run);
    event.stopPropagation();
  }

  runKey(event, run) {
    event.preventDefault();
    event.stopPropagation();
    run(this, event);
  }

  escape() {
    if (this.canvas.gesture) return this.canvas.cancelGesture();
    this.select(null);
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
    if (!model.canEdit(this.store) || !model.isDirty(this.store)) return;
    await this.run(model.save);
    if (this.store.field === 'name') this.store.editor.askForName();
  }

  askForName() {
    this.select(null);
    this.focusField('wf-name');
  }

  leaveFor(go) {
    return model.isDirty(this.store) ? askToLeave(this.store, go) : go();
  }

  fulfil({ id, skill }) {
    return this.leaveFor(() => id ? this.store.editor.run(store => model.openWorkflow(store, id)) : this.store.editor.startWith(skill));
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
  ArrowDown: editor => editor.picker.step(1), ArrowUp: editor => editor.picker.step(-1), Enter: editor => editor.picker.pick(), Escape: backToCanvas, Tab: backToCanvas
};
const COMMAND_KEYS = {
  z: (editor, event) => editor.travel(event.shiftKey ? redo : undo), y: editor => editor.travel(redo), s: editor => editor.save()
};
const middleOf = canvas => ({ x: canvas.middle().x - NODE_W / 2, y: canvas.middle().y / 2 });
const STAGE_KEYS = {
  ' ': editor => editor.openPickerForSelection(editor.canvas.pointer ?? middleOf(editor.canvas)),
  Enter: editor => editor.focusField('wf-panel-title'), l: editor => editor.focusField('wf-link-out'),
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
