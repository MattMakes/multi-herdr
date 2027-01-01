import { boundsOf, heightOf, widthOf } from './layout.js';

export const MIN_ZOOM = 0.2;
export const MAX_ZOOM = 2;
const FIT_ZOOM = 1;
const FEW_NODES = 8;
const READABLE_ZOOM = 0.75;
const FIT_MARGIN = 48;

export const START = Object.freeze({ x: FIT_MARGIN, y: FIT_MARGIN, zoom: 1 });

const clampZoom = (zoom, lowest) => Math.min(MAX_ZOOM, Math.max(lowest, zoom));

export const toGraph = (port, point) => ({ x: (point.x - port.x) / port.zoom, y: (point.y - port.y) / port.zoom });
export const panned = (port, dx, dy) => ({ ...port, x: port.x + dx, y: port.y + dy });

export function zoomedAt(port, point, factor) {
  const zoom = clampZoom(port.zoom * factor, Math.min(MIN_ZOOM, port.zoom));
  const fixed = toGraph(port, point);
  return { zoom, x: point.x - fixed.x * zoom, y: point.y - fixed.y * zoom };
}

function fitBounds(bounds, size) {
  const room = { width: size.width - 2 * FIT_MARGIN, height: size.height - 2 * FIT_MARGIN };
  const zoom = Math.min(FIT_ZOOM, room.width / bounds.width, room.height / bounds.height);
  return {
    zoom,
    x: (size.width - bounds.width * zoom) / 2 - bounds.left * zoom,
    y: (size.height - bounds.height * zoom) / 2 - bounds.top * zoom
  };
}

export const fitted = (nodes, size) => nodes.length ? fitBounds(boundsOf(nodes), size) : START;

const centredOr = (length, limit) => Math.max(FIT_MARGIN, (limit - length) / 2);
function fromStart(bounds, size, zoom) {
  return {
    zoom,
    x: centredOr(bounds.width * zoom, size.width) - bounds.left * zoom,
    y: centredOr(bounds.height * zoom, size.height) - bounds.top * zoom
  };
}
const smallestZoom = nodes => nodes.length <= FEW_NODES ? 1 : READABLE_ZOOM;
function openingZoom(nodes, size) {
  const { zoom } = fitted(nodes, size);
  return zoom >= READABLE_ZOOM ? zoom : smallestZoom(nodes);
}
export const opening = (nodes, size) => nodes.length ? fromStart(boundsOf(nodes), size, openingZoom(nodes, size)) : START;

const shiftInto = (start, length, limit) => Math.max(FIT_MARGIN - start, Math.min(0, limit - FIT_MARGIN - start - length));

export function revealing(port, node, size) {
  const dx = shiftInto(node.x * port.zoom + port.x, widthOf(node) * port.zoom, size.width);
  const dy = shiftInto(node.y * port.zoom + port.y, heightOf(node) * port.zoom, size.height);
  return panned(port, dx, dy);
}

const SIDES = {
  left: { axis: 'x', extentOf: widthOf, limit: 'width', isBack: true },
  up: { axis: 'y', extentOf: heightOf, limit: 'height', isBack: true },
  down: { axis: 'y', extentOf: heightOf, limit: 'height', isBack: false },
  right: { axis: 'x', extentOf: widthOf, limit: 'width', isBack: false }
};

const spanAlong = ({ axis, extentOf, isBack }, port, limit) => node => {
  const start = node[axis] * port.zoom + port[axis];
  const end = start + extentOf(node) * port.zoom;
  return isBack ? { start: limit - end, end: limit - start } : { start, end };
};
const spansOn = (side, nodes, port, size) => nodes.map(spanAlong(side, port, size[side.limit]));
const isPast = limit => span => span.end > limit;
const countPast = (nodes, port, size) => ([name, side]) => [name, spansOn(side, nodes, port, size).filter(isPast(size[side.limit])).length];
export const hiddenNodes = (nodes, port, size) => Object.fromEntries(Object.entries(SIDES).map(countPast(nodes, port, size)));

const startOf = span => span.start;
const endOf = span => span.end;
const isAhead = start => start > FIT_MARGIN + 1;
function shiftToNext(past, limit) {
  const next = Math.min(...past.map(startOf).filter(isAhead));
  const last = Math.max(...past.map(endOf));
  return Math.min(next - FIT_MARGIN, last + FIT_MARGIN - limit);
}

export function paged(nodes, port, size, name) {
  const side = SIDES[name];
  const limit = size[side.limit];
  const shift = shiftToNext(spansOn(side, nodes, port, size).filter(isPast(limit)), limit);
  return { ...port, [side.axis]: port[side.axis] + (side.isBack ? shift : -shift) };
}
