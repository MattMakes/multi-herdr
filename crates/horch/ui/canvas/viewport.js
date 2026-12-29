import { NODE_H, NODE_W, boundsOf } from './layout.js';

export const MIN_ZOOM = 0.2;
export const MAX_ZOOM = 2;
const FIT_ZOOM = 1;
const FEW_NODES = 8;
const FIT_MARGIN = 48;

export const START = Object.freeze({ x: FIT_MARGIN, y: FIT_MARGIN, zoom: 1 });

const clampZoom = zoom => Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, zoom));

export const toGraph = (port, point) => ({ x: (point.x - port.x) / port.zoom, y: (point.y - port.y) / port.zoom });
export const panned = (port, dx, dy) => ({ ...port, x: port.x + dx, y: port.y + dy });

export function zoomedAt(port, point, factor) {
  const zoom = clampZoom(port.zoom * factor);
  const fixed = toGraph(port, point);
  return { zoom, x: point.x - fixed.x * zoom, y: point.y - fixed.y * zoom };
}

function fitBounds(bounds, size) {
  const room = { width: size.width - 2 * FIT_MARGIN, height: size.height - 2 * FIT_MARGIN };
  const zoom = Math.max(MIN_ZOOM, Math.min(FIT_ZOOM, room.width / bounds.width, room.height / bounds.height));
  return {
    zoom,
    x: (size.width - bounds.width * zoom) / 2 - bounds.left * zoom,
    y: (size.height - bounds.height * zoom) / 2 - bounds.top * zoom
  };
}

export const fitted = (nodes, size) => nodes.length ? fitBounds(boundsOf(nodes), size) : START;

const centredOr = (length, limit) => Math.max(FIT_MARGIN, (limit - length) / 2);
function fullSize(bounds, size) {
  return { zoom: 1, x: centredOr(bounds.width, size.width) - bounds.left, y: centredOr(bounds.height, size.height) - bounds.top };
}
export const opening = (nodes, size) => nodes.length && nodes.length <= FEW_NODES ? fullSize(boundsOf(nodes), size) : fitted(nodes, size);

const shiftInto = (start, length, limit) => {
  if (start < FIT_MARGIN) return FIT_MARGIN - start;
  return Math.min(0, limit - FIT_MARGIN - start - length);
};

export function revealing(port, node, size) {
  const dx = shiftInto(node.x * port.zoom + port.x, NODE_W * port.zoom, size.width);
  const dy = shiftInto(node.y * port.zoom + port.y, NODE_H * port.zoom, size.height);
  return panned(port, dx, dy);
}
