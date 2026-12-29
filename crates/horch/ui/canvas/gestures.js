import { inPort, outPort, snap, wirePath } from './layout.js';
import { drawWires, placeNode } from './markup.js';
import { panned, toGraph } from './viewport.js';

const MOVED = 4;
const CONTROLS = 'select, button, input';
const idOf = element => element?.closest?.('[data-node]')?.dataset.node;
const distance = (a, b) => Math.hypot(a.x - b.x, a.y - b.y);

function panGesture(canvas, start) {
  const from = canvas.viewport;
  let last = start;
  return {
    move(point) {
      last = point;
      canvas.setViewport(panned(from, point.x - start.x, point.y - start.y));
    },
    end: () => distance(start, last) < MOVED && canvas.choose(null),
    cancel: () => canvas.setViewport(from)
  };
}

const touching = (canvas, id) => canvas.wireElements().filter(wire => wire.dataset.from === id || wire.dataset.to === id);

function dragGesture(canvas, start, id) {
  const node = canvas.nodeOf(id);
  const element = canvas.nodeElement(id);
  const wires = touching(canvas, id);
  const places = new Map(canvas.nodes.map(item => [item.id, item]));
  const { zoom } = canvas.viewport;
  let place = node;
  const moveTo = next => {
    place = next;
    places.set(id, next);
    placeNode(element, next);
    drawWires(places, wires);
  };
  return {
    move(point) {
      if (place === node && distance(start, point) < MOVED) return;
      moveTo({ x: snap(node.x + (point.x - start.x) / zoom), y: snap(node.y + (point.y - start.y) / zoom) });
    },
    end: () => place !== node && canvas.hooks.onMove(id, { x: place.x, y: place.y }),
    cancel: () => moveTo(node)
  };
}

const pairFor = (fixed, other) => fixed.side === 'out' ? { from: fixed.id, to: other } : { from: other, to: fixed.id };
const isAtPort = (edge, side, id) => side === 'in' ? edge.to === id : edge.from === id;
const farEnd = (edge, side) => side === 'in' ? { side: 'out', id: edge.from } : { side: 'in', id: edge.to };

function wireStart(selection, side, id) {
  const edge = selection?.edge;
  return edge && isAtPort(edge, side, id) ? { fixed: farEnd(edge, side), old: edge } : { fixed: { side, id }, old: null };
}

const looseFrom = (node, side) => side === 'out' ? point => wirePath(outPort(node), point) : point => wirePath(point, inPort(node));
const clearTargets = canvas => canvas.world.querySelectorAll('.is-refused, .is-target').forEach(element => element.classList.remove('is-refused', 'is-target'));

function markTargets(canvas, refusals) {
  for (const [id, refused] of refusals) canvas.nodeElement(id).classList.toggle('is-refused', Boolean(refused));
}

function markTarget(canvas, id, refusals) {
  canvas.world.querySelector('.is-target')?.classList.remove('is-target');
  if (id && !refusals.get(id)) canvas.nodeElement(id).classList.add('is-target');
}

function wireGesture(canvas, start, side, id) {
  const { fixed, old } = wireStart(canvas.selection, side, id);
  const refusals = new Map(canvas.nodes.map(node => [node.id, canvas.hooks.refusal(pairFor(fixed, node.id), old)]));
  const draw = looseFrom(canvas.nodeOf(fixed.id), fixed.side);
  const loose = canvas.world.querySelector('.cv-loose');
  let last = start;
  const clear = () => {
    loose.removeAttribute('d');
    canvas.stage.classList.remove('is-linking');
    clearTargets(canvas);
  };
  const begin = () => {
    canvas.stage.classList.add('is-linking');
    markTargets(canvas, refusals);
  };
  const drop = target => refusals.get(target) ? canvas.say(refusals.get(target)) : canvas.hooks.onConnect(pairFor(fixed, target), old);
  return {
    move(point, event) {
      if (last === start && distance(start, point) < MOVED) return;
      if (last === start) begin();
      last = point;
      loose.setAttribute('d', draw(toGraph(canvas.viewport, point)));
      markTarget(canvas, idOf(canvas.elementAt(event)), refusals);
    },
    end(point, event) {
      clear();
      if (last === start) return canvas.choose({ node: id });
      const element = canvas.elementAt(event);
      if (idOf(element)) return drop(idOf(element));
      if (!old && canvas.stage.contains(element)) canvas.hooks.onDropOutside(point, fixed);
    },
    cancel: clear
  };
}

function nodeGesture(canvas, start, target, id) {
  if (!canvas.isEditable) return null;
  const port = target.closest('[data-port]');
  return port ? wireGesture(canvas, start, port.dataset.port, id) : dragGesture(canvas, start, id);
}

function chooseWire(canvas, { dataset }) {
  canvas.choose({ edge: { from: dataset.from, to: dataset.to } });
  return null;
}

export function gestureFor(canvas, target, start) {
  if (target.closest(CONTROLS)) return null;
  const id = idOf(target);
  if (id) return nodeGesture(canvas, start, target, id);
  const wire = target.closest('.cv-wire');
  return wire ? chooseWire(canvas, wire) : panGesture(canvas, start);
}
