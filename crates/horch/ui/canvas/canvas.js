import { gestureFor } from './gestures.js';
import { GRID, neighbour } from './layout.js';
import { placeAll, rewrite, worldMarkup } from './markup.js';
import { fitted, hiddenNodes, opening, paged, revealing, zoomedAt } from './viewport.js';

const NOTICE_MS = 6000;
const ZOOM_STEP = 1.2;
const WHEEL_ZOOM = 0.01;
const DIRECTIONS = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
const ARROWS = { left: ['← ', ''], up: ['↑ ', ''], down: ['', ' ↓'], right: ['', ' →'] };
const moreButton = ([side, [before, after]]) => `<button type="button" class="cv-more cv-more-${side}" id="cv-more-${side}" data-more="${side}" hidden>${before}<b></b> more<span></span>${after}</button>`;
const SHELL = `<div class="cv-world"></div>${Object.entries(ARROWS).map(moreButton).join('')}<p class="cv-hint" hidden></p><p class="cv-notice" role="status"></p>
<div class="cv-zoom segmented" role="group" aria-label="Zoom"><button type="button" id="cv-zoom-out" data-zoom="out" aria-label="Zoom out">−</button><button type="button" id="cv-zoom-full" data-zoom="full" aria-label="Zoom to 100 percent">100%</button><button type="button" id="cv-zoom-in" data-zoom="in" aria-label="Zoom in">+</button><button type="button" id="cv-zoom-fit" data-zoom="fit" aria-label="Fit: show the whole graph">Fit</button></div>`;

const NO_HOOKS = { noun: 'step', onSelect() {}, onMove() {}, onTap() {}, onConnect() {}, onDropOutside() {}, onBlank() {}, onView() {}, refusal: () => null };
const samePair = (edge, { dataset }) => Boolean(edge) && dataset.from === edge.from && dataset.to === edge.to;
const isInput = target => Boolean(target.closest('input, textarea, select, button'));
const isCommand = event => event.metaKey || event.ctrlKey || event.altKey || isInput(event.target);
const hasId = id => node => node.id === id;

const setTab = tab => control => control.setAttribute('tabindex', tab);
const paintNode = (active, { node: selected, many = [] }) => element => {
  const tab = element.dataset.node === active ? '0' : '-1';
  element.classList.toggle('is-selected', element.dataset.node === selected);
  element.classList.toggle('is-marked', many.includes(element.dataset.node));
  setTab(tab)(element);
  element.querySelectorAll('select, button').forEach(setTab(tab));
};
const paintMore = (counts, noun) => button => {
  const count = counts[button.dataset.more];
  button.hidden = !count;
  button.querySelector('b').textContent = count;
  button.querySelector('span').textContent = ` ${noun}${count === 1 ? '' : 's'}`;
};
const paintWire = edge => wire => wire.classList.toggle('is-selected', samePair(edge, wire));

const KEYS = {
  f: canvas => canvas.fit(), '+': canvas => canvas.zoom(ZOOM_STEP), '=': canvas => canvas.zoom(ZOOM_STEP), '-': canvas => canvas.zoom(1 / ZOOM_STEP)
};
const arrowRun = event => canvas => canvas.onArrow(DIRECTIONS[event.key], event.shiftKey);
const runFor = event => DIRECTIONS[event.key] ? arrowRun(event) : KEYS[event.key];
const ZOOMS = { in: KEYS['+'], out: KEYS['-'], fit: KEYS.f, full: canvas => canvas.zoom(1 / canvas.viewport.zoom) };

export class GraphCanvas {
  constructor(stage, hooks = {}) {
    this.stage = stage;
    this.hooks = { ...NO_HOOKS, ...hooks };
    this.nodes = [];
    this.isEditable = false;
    this.selection = null;
    this.viewport = null;
    this.gesture = null;
    this.pointer = null;
    this.markup = '';
    stage.classList.add('cv-stage');
    stage.tabIndex = 0;
    stage.innerHTML = SHELL;
    this.world = stage.querySelector('.cv-world');
    this.moreButtons = [...stage.querySelectorAll('[data-more]')];
    this.listen();
    new ResizeObserver(this.onResize.bind(this)).observe(stage);
  }

  listen() {
    const on = (type, handle, options) => this.stage.addEventListener(type, handle.bind(this), options);
    on('pointerdown', this.onDown);
    on('pointermove', this.onMove);
    on('pointerup', this.onUp);
    on('pointercancel', this.cancelGesture);
    on('pointerleave', this.onLeave);
    on('dblclick', this.onDouble);
    on('wheel', this.onWheel, { passive: false });
    on('focusin', this.onFocus);
    on('click', this.onClick);
    on('keydown', this.onKey);
  }

  show({ nodes, wires, isEditable = false, hint = '' }) {
    Object.assign(this, { nodes, isEditable });
    this.stage.classList.toggle('is-editable', isEditable);
    const markup = worldMarkup({ nodes, wires });
    if (markup !== this.markup) this.write(markup);
    placeAll(this.world, nodes);
    this.showHint(hint);
    this.paintSelection();
    this.showViewport();
  }

  write(markup) {
    this.markup = markup;
    rewrite(this.world, markup, this.stage);
  }

  showHint(text) {
    const hint = this.stage.querySelector('.cv-hint');
    hint.hidden = !text;
    hint.textContent = text;
  }

  nodeOf(id) {
    return this.nodes.find(hasId(id));
  }

  nodeElement(id) {
    return this.world.querySelector(`[data-node="${CSS.escape(id)}"]`);
  }

  wireElements() {
    return [...this.world.querySelectorAll('.cv-wire')];
  }

  select(selection) {
    this.selection = selection;
    this.paintSelection();
  }

