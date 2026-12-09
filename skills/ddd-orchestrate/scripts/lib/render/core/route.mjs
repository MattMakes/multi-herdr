// derived from archify: renderers/shared/geometry.mjs (MIT)
// derived from archify: renderers/architecture/render-architecture.mjs (MIT)

import { textWidth } from './textfit.mjs';

export function isFinitePoint(...coords) {
  return coords.every((c) => Number.isFinite(c));
}

export function rectsOverlap(a, b, gap = 0) {
  // Non-finite geometry means "unknown", not "overlapping"; every comparison
  // below is false for NaN, so without this guard the negation reports a
  // collision for every pair.
  if (!isFinitePoint(a.x, a.y, a.width, a.height, b.x, b.y, b.width, b.height)) return false;
  return !(
    a.x + a.width + gap <= b.x
    || b.x + b.width + gap <= a.x
    || a.y + a.height + gap <= b.y
    || b.y + b.height + gap <= a.y
  );
}

export function segmentIntersectsRect(segment, rect, gap = 0) {
  const box = {
    x1: rect.x - gap,
    y1: rect.y - gap,
    x2: rect.x + rect.width + gap,
    y2: rect.y + rect.height + gap,
  };
  const [a, b] = [segment.start, segment.end];
  if (pointInBox(a, box) || pointInBox(b, box)) return true;
  return (
    segmentsIntersect(a, b, [box.x1, box.y1], [box.x2, box.y1])
    || segmentsIntersect(a, b, [box.x2, box.y1], [box.x2, box.y2])
    || segmentsIntersect(a, b, [box.x2, box.y2], [box.x1, box.y2])
    || segmentsIntersect(a, b, [box.x1, box.y2], [box.x1, box.y1])
  );
}

function pointInBox(point, box) {
  return point[0] >= box.x1 && point[0] <= box.x2 && point[1] >= box.y1 && point[1] <= box.y2;
}

function segmentsIntersect(a, b, c, d) {
  const o1 = orientation(a, b, c);
  const o2 = orientation(a, b, d);
  const o3 = orientation(c, d, a);
  const o4 = orientation(c, d, b);
  if (o1 === 0 && onSegment(a, c, b)) return true;
  if (o2 === 0 && onSegment(a, d, b)) return true;
  if (o3 === 0 && onSegment(c, a, d)) return true;
  if (o4 === 0 && onSegment(c, b, d)) return true;
  return o1 !== o2 && o3 !== o4;
}

function orientation(a, b, c) {
  const value = (b[1] - a[1]) * (c[0] - b[0]) - (b[0] - a[0]) * (c[1] - b[1]);
  if (Math.abs(value) < 0.0001) return 0;
  return value > 0 ? 1 : 2;
}

function onSegment(a, b, c) {
  return (
    b[0] <= Math.max(a[0], c[0])
    && b[0] >= Math.min(a[0], c[0])
    && b[1] <= Math.max(a[1], c[1])
    && b[1] >= Math.min(a[1], c[1])
  );
}

export function anchor(rect, side) {
  switch (side) {
    case 'left': return [rect.x, rect.cy];
    case 'right': return [rect.x + rect.width, rect.cy];
    case 'top': return [rect.cx, rect.y];
    case 'bottom': return [rect.cx, rect.y + rect.height];
    default: return [rect.x + rect.width, rect.cy];
  }
}

export function defaultFromSide(from, to) {
  if (Math.abs(to.cy - from.cy) > Math.abs(to.cx - from.cx)) return to.cy > from.cy ? 'bottom' : 'top';
  if (to.cx < from.cx) return 'left';
  if (to.cx > from.cx) return 'right';
  return to.cy > from.cy ? 'bottom' : 'top';
}

export function defaultToSide(from, to) {
  if (Math.abs(to.cy - from.cy) > Math.abs(to.cx - from.cx)) return to.cy > from.cy ? 'top' : 'bottom';
  if (to.cx < from.cx) return 'right';
  if (to.cx > from.cx) return 'left';
  return to.cy > from.cy ? 'top' : 'bottom';
}

export function chosenSide(side, fallback) {
  return side && side !== 'auto' ? side : fallback;
}

