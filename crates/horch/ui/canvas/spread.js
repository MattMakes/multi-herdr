import { heightOf, widthOf } from './layout.js';

const BESIDE = 40;
const UNDER = 20;

const isRightOf = (card, node) => node.x >= card.x + widthOf(card) - BESIDE;
const sharesColumn = (card, { open }, node) => node.x + widthOf(node) > card.x && node.x < card.x + open.w;
const isBelow = (card, node) => sharesColumn(card, card, node) && node.y >= card.y + heightOf(card) - UNDER;

function pushed(card, node) {
  if (isRightOf(card, node)) return { ...node, x: node.x + card.open.w - widthOf(card) };
  return isBelow(card, node) ? { ...node, y: node.y + card.open.h - heightOf(card) } : node;
}

const hasId = id => node => node.id === id;
const opened = ({ open, ...node }) => ({ ...node, ...open });
const pushAround = card => node => node.id === card.id ? opened(node) : pushed(card, node);
function openNext(nodes, { id }) {
  const card = nodes.find(hasId(id));
  return nodes.map(pushAround(card));
}

const isOpen = node => Boolean(node.open);
const fromLeft = (a, b) => a.x - b.x;
export const spread = nodes => nodes.filter(isOpen).sort(fromLeft).reduce(openNext, nodes);

export function makeRoom(nodes, id, size) {
  const card = { ...nodes.find(hasId(id)), open: size };
  return size.h > heightOf(card) ? nodes.map(node => node.id === id ? node : pushed(card, node)) : nodes;
}

const without = (place, { dx, dy }) => ({ x: place.x - dx, y: place.y - dy });
const growthOf = ({ open, ...card }) => [{ dx: open.w - widthOf(card), dy: 0 }, { dx: 0, dy: open.h - heightOf(card) }];
const NO_SHIFT = { dx: 0, dy: 0 };
function shiftOf(nodes, node) {
  const { x, y } = spread(nodes).find(hasId(node.id));
  return { dx: x - node.x, dy: y - node.y };
}
const missOf = (others, card, wanted) => place => {
  const { x, y } = spread([...others, { ...card, ...place }]).find(hasId(card.id));
  return { place, miss: Math.hypot(x - wanted.x, y - wanted.y) };
};
const byMiss = (a, b) => a.miss - b.miss;

export function homeOf(nodes, card, wanted) {
  const others = nodes.filter(node => node.id !== card.id);
  const now = nodes.find(hasId(card.id));
  const shifts = [now ? shiftOf(nodes, now) : NO_SHIFT, NO_SHIFT, ...others.filter(isOpen).flatMap(growthOf)];
  const places = shifts.map(shift => without(wanted, shift));
  return places.map(missOf(others, now ?? card, wanted)).sort(byMiss)[0].place;
}