  choose(selection) {
    this.select(selection);
    this.hooks.onSelect(selection);
  }

  goOnTo(id) {
    const many = this.selection?.many;
    this.choose({ node: id, ...many ? { many } : {} });
  }

  paintSelection() {
    const active = this.nodeOf(this.selection?.node)?.id ?? this.nodes[0]?.id;
    this.world.querySelectorAll('[data-node]').forEach(paintNode(active, this.selection ?? {}));
    this.wireElements().forEach(paintWire(this.selection?.edge));
  }

  size() {
    return { width: this.stage.clientWidth, height: this.stage.clientHeight };
  }

  showViewport() {
    this.viewport ??= opening(this.nodes, this.size());
    const { x, y, zoom } = this.viewport;
    this.world.style.transform = `translate(${x}px, ${y}px) scale(${zoom})`;
    this.stage.style.backgroundPosition = `${x}px ${y}px`;
    this.stage.style.setProperty('--cv-cell', `${GRID * zoom}px`);
    this.stage.querySelector('[data-zoom="full"]').textContent = `${Math.round(zoom * 100)}%`;
    this.showMore();
    this.hooks.onView(this.viewport);
  }

  showMore() {
    this.moreButtons.forEach(paintMore(hiddenNodes(this.nodes, this.viewport, this.size()), this.hooks.noun));
  }

  onResize() {
    return this.viewport && this.showMore();
  }

  showNext(button) {
    this.setViewport(paged(this.nodes, this.viewport, this.size(), button.dataset.more));
    return button.hidden && this.focus();
  }

  setViewport(viewport) {
    this.viewport = viewport;
    this.showViewport();
  }

  fit() {
    this.setViewport(fitted(this.nodes, this.size()));
  }

  middle() {
    const { width, height } = this.size();
    return { x: width / 2, y: height / 2 };
  }

  zoom(factor) {
    this.setViewport(zoomedAt(this.viewport, this.middle(), factor));
  }

  goTo(id) {
    this.setViewport(revealing(this.viewport, this.nodeOf(id), this.size()));
    this.nodeElement(id).focus({ preventScroll: true });
    this.goOnTo(id);
  }

  focus() {
    this.stage.focus({ preventScroll: true });
  }

  say(text) {
    const notice = this.stage.querySelector('.cv-notice');
    notice.textContent = text;
    clearTimeout(this.noticeTimer);
    this.noticeTimer = setTimeout(() => notice.replaceChildren(), NOTICE_MS);
  }

  pointOf(event) {
    const box = this.stage.getBoundingClientRect();
    return { x: event.clientX - box.left - this.stage.clientLeft, y: event.clientY - box.top - this.stage.clientTop };
  }

  elementAt(event) {
    return this.stage.ownerDocument.elementFromPoint(event.clientX, event.clientY);
  }

  isGraph(target) {
    return target === this.stage || this.world.contains(target);
  }

  onDown(event) {
    return event.button === 0 && this.isGraph(event.target) && this.startGesture(event);
  }

  startGesture(event) {
    if (event.shiftKey) event.preventDefault();
    this.gesture = gestureFor(this, event.target, this.pointOf(event));
    return this.gesture && this.stage.setPointerCapture(event.pointerId);
  }

  onMove(event) {
    this.pointer = this.pointOf(event);
    this.gesture?.move(this.pointer, event);
  }

  onUp(event) {
    const { gesture } = this;
    this.gesture = null;
    gesture?.end(this.pointOf(event), event);
  }

  onLeave() {
    this.pointer = this.gesture ? this.pointer : null;
  }

  cancelGesture() {
    this.gesture?.cancel();
    this.gesture = null;
  }

  onDouble(event) {
    return event.target === this.stage && this.hooks.onBlank(this.pointOf(event));
  }

  onWheel(event) {
    if (!this.isGraph(event.target)) return;
    event.preventDefault();
    const isZoom = event.ctrlKey || event.metaKey;
    this.setViewport(isZoom
      ? zoomedAt(this.viewport, this.pointOf(event), Math.exp(-event.deltaY * WHEEL_ZOOM))
      : { ...this.viewport, x: this.viewport.x - event.deltaX, y: this.viewport.y - event.deltaY });
  }

  onFocus(event) {
    const id = event.target.dataset.node;
    return id && id !== this.selection?.node && this.goOnTo(id);
  }

  onClick(event) {
    const button = event.target.closest('[data-zoom], [data-more]');
    return button && this.press(button);
  }

  press(button) {
    return button.dataset.more ? this.showNext(button) : ZOOMS[button.dataset.zoom](this);
  }

  onKey(event) {
    const run = isCommand(event) ? null : runFor(event);
    return run && this.runKey(event, run);
  }

  runKey(event, run) {
    event.preventDefault();
    event.stopPropagation();
    run(this);
  }

  onArrow(direction, isMove) {
    const node = this.nodeOf(this.selection?.node);
    return node ? this.arrowFrom(node, direction, isMove) : this.goToFirst();
  }

  arrowFrom(node, direction, isMove) {
    return isMove ? this.isEditable && this.nudge(node, direction) : this.goNext(node, direction);
  }

  goToFirst() {
    return this.nodes.length && this.goTo(this.nodes[0].id);
  }

  goNext(node, direction) {
    const next = neighbour(this.nodes, node, direction);
    return next && this.goTo(next.id);
  }

  nudge(node, [dx, dy]) {
    this.hooks.onMove(node.id, { x: node.x + dx * GRID, y: node.y + dy * GRID }, `move:${node.id}`);
    this.setViewport(revealing(this.viewport, this.nodeOf(node.id), this.size()));
  }
}