export function spreadPorts(edges, boxes, { gutter = 12, maxSpacing = 16, sideFor } = {}) {
  const groups = new Map();
  const spread = new Map();
  const add = (edge, endpoint, rect, side, counterpart) => {
    const key = `${rect.id} ${side}`;
    if (!groups.has(key)) groups.set(key, []);
    groups.get(key).push({ edge, endpoint, rect, side, counterpart });
  };
  for (const [i, edge] of edges.entries()) {
    if (!edge) continue;
    const from = boxes.get(edge.from);
    const to = boxes.get(edge.to);
    if (!from || !to) continue;
    const sides = sideFor ? sideFor(edge) : {};
    const fromSide = chosenSide(edge.fromSide, sides.fromSide || defaultFromSide(from, to));
    const toSide = chosenSide(edge.toSide, sides.toSide || defaultToSide(from, to));
    add(edge, 'from', from, fromSide, { box: to, order: i });
    add(edge, 'to', to, toSide, { box: from, order: i });
  }
  for (const items of groups.values()) {
    if (items.length < 2) continue;
    const verticalSide = items[0].side === 'left' || items[0].side === 'right';
    items.sort((a, b) => {
      const ac = verticalSide ? a.counterpart.box.cy : a.counterpart.box.cx;
      const bc = verticalSide ? b.counterpart.box.cy : b.counterpart.box.cx;
      if (ac !== bc) return ac - bc;
      return a.counterpart.order - b.counterpart.order;
    });
    const extent = verticalSide ? items[0].rect.height : items[0].rect.width;
    const usable = Math.max(0, extent - gutter * 2);
    const spacing = Math.min(maxSpacing, usable / (items.length - 1));
    if (!(spacing > 0)) continue;
    for (const [index, item] of items.entries()) {
      const offset = (index - (items.length - 1) / 2) * spacing;
      const point = anchor(item.rect, item.side);
      if (verticalSide) point[1] += offset; else point[0] += offset;
      const entry = spread.get(item.edge) || {};
      entry[item.endpoint] = point;
      entry[`${item.endpoint}Offset`] = offset;
      spread.set(item.edge, entry);
    }
  }
  return spread;
}

function r(n) {
  return Math.round(n * 10) / 10;
}

export function polylinePath(points) {
  return points.map(([x, y], index) => `${index === 0 ? 'M' : 'L'} ${r(x)} ${r(y)}`).join(' ');
}

export function roundedPath(points, radius = 8) {
  if (points.length < 3 || radius <= 0) return polylinePath(points);
  const commands = [`M ${r(points[0][0])} ${r(points[0][1])}`];
  for (let i = 1; i < points.length - 1; i += 1) {
    const [px, py] = points[i - 1];
    const [cx, cy] = points[i];
    const [nx, ny] = points[i + 1];
    const prevLen = Math.hypot(cx - px, cy - py);
    const nextLen = Math.hypot(nx - cx, ny - cy);
    const rad = Math.min(radius, prevLen / 2, nextLen / 2);
    if (rad < 1) { commands.push(`L ${r(cx)} ${r(cy)}`); continue; }
    const before = [cx - ((cx - px) / prevLen) * rad, cy - ((cy - py) / prevLen) * rad];
    const after = [cx + ((nx - cx) / nextLen) * rad, cy + ((ny - cy) / nextLen) * rad];
    commands.push(`L ${r(before[0])} ${r(before[1])}`);
    commands.push(`Q ${r(cx)} ${r(cy)} ${r(after[0])} ${r(after[1])}`);
  }
  const [ex, ey] = points[points.length - 1];
  commands.push(`L ${r(ex)} ${r(ey)}`);
  return commands.join(' ');
}

export function normalizePoints(points) {
  const out = [];
  for (const p of points) {
    const last = out[out.length - 1];
    if (last && last[0] === p[0] && last[1] === p[1]) continue;
    out.push(p);
  }
  for (let i = 1; i < out.length - 1;) {
    const [a, b, c] = [out[i - 1], out[i], out[i + 1]];
    const collinear = (a[0] === b[0] && b[0] === c[0]) || (a[1] === b[1] && b[1] === c[1]);
    if (collinear) out.splice(i, 1); else i += 1;
  }
  return out;
}

export function labelCandidates(points, { minHorizontal = 40 } = {}) {
  const segs = [];
  for (let i = 0; i < points.length - 1; i += 1) {
    const [a, b] = [points[i], points[i + 1]];
    const horizontal = a[1] === b[1];
    const len = Math.hypot(b[0] - a[0], b[1] - a[1]);
    segs.push({ at: [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2 + (horizontal ? -6 : 3)], len, horizontal });
  }
  if (!segs.length) return [{ at: points[0] ? [...points[0]] : [0, 0], len: 0, horizontal: true }];
  const long = segs.filter((s) => s.horizontal && s.len >= minHorizontal).sort((x, y) => y.len - x.len);
  const rest = segs.filter((s) => !long.includes(s)).sort((x, y) => y.len - x.len);
  return [...long, ...rest];
}

