import { esc, tipAttrs } from '../format.js';
import { inPort, outPort, wirePath } from './layout.js';

const ICONS = {
  note: '<path d="M3 3h10M3 6.5h10M3 10h6"/>',
  hint: '<circle cx="8" cy="8" r="6.2"/><path d="M8 7.2v4M8 4.6v.4"/>',
  problem: '<path d="M8 2 14.6 13.6H1.4z"/><path d="M8 6.4v3.4M8 11.6v.2"/>'
};

const mark = ({ kind, text }) =>
  `<span class="cv-mark cv-mark-${kind}" role="img" ${tipAttrs(text)}><svg viewBox="0 0 16 16" aria-hidden="true">${ICONS[kind]}</svg></span>`;

const port = (side, { label, isLinked }) => `<span class="cv-port cv-port-${side}${isLinked ? ' is-linked' : ''}" data-port="${side}"><i></i>${esc(label)}</span>`;

const nodeCard = node =>
  `<div class="cv-node ${node.color}${node.isAlert ? ' is-alert' : ''}" id="cv-node-${esc(node.id)}" data-node="${esc(node.id)}" role="group" tabindex="-1" aria-label="${esc(node.label)}">
<div class="cv-head"><strong title="${esc(node.title)}">${esc(node.title)}</strong>${node.marks.map(mark).join('')}</div>
<div class="cv-ports">${port('in', node.ports.in)}${port('out', node.ports.out)}</div>
<div class="cv-foot">${node.foot}</div></div>`;

const wireTip = wire => wire.tip ? ` data-tip="${esc(wire.tip)}"` : '';
const wireDot = wire => wire.tip ? '<circle class="cv-wire-dot" r="5"/>' : '';
const wireGroup = wire =>
  `<g class="cv-wire ${wire.color}" data-from="${esc(wire.from)}" data-to="${esc(wire.to)}"${wireTip(wire)}><path class="cv-wire-hit"/><path class="cv-wire-line"/>${wireDot(wire)}</g>`;

const wireShade = wire =>
  `<g class="cv-wire cv-shade ${wire.color}" data-from="${esc(wire.from)}" data-to="${esc(wire.to)}"><path class="cv-wire-line"/></g>`;

export const worldMarkup = ({ nodes, wires }) =>
  `<svg class="cv-wires" aria-hidden="true">${wires.map(wireGroup).join('')}<path class="cv-wire-line cv-loose"/></svg>${nodes.map(nodeCard).join('')}<svg class="cv-wires cv-shades" aria-hidden="true">${wires.map(wireShade).join('')}</svg>`;

export function placeNode(element, place) {
  element.style.transform = `translate(${place.x}px, ${place.y}px)`;
}

function placeDot(dot, from, to) {
  dot.setAttribute('cx', (from.x + to.x) / 2);
  dot.setAttribute('cy', (from.y + to.y) / 2);
}

function drawWire(places, group) {
  const [from, to] = [outPort(places.get(group.dataset.from)), inPort(places.get(group.dataset.to))];
  const path = wirePath(from, to);
  group.querySelectorAll('path').forEach(line => line.setAttribute('d', path));
  group.querySelectorAll('circle').forEach(dot => placeDot(dot, from, to));
}

export const drawWires = (places, groups) => groups.forEach(group => drawWire(places, group));

export function placeAll(world, nodes) {
  const places = new Map(nodes.map(node => [node.id, node]));
  world.querySelectorAll('[data-node]').forEach(element => placeNode(element, places.get(element.dataset.node)));
  drawWires(places, world.querySelectorAll('.cv-wire'));
}
