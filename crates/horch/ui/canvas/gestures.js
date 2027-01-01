import { inPort, outPort, snap, wirePath } from './layout.js';
import { drawWires, placeNode } from './markup.js';
import { panned, toGraph } from './viewport.js';

const MOVED = 4;
const CONTROLS = 'select, button, input';
const idOf = element => element?.closest?.('[data-node]')?.dataset.node;
const distance = (a, b) => Math.hypot(a.x - b.x, a.y - b.y);

class PanGesture {
  constructor(canvas, start) {
    Object.assign(this, { canvas, start, last: start, from: canvas.viewport });
  }

  move(point) {
    this.last = point;
    this.canvas.setViewport(panned(this.from, point.x - this.start.x, point.y - this.start.y));
  }

  end() {
    return distance(this.start, this.last) < MOVED && this.canvas.choose(null);
  }

  cancel() {
    this.canvas.setViewport(this.from);
  }
}

const touches = id => wire => wire.dataset.from === id || wire.dataset.to === id;
const byId = node => [node.id, node];

class DragGesture {
  constructor(canvas, start, id) {
    const node = canvas.nodeOf(id);
    Object.assign(this, { canvas, start, node, place: node, element: canvas.nodeElement(id) });
    this.wires = canvas.wireElements().filter(touches(id));
    this.places = new Map(canvas.nodes.map(byId));
  }

  moveTo(place) {
    this.place = place;
    this.places.set(this.node.id, place);
    placeNode(this.element, place);
    drawWires(this.places, this.wires);
  }

  placeAt(point) {
    const { node, start, canvas: { viewport: { zoom } } } = this;
    return { ...node, x: snap(node.x + (point.x - start.x) / zoom), y: snap(node.y + (point.y - start.y) / zoom) };
  }

  isStill(point) {
    return this.place === this.node && distance(this.start, point) < MOVED;
  }

  move(point) {
    return this.isStill(point) || this.moveTo(this.placeAt(point));
  }

  end(point, event) {
    const { place: { x, y }, node, canvas: { hooks } } = this;
    return this.place === node ? hooks.onTap(node.id, event) : hooks.onMove(node.id, { x, y });
  }

  cancel() {
    this.moveTo(this.node);
  }
}

const pairFor = (fixed, other) => fixed.side === 'out' ? { from: fixed.id, to: other } : { from: other, to: fixed.id };
const isAtPort = (edge, side, id) => side === 'in' ? edge.to === id : edge.from === id;
const farEnd = (edge, side) => side === 'in' ? { side: 'out', id: edge.from } : { side: 'in', id: edge.to };

function wireStart(selection, side, id) {
  const edge = selection?.edge;
  return edge && isAtPort(edge, side, id) ? { fixed: farEnd(edge, side), old: edge } : { fixed: { side, id }, old: null };
}

const looseFrom = (node, side) => side === 'out' ? point => wirePath(outPort(node), point) : point => wirePath(point, inPort(node));
const refusalFrom = (canvas, { fixed, old }) => node => [node.id, canvas.hooks.refusal(pairFor(fixed, node.id), old)];
const markRefused = canvas => (refused, id) => canvas.nodeElement(id).classList.toggle('is-refused', Boolean(refused));
const clearMarks = element => element.classList.remove('is-refused', 'is-target');

class WireGesture {
  constructor(canvas, start, side, id) {
    const ends = wireStart(canvas.selection, side, id);
    Object.assign(this, { canvas, start, id, ...ends, isOpen: false });
    this.refusals = new Map(canvas.nodes.map(refusalFrom(canvas, ends)));
    this.draw = looseFrom(canvas.nodeOf(ends.fixed.id), ends.fixed.side);
    this.loose = canvas.world.querySelector('.cv-loose');
  }

  open() {
    this.canvas.stage.classList.add('is-linking');
    this.refusals.forEach(markRefused(this.canvas));
    return true;
  }

  move(point, event) {
    return (!this.isOpen && distance(this.start, point) < MOVED) || this.follow(point, idOf(this.canvas.elementAt(event)));
  }

  follow(point, target) {
    this.isOpen ||= this.open();
    this.loose.setAttribute('d', this.draw(toGraph(this.canvas.viewport, point)));
    this.canvas.world.querySelector('.is-target')?.classList.remove('is-target');
    return target && !this.refusals.get(target) && this.canvas.nodeElement(target).classList.add('is-target');
  }

  end(point, event) {
    this.cancel();
    return this.isOpen ? this.land(point, this.canvas.elementAt(event)) : this.canvas.choose({ node: this.id });
  }

  land(point, element) {
    const target = idOf(element);
    return target ? this.drop(target) : this.dropOutside(point, element);
  }

  drop(target) {
    const refused = this.refusals.get(target);
    return refused ? this.canvas.say(refused) : this.canvas.hooks.onConnect(pairFor(this.fixed, target), this.old);
  }

  dropOutside(point, element) {
    return !this.old && this.canvas.stage.contains(element) && this.canvas.hooks.onDropOutside(point, this.fixed);
  }

  cancel() {
    this.loose.removeAttribute('d');
    this.canvas.stage.classList.remove('is-linking');
    this.canvas.world.querySelectorAll('.is-refused, .is-target').forEach(clearMarks);
  }
}

function nodeGesture(canvas, target, start) {
  const port = target.closest('[data-port]');
  return port ? new WireGesture(canvas, start, port.dataset.port, idOf(target)) : new DragGesture(canvas, start, idOf(target));
}

function chooseWire(canvas, { dataset }) {
  canvas.choose({ edge: { from: dataset.from, to: dataset.to } });
  return null;
}

function groundGesture(canvas, target, start) {
  const wire = target.closest('.cv-wire');
  return wire ? chooseWire(canvas, wire) : new PanGesture(canvas, start);
}

const editableGesture = (canvas, target, start) => canvas.isEditable ? nodeGesture(canvas, target, start) : null;
const graphGesture = (canvas, target, start) => idOf(target) ? editableGesture(canvas, target, start) : groundGesture(canvas, target, start);
export const gestureFor = (canvas, target, start) => target.closest(CONTROLS) ? null : graphGesture(canvas, target, start);