export function labelPoint(points) {
  return labelCandidates(points)[0].at;
}

export function placeLabels(routed, edges, boxes, { fontSize = 10, labelObstacles = [] } = {}) {
  const obstacles = [...(boxes instanceof Map ? [...boxes.values()] : boxes), ...labelObstacles]
    .filter((b) => b && Number.isFinite(b.x));
  const placed = [];
  const nudges = [];
  for (const dy of [0, 14, -14, 28, -28, 42, -42]) for (const dx of [0, 24, -24, 48, -48]) nudges.push([dx, dy]);
  nudges.sort((a, b) => Math.hypot(a[0], a[1]) - Math.hypot(b[0], b[1]));
  routed.forEach((route, i) => {
    const label = edges[i]?.label;
    if (!route || !label) return;
    const w = textWidth(label, fontSize) + 8;
    const h = fontSize + 5;
    const rectAt = ([x, y]) => ({ x: x - w / 2, y: y - fontSize, width: w, height: h });
    let chosen = null;
    outer: for (const candidate of labelCandidates(route.points)) {
      for (const [dx, dy] of nudges) {
        const at = [candidate.at[0] + dx, candidate.at[1] + dy];
        const rect = rectAt(at);
        const free = !obstacles.some((b) => rectsOverlap(rect, b)) && !placed.some((p) => rectsOverlap(rect, p, 2));
        if (free) { chosen = at; break outer; }
      }
    }
    if (!chosen) chosen = labelCandidates(route.points)[0].at;
    route.labelAt = chosen.map(r);
    route.labelRect = rectAt(chosen);
    placed.push(route.labelRect);
  });
  return routed;
}

export function crossesUnrelatedNode(points, boxes, exclude = [], { gap = 2 } = {}) {
  const skip = new Set(Array.isArray(exclude) ? exclude : [exclude]);
  const list = boxes instanceof Map ? [...boxes.values()] : boxes;
  for (const box of list) {
    if (!box || skip.has(box.id)) continue;
    for (let i = 0; i < points.length - 1; i += 1) {
      if (segmentIntersectsRect({ start: points[i], end: points[i + 1] }, box, gap)) return box;
    }
  }
  return null;
}

function crossingCount(points, obstacles, gap) {
  let n = 0;
  for (const box of obstacles) {
    for (let i = 0; i < points.length - 1; i += 1) {
      if (segmentIntersectsRect({ start: points[i], end: points[i + 1] }, box, gap)) { n += 1; break; }
    }
  }
  return n;
}

function honoursSide(points, side, atStart) {
  const [a, b] = atStart ? [points[0], points[1]] : [points[points.length - 1], points[points.length - 2]];
  if (!b) return true;
  switch (side) {
    case 'top': return b[1] <= a[1];
    case 'bottom': return b[1] >= a[1];
    case 'left': return b[0] <= a[0];
    case 'right': return b[0] >= a[0];
    default: return true;
  }
}

function corridors(obstacles, axis, lo, hi, gap) {
  const extents = obstacles.map((b) => (axis === 'x'
    ? [b.x - gap, b.x + b.width + gap]
    : [b.y - gap, b.y + b.height + gap])).sort((a, b) => a[0] - b[0]);
  const merged = [];
  for (const e of extents) {
    const last = merged[merged.length - 1];
    if (last && e[0] <= last[1]) last[1] = Math.max(last[1], e[1]); else merged.push([...e]);
  }
  const out = [];
  for (let i = 0; i < merged.length - 1; i += 1) out.push((merged[i][1] + merged[i + 1][0]) / 2);
  if (merged.length) {
    out.push(merged[0][0] - gap);
    out.push(merged[merged.length - 1][1] + gap);
  }
  const mid = (lo + hi) / 2;
  return [...new Set(out.map((v) => Math.round(v)))].sort((a, b) => Math.abs(a - mid) - Math.abs(b - mid));
}

