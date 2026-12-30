import { esc, tipAttrs } from '../format.js';
import { heightOf, routesOf, widthOf } from './layout.js';

const ICONS = {
  note: '<path d="M3 3h10M3 6.5h10M3 10h6"/>',
  hint: '<circle cx="8" cy="8" r="6.2"/><path d="M8 7.2v4M8 4.6v.4"/>',
  problem: '<path d="M8 2 14.6 13.6H1.4z"/><path d="M8 6.4v3.4M8 11.6v.2"/>',
  gate: '<path d="M5.5 3.5v9M10.5 3.5v9"/>',
  review: '<circle cx="7" cy="7" r="4.4"/><path d="m10.4 10.4 3.4 3.4"/>',
  condition: '<path d="M3 13V8.5h7.5V3M7.6 5.8 10.5 3l2.9 2.8"/>'
};
export const iconMarkup = kind => `<svg viewBox="0 0 16 16" aria-hidden="true">${ICONS[kind]}</svg>`;

const mark = ({ kind, text }) =>
  `<span class="cv-mark cv-mark-${kind}" role="img" ${tipAttrs(text)}>${iconMarkup(kind)}</span>`;

const port = (side, { label, isLinked }) => `<span class="cv-port cv-port-${side}${isLinked ? ' is-linked' : ''}" data-port="${side}"><i></i>${esc(label)}</span>`;

const tag = ({ kind, word, text }) => `<span class="cv-tag cv-tag-${kind}" role="img" ${tipAttrs(text)}>${esc(word)}</span>`;
const tagRow = (tags = []) => tags.length ? `<span class="cv-tags">${tags.map(tag).join('')}</span>` : '';

const nodeCard = node =>
  `<div class="cv-node ${node.color}${node.isAlert ? ' is-alert' : ''}" id="cv-node-${esc(node.id)}" data-node="${esc(node.id)}" role="group" tabindex="-1" aria-label="${esc(node.label)}">
<div class="cv-head"><strong title="${esc(node.title)}">${esc(node.title)}</strong>${node.marks.map(mark).join('')}</div>
<div class="cv-ports">${port('in', node.ports.in)}${tagRow(node.tags)}${port('out', node.ports.out)}</div>
<div class="cv-foot">${node.foot}</div></div>`;

const wireTip = wire => wire.tip ? ` data-tip="${esc(wire.tip)}"` : '';
const wireDot = wire => wire.tip ? '<circle class="cv-wire-dot" r="5"/>' : '';
const wireGroup = wire =>
  `<g class="cv-wire ${wire.color}" data-from="${esc(wire.from)}" data-to="${esc(wire.to)}"${wireTip(wire)}><path class="cv-wire-hit"/><path class="cv-wire-line"/>${wireDot(wire)}</g>`;

export const worldMarkup = ({ nodes, wires }) =>
  `<svg class="cv-wires" aria-hidden="true">${wires.map(wireGroup).join('')}<path class="cv-wire-line cv-loose"/></svg>${nodes.map(nodeCard).join('')}`;

export function placeNode(element, place) {
  Object.assign(element.style, { transform: `translate(${place.x}px, ${place.y}px)`, width: `${widthOf(place)}px`, height: `${heightOf(place)}px` });
}

const placeDot = ({ x, y }) => dot => {
  dot.setAttribute('cx', x);
  dot.setAttribute('cy', y);
};

const setPath = path => line => line.setAttribute('d', path);
const drawWire = routes => (group, index) => {
  const { path, ring } = routes[index];
  group.querySelectorAll('path').forEach(setPath(path));
  group.querySelectorAll('circle').forEach(placeDot(ring));
};

const endsOf = ({ dataset: { from, to } }) => ({ from, to });
export const drawWires = (places, groups) => groups.forEach(drawWire(routesOf(places, groups.map(endsOf))));

const byId = node => [node.id, node];
const placeFrom = places => element => placeNode(element, places.get(element.dataset.node));
export function placeAll(world, nodes) {
  const places = new Map(nodes.map(byId));
  world.querySelectorAll('[data-node]').forEach(placeFrom(places));
  drawWires(places, [...world.querySelectorAll('.cv-wire')]);
}

const focusedIn = region => region.contains(region.ownerDocument.activeElement) ? region.ownerDocument.activeElement.id : '';
const refocus = (region, id, fallback) => (region.querySelector(`#${CSS.escape(id)}`) ?? fallback)?.focus({ preventScroll: true });
export function rewrite(region, markup, fallback) {
  const id = focusedIn(region);
  region.innerHTML = markup;
  return id && refocus(region, id, fallback);
}