function segmentsOverlap(p, q) {
  const [a1, a2] = p;
  const [b1, b2] = q;
  const pv = a1[0] === a2[0];
  const qv = b1[0] === b2[0];
  if (pv !== qv) return false;
  const axis = pv ? 1 : 0;
  const fixed = pv ? 0 : 1;
  if (Math.abs(a1[fixed] - b1[fixed]) > 0.5) return false;
  const lo = Math.max(Math.min(a1[axis], a2[axis]), Math.min(b1[axis], b2[axis]));
  const hi = Math.min(Math.max(a1[axis], a2[axis]), Math.max(b1[axis], b2[axis]));
  return lo < hi;
}

function overlapCount(points, avoid) {
  let n = 0;
  for (let i = 0; i < points.length - 1; i += 1) {
    for (const seg of avoid) if (segmentsOverlap([points[i], points[i + 1]], seg)) n += 1;
  }
  return n;
}

function connectionObstacle(from, to, box) {
  return box && box.id !== from && box.id !== to && Number.isFinite(box.x);
}

function connectionObstacles(from, to, obstacles) {
  const list = obstacles instanceof Map ? [...obstacles.values()] : obstacles;
  return list.filter(connectionObstacle.bind(undefined, from.id, to.id));
}

function connectionEndpoints(from, to, options) {
  const { fromSide = 'auto', toSide = 'auto' } = options;
  const source = chosenSide(fromSide, defaultFromSide(from, to));
  const target = chosenSide(toSide, defaultToSide(from, to));
  return { start: options.start || anchor(from, source), end: options.end || anchor(to, target), fromSide: source, toSide: target };
}

function horizontalConnection({ start, end }, x) {
  return [start, [x, start[1]], [x, end[1]], end];
}

function verticalConnection({ start, end }, y) {
  return [start, [start[0], y], [end[0], y], end];
}

function connectionMiddle({ start, end }, axis, offset) {
  return (start[axis] + end[axis]) / 2 + offset;
}

function connectionCorridors({ start, end }, obstacles, axis, i, gap) {
  return corridors(obstacles, axis, Math.min(start[i], end[i]), Math.max(start[i], end[i]), gap);
}

function shiftedCorridor(value) {
  return [value, value + 10, value - 10];
}

function corridorConnection(draw, offset, value) {
  return draw(value + offset);
}

function singleBendConnections(draw, middle, lanes, offset) {
  return [draw(middle), ...lanes.flatMap(shiftedCorridor).map(corridorConnection.bind(undefined, draw, offset))];
}

function horizontalDogleg({ start, end, toSide }, x, y) {
  const inX = end[0] + (toSide === 'left' ? -16 : toSide === 'right' ? 16 : 0);
  return [start, [x, start[1]], [x, y], [inX, y], [inX, end[1]], end];
}

function verticalDogleg({ start, end, toSide }, y, x) {
  const inY = end[1] + (toSide === 'top' ? -16 : toSide === 'bottom' ? 16 : 0);
  return [start, [start[0], y], [x, y], [x, inY], [end[0], inY], end];
}

function doglegBetween(draw, offset, first, second) {
  return draw(first + offset, second + offset);
}

function doglegsFrom(draw, offset, later, first) {
  return later.map(doglegBetween.bind(undefined, draw, offset, first));
}

function candidateDoglegs(draw, earlier, later, offset) {
  return earlier.slice(0, 5).flatMap(doglegsFrom.bind(undefined, draw, offset, later.slice(0, 5)));
}

function maybeDirectConnection({ start, end }) {
  const aligned = Math.abs(start[0] - end[0]) < 1 || Math.abs(start[1] - end[1]) < 1;
  return aligned ? [[start, end]] : [];
}

const HORIZONTAL_BEND = { axis: 'x', index: 0, draw: horizontalConnection, dogleg: horizontalDogleg };
const VERTICAL_BEND = { axis: 'y', index: 1, draw: verticalConnection, dogleg: verticalDogleg };
const EXPLICIT_BEND = new Map([['orthogonal-h', HORIZONTAL_BEND], ['orthogonal-v', VERTICAL_BEND]]);

function bendLanes(points, obstacles, bend, gap) {
  return { ...bend, lanes: connectionCorridors(points, obstacles, bend.axis, bend.index, gap) };
}

function axisBend(points, bend, offset) {
  return bend.draw(points, connectionMiddle(points, bend.index, offset));
}

function axisCandidates(points, bend, offset) {
  const draw = bend.draw.bind(undefined, points);
  return singleBendConnections(draw, connectionMiddle(points, bend.index, offset), bend.lanes, offset);
}

function orderedConnectionBends(points, primary, secondary, offset) {
  const dogleg = primary.dogleg.bind(undefined, points);
  return [
    ...axisCandidates(points, primary, offset),
    ...axisCandidates(points, secondary, offset),
    ...candidateDoglegs(dogleg, primary.lanes, secondary.lanes, offset),
  ];
}

function automaticConnections(points, obstacles, offset, gap) {
  const y = bendLanes(points, obstacles, VERTICAL_BEND, gap);
  const x = bendLanes(points, obstacles, HORIZONTAL_BEND, gap);
  return maybeDirectConnection(points).concat(directionalBends(points, y, x, offset));
}

function directionalBends(points, y, x, offset) {
  const vertical = points.fromSide === 'top' || points.fromSide === 'bottom';
  return orderedConnectionBends(points, vertical ? y : x, vertical ? x : y, offset);
}

function candidateConnections(points, obstacles, { route = 'auto', offset = 0, gap = 4 }) {
  const bend = EXPLICIT_BEND.get(route);
  return bend ? [axisBend(points, bend, offset)] : automaticConnections(points, obstacles, offset, gap);
}

function finiteRoutePoint(point) {
  return isFinitePoint(...point);
}

function routeSidesMatch(points, bounds) {
  return honoursSide(points, bounds.fromSide, true) && honoursSide(points, bounds.toSide, false);
}

function connectionScore(points, sideOk, crossings, overlaps) {
  const score = crossings * 10 + (sideOk ? 0 : 5) + overlaps * 3 + (points.length - 2);
  const ideal = crossings === 0 && sideOk && overlaps === 0 && points.length <= 4;
  return { points, crossings, score, ideal };
}

function rateFiniteConnection(bounds, obstacles, { gap = 4, avoid = [] }, points) {
  return connectionScore(points, routeSidesMatch(points, bounds), crossingCount(points, obstacles, gap), avoid.length ? overlapCount(points, avoid) : 0);
}

function rateConnection(bounds, obstacles, options, raw) {
  const points = normalizePoints(raw);
  return points.every(finiteRoutePoint) ? rateFiniteConnection(bounds, obstacles, options, points) : null;
}

function considerConnection(search, route) {
  search.best = route && (!search.best || route.score < search.best.score) ? route : search.best;
  search.done = route?.ideal;
}

function bestConnection(candidates, rate) {
  const search = { best: null, done: false };
  const consider = considerConnection.bind(undefined, search);
  for (let i = 0; i < candidates.length && !search.done; i += 1) consider(rate(candidates[i]));
  return search.best;
}

function roundRoutePoint([x, y]) {
  return [r(x), r(y)];
}

function connectionResult(bounds, best, { radius = 8 }) {
  const points = best ? best.points : normalizePoints([bounds.start, bounds.end]);
  return {
    points: points.map(roundRoutePoint), d: roundedPath(points, radius), labelAt: labelPoint(points).map(r),
    fromSide: bounds.fromSide, toSide: bounds.toSide, crossings: best ? best.crossings : 0,
  };
}

export function connectionPath(fromBox, toBox, options = {}) {
  const points = connectionEndpoints(fromBox, toBox, options);
  const obstacles = connectionObstacles(fromBox, toBox, options.obstacles === undefined ? [] : options.obstacles);
  const candidates = candidateConnections(points, obstacles, options);
  const rate = rateConnection.bind(undefined, points, obstacles, options);
  return connectionResult(points, bestConnection(candidates, rate), options);
}

export function routeEdges(edges, boxes, { gap = 4, radius = 8, labelFontSize = 10, labelObstacles = [] } = {}) {
  const ports = spreadPorts(edges, boxes);
  const avoid = [];
  const routed = edges.map((edge) => {
    const from = boxes.get(edge.from);
    const to = boxes.get(edge.to);
    if (!from || !to) return null;
    const port = ports.get(edge) || {};
    const offset = port.fromOffset ?? port.toOffset ?? 0;
    const result = connectionPath(from, to, {
      fromSide: edge.fromSide,
      toSide: edge.toSide,
      route: edge.route,
      obstacles: boxes,
      start: port.from,
      end: port.to,
      offset,
      gap,
      radius,
      avoid,
    });
    for (let i = 0; i < result.points.length - 1; i += 1) avoid.push([result.points[i], result.points[i + 1]]);
    return result;
  });
  return placeLabels(routed, edges, boxes, { fontSize: labelFontSize, labelObstacles });
}
