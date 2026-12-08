import {
  makeSpec, fixedLayout, compose, composeParts, titleCase, text, rect, group, MARGIN, esc, textWidth,
} from './_compose.mjs';

export const ID = 'event-storm';

export const WRAP = 6;
const SLOT_W = 128;
const STICKY_W = 112;
const STICKY_H = 56;
const ROW_GAP = 28;
const PHASE_GAP = 40;
const PHASE_HEAD = 36;
const ROWS = { actor: 0, command: 1, event: 2, policy: 3 };
const ROW_H = STICKY_H + ROW_GAP;
const BAND_GAP = 40;

export function available(workspace) {
  const d = workspace.steps?.discover;
  if (!d) return { ok: false, reason: 'needs 02-discover/discover.json', ids: [] };
  if (!Array.isArray(d.events) || !d.events.length) return { ok: false, reason: 'discover.json has no events', ids: [] };
  return { ok: true, reason: '', ids: [ID] };
}

export function stickyText(name) {
  const str = String(name || '');
  if (textWidth(str, 12) <= STICKY_W - 12) return { label: str };
  const words = str.split(/\s+/);
  if (words.length < 2) return { label: str };
  const avail = STICKY_W - 12;
  const fit = (str, max) => Math.min(max, avail / Math.max(1, textWidth(str, 1)));
  let best = 1;
  let bestScore = -1;
  for (let i = 1; i < words.length; i += 1) {
    const score = Math.min(fit(words.slice(0, i).join(' '), 12), fit(words.slice(i).join(' '), 10));
    if (score > bestScore) { bestScore = score; best = i; }
  }
  return { label: words.slice(0, best).join(' '), sublabel: words.slice(best).join(' ') };
}

export function policyText(p, d) {
  const name = String(p.name || '');
  const m = /^\s*(?:whenever|when)\s+(.+?)\s*,\s*(?:then\s+)?(.+)$/i.exec(name);
  if (m) return { label: `when ${m[1]}`, sublabel: `then ${m[2]}` };
  const ev = (d.events || []).find((e) => e.id === p.when);
  const cmds = (p.then || []).map((c) => (d.commands || []).find((x) => x.id === c)?.name || titleCase(c));
  if (ev && cmds.length) return { label: `when ${ev.name || titleCase(ev.id)}`, sublabel: `then ${cmds.join(', ')}` };
  return stickyText(name || titleCase(p.id));
}

const bySeq = (a, b) => (a.sequence ?? 0) - (b.sequence ?? 0) || (a.id < b.id ? -1 : 1);

function stormCommandEdge(from, to) {
  return { id: `${from}->${to}`, from, to, kind: 'command' };
}

function addStormActor(state, actors, parent, actorId, at) {
  const id = `${parent}@${actorId}`;
  state.nodes.push(stormActorNode(id, actors, actorId, at));
  state.edges.push(stormCommandEdge(id, parent));
}

function stormActorNode(id, actors, actor, at) {
  const external = actors.externals.get(actor);
  const name = stormActorName(external, actors.actors.get(actor), actor);
  return { id, ...stickyText(name), kind: external ? 'external' : 'actor', sticky: true, lane: at.lane, slot: at.index, row: 'actor', actor };
}

function stormActorName(external, actor, id) {
  return external ? external.name : actor ? actor.name : titleCase(id);
}

function stormEventNode(event, pivotal, { lane, index }) {
  return {
    id: event.id, ...stickyText(event.name || titleCase(event.id)), kind: 'event', sticky: true,
    lane, slot: index, row: 'event', pivotal: pivotal.has(event.id),
    searchText: [event.id, ...(event.data || [])].join(' '),
  };
}

function stormCommandNode(command, { lane, index }) {
  return { id: command.id, ...stickyText(command.name || titleCase(command.id)), kind: 'command', sticky: true, lane, slot: index, row: 'command' };
}

function addStormSlotEvent(state, event, at, pivotal) {
  state.slotOf.set(event.id, at);
  state.nodes.push(stormEventNode(event, pivotal, at));
}

function addStormSlotCommand(state, command, event, at) {
  state.usedCommands.add(command.id);
  state.nodes.push(stormCommandNode(command, at));
  event && state.edges.push(stormCommandEdge(command.id, event.id));
}

function slotActor(state, sources, command, event, at) {
  const actor = command ? command.actor ?? event?.actor ?? null : event?.actor;
  actor && addStormActor(state, sources, (command || event).id, actor, at);
}

function nextStormSlot(state, lane) {
  const index = state.laneCounts.get(lane);
  state.laneCounts.set(lane, index + 1);
  return { lane, index };
}

function pushSlot(state, sources, lane, event, command) {
  const at = nextStormSlot(state, lane);
  event && addStormSlotEvent(state, event, at, sources.pivotal);
  command && addStormSlotCommand(state, command, event, at);
  slotActor(state, sources, command, event, at);
}

export function spec(workspace) {
  const d = workspace.steps.discover;
  const dec = workspace.steps.decompose;
  const phases = [...(d.phases || [])].sort((a, b) => (a.order ?? 0) - (b.order ?? 0) || (a.id < b.id ? -1 : 1));
  const phaseIds = new Set(phases.map((p) => p.id));
  const events = [...(d.events || [])].sort(bySeq);
  const commands = new Map((d.commands || []).map((c) => [c.id, c]));
  const actors = new Map((d.actors || []).map((a) => [a.id, a]));
  const externals = new Map((d.external_systems || []).map((x) => [x.id, x]));
  const pivotal = new Set([...(d.pivotal_events || []), ...events.filter((e) => e.pivotal).map((e) => e.id)]);

  const orphan = events.filter((e) => !phaseIds.has(e.phase));
  const lanes = phases.map((p) => ({ id: p.id, label: p.name || titleCase(p.id) }));
  if (orphan.length) lanes.push({ id: '_unphased', label: 'No phase' });

  const nodes = [];
  const edges = [];
  const usedCommands = new Set();
  const slotOf = new Map();
  const laneCounts = new Map(lanes.map((l) => [l.id, 0]));
  const addSlot = pushSlot.bind(undefined, { nodes, edges, usedCommands, slotOf, laneCounts }, { actors, externals, pivotal });
  for (const e of events) {
    const laneId = phaseIds.has(e.phase) ? e.phase : '_unphased';
    const cmd = e.triggered_by ? commands.get(e.triggered_by) : null;
    addSlot(laneId, e, cmd && !usedCommands.has(cmd.id) ? cmd : null);
    if (cmd && usedCommands.has(cmd.id) && !nodes.some((n) => n.id === `${cmd.id}->${e.id}`)) {
      edges.push({ id: `${cmd.id}->${e.id}`, from: cmd.id, to: e.id, kind: 'command' });
    }
  }
  const policies = d.policies || [];
  for (const c of commands.values()) {
    if (usedCommands.has(c.id)) continue;
    const firedBy = policies.find((p) => (p.then || []).includes(c.id));
    const whenSlot = firedBy ? slotOf.get(firedBy.when) : null;
    let ownerLane = null;
    const owner = (dec?.bounded_contexts || []).find((bc) => (bc.owns_commands || []).includes(c.id));
    if (owner) {
      const phases = (owner.owns_events || []).map((eid) => slotOf.get(eid)?.lane).filter(Boolean);
      if (phases.length) ownerLane = phases[phases.length - 1];
    }
    const laneId = whenSlot ? whenSlot.lane : ownerLane || lanes[lanes.length - 1].id;
    addSlot(laneId, null, c);
  }
  for (const p of policies) {
    const at = slotOf.get(p.when);
    if (!at) continue;
    nodes.push({ id: p.id, ...policyText(p, d), kind: 'policy', sticky: true, lane: at.lane, slot: at.index, row: 'policy', searchText: p.id });
    edges.push({ id: `${p.when}->${p.id}`, from: p.when, to: p.id, kind: 'event' });
    for (const cid of p.then || []) if (usedCommands.has(cid)) edges.push({ id: `${p.id}->${cid}`, from: p.id, to: cid, kind: 'command' });
  }
  for (const rm of d.read_models || []) {
    const cmdNode = nodes.find((n) => n.id === rm.informs && n.row === 'command');
    if (!cmdNode) continue;
    nodes.push({ id: rm.id, ...stickyText(rm.name || titleCase(rm.id)), kind: 'read-model', sticky: true, lane: cmdNode.lane, slot: cmdNode.slot, row: 'read-model' });
    edges.push({ id: `${rm.id}->${rm.informs}`, from: rm.id, to: rm.informs, kind: 'query' });
  }
  const hotspots = (d.hotspots || []).map((h) => ({ id: h.id, text: h.text, near: h.near, kind: h.kind }));
  const notes = [];
  if (orphan.length) notes.push(`${orphan.length} event(s) have no phase and sit in the "No phase" column.`);
  if (hotspots.length) notes.push(...hotspots.map((h) => `${h.id} (${h.kind || 'hotspot'}) near ${h.near}: ${h.text}`));
  return makeSpec({
    id: ID,
    kind: 'timeline',
    title: `Event storm · ${workspace.steps.understand?.system?.name || workspace.manifest?.title || 'big picture'}`,
    step: 'discover',
    graph: { nodes, edges, groups: [] },
    notes,
    extra: { lanes, hotspots, wrap: WRAP },
  });
}

function measureStormSlot(slotWidths, laneCounts, node) {
  const key = `${node.lane}/${node.slot}`;
  const width = node.row === 'read-model' ? SLOT_W + STICKY_W + 8 : SLOT_W;
  slotWidths.set(key, Math.max(slotWidths.get(key) || SLOT_W, width));
  laneCounts.set(node.lane, Math.max(laneCounts.get(node.lane) || 0, node.slot + 1));
}

function measureStormSlots(lanes, nodes) {
  const widths = new Map();
  const counts = new Map(lanes.map((lane) => [lane.id, 0]));
  nodes.forEach(measureStormSlot.bind(undefined, widths, counts));
  return { widths, counts };
}

function recordBandSlot(geometry, widths, index, offset) {
  geometry.offsets.set(index, offset);
  return offset + (widths.get(`${geometry.lane.id}/${index}`) || SLOT_W);
}

function bandWidth(geometry, widths, start, end) {
  const recordSlot = recordBandSlot.bind(undefined, geometry, widths);
  let width = 0;
  for (let i = start; i < end; i += 1) width = recordSlot(i, width);
  return width;
}

function stormLaneGeometry(lane, x, slots, wrap) {
  const count = slots.counts.get(lane.id) || 0;
  const geometry = { lane: { ...lane, x, w: SLOT_W }, bands: Math.max(1, Math.ceil(count / wrap)), offsets: new Map() };
  geometry.lane.w = widestStormBand(geometry, count, wrap, slots.widths);
  return geometry;
}

function widestStormBand(geometry, count, wrap, widths) {
  let widest = SLOT_W;
  for (let band = 0; band < geometry.bands; band += 1) {
    widest = Math.max(widest, bandWidth(geometry, widths, band * wrap, Math.min(count, (band + 1) * wrap)));
  }
  return widest;
}

function placeStormLanes(lanes, slots, wrap) {
  const geometry = new Map();
  let x = MARGIN;
  for (const lane of lanes) x = addPlacedStormLane(geometry, slots, wrap, lane, x);
  return { geometry, width: Math.max(320, x - PHASE_GAP + MARGIN) };
}

function addPlacedStormLane(geometry, slots, wrap, lane, x) {
  const placed = stormLaneGeometry(lane, x, slots, wrap);
  geometry.set(lane.id, placed);
  return x + (placed.lane.w + PHASE_GAP);
}

const STORM_TOP = MARGIN + PHASE_HEAD;
const STORM_BAND_HEIGHT = 4 * ROW_H;

function stormNodeX(node, lane, widths) {
  const key = `${node.lane}/${node.slot}`;
  const width = widths.get(key) || SLOT_W;
  const right = lane?.lane.x + lane?.offsets.get(node.slot) + width - (SLOT_W - STICKY_W) / 2;
  return node.row === 'read-model' ? right - STICKY_W - 8 - STICKY_W : right - STICKY_W;
}

function stormNodeY(node, wrap) {
  const band = Math.floor(node.slot / wrap);
  const row = node.row === 'read-model' ? ROWS.command : ROWS[node.row] ?? ROWS.event;
  return STORM_TOP + band * STORM_BAND_HEIGHT + row * ROW_H;
}

function stormBox(geometry, widths, wrap, node) {
  const x = stormNodeX(node, geometry.get(node.lane), widths);
  const y = stormNodeY(node, wrap);
  return [node.id, { x, y, w: STICKY_W, h: STICKY_H }];
}

function stormExtent(lanes, { geometry, width }, boxes) {
  const maxBands = Math.max(1, ...Array.from(geometry.values(), stormBandCount));
  const height = STORM_TOP + maxBands * STORM_BAND_HEIGHT - ROW_GAP + BAND_GAP + MARGIN;
  return { boxes, lanes: lanes.map(placedLane.bind(undefined, geometry)), width, height, top: STORM_TOP, bandH: STORM_BAND_HEIGHT, maxBands };
}

function stormBandCount(lane) {
  return lane.bands;
}

function placedLane(geometry, lane) {
  const { x, w } = geometry.get(lane.id).lane;
  return { ...lane, x, w };
}

function place(spec) {
  const wrap = spec.wrap || WRAP;
  const lanes = spec.lanes || [];
  const slots = measureStormSlots(lanes, spec.graph.nodes);
  const placed = placeStormLanes(lanes, slots, wrap);
  const boxes = new Map(spec.graph.nodes.map(stormBox.bind(undefined, placed.geometry, slots.widths, wrap)));
  return stormExtent(lanes, placed, boxes);
}

function stormCenter(box) {
  return { x: box.x + box.w / 2, y: box.y + box.h / 2 };
}

function verticalStormRoute(a, b, ac, bc) {
  const down = ac.y < bc.y;
  return [{ x: ac.x, y: down ? a.y + a.h : a.y }, { x: bc.x, y: down ? b.y : b.y + b.h }];
}

function horizontalStormRoute(a, b, ac, bc) {
  const right = ac.x < bc.x;
  return [{ x: right ? a.x + a.w : a.x, y: ac.y }, { x: right ? b.x : b.x + b.w, y: bc.y }];
}

function stormPoint(x, y) {
  return { x, y };
}

function stormSideTurn(startX, turnX, endX, startY, endY) {
  return [stormPoint(startX, startY), stormPoint(turnX, startY), stormPoint(turnX, endY), stormPoint(endX, endY)];
}

function upStormRoute(a, b, ac, bc) {
  const right = bc.x > ac.x;
  const startX = right ? a.x + a.w : a.x;
  const endX = right ? b.x : b.x + b.w;
  const turnX = endX + (right ? -8 : 8);
  return stormSideTurn(startX, turnX, endX, ac.y, bc.y);
}

function downStormRoute(a, b, ac, bc) {
  const gapY = b.y - ROW_GAP / 2;
  return [{ x: ac.x, y: a.y + a.h }, { x: ac.x, y: gapY }, { x: bc.x, y: gapY }, { x: bc.x, y: b.y }];
}

function stormRoute(a, b) {
  const ac = stormCenter(a);
  const bc = stormCenter(b);
  const straight = Math.abs(ac.x - bc.x) < 1 ? verticalStormRoute : Math.abs(ac.y - bc.y) < 1 ? horizontalStormRoute : null;
  const draw = straight || (ac.y > bc.y ? upStormRoute : downStormRoute);
  return draw(a, b, ac, bc);
}

function recordStormRoute(boxes, out, edge) {
  const a = boxes.get(edge.from);
  const b = boxes.get(edge.to);
  a && b && out.set(edge.id, { points: stormRoute(a, b), labelAt: null });
}

function routes(spec, boxes) {
  const out = new Map();
  spec.graph.edges.forEach(recordStormRoute.bind(undefined, boxes, out));
  return out;
}

export function build(spec) {
  const geo = place(spec);
  const laid = fixedLayout({ nodes: geo.boxes, edges: routes(spec, geo.boxes), width: geo.width, height: geo.height });
  const underlay = [];
  const extras = [];
  const dId = spec.id;
  geo.lanes.forEach((l, i) => {
    const y = MARGIN;
    const h = geo.height - MARGIN * 2;
    underlay.push(rect({ x: l.x - 8, y, width: l.w + 16, height: h, rx: 8, cls: 'lane', fill: i % 2 ? 'var(--grid)' : 'var(--node-fill)', stroke: 'none', 'data-lane': l.id }));
    underlay.push(text(l.x + l.w / 2, y + 22, l.label, { cls: 't-boundary t-title', size: 13, weight: 600, width: l.w }));
  });
  for (const n of spec.graph.nodes) {
    if (!n.pivotal) continue;
    const b = geo.boxes.get(n.id);
    const x = b.x + b.w + (SLOT_W - STICKY_W) / 2;
    extras.push(`<path d="M ${x} ${MARGIN + PHASE_HEAD - 8} V ${geo.height - MARGIN}" class="pivotal-divider" stroke="var(--event)" stroke-width="2" stroke-dasharray="2 6" fill="none" data-pivotal="${esc(n.id)}"/>`);
    extras.push(text(x, geo.height - MARGIN - 6, 'pivotal', { cls: 't-muted', size: 8 }));
  }
  for (const h of spec.hotspots || []) {
    const b = geo.boxes.get(h.near);
    if (!b) continue;
    const cx = b.x + b.w - 4;
    const cy = b.y + 4;
    extras.push(group([
      `<path d="M ${cx - 11} ${cy + 11} L ${cx} ${cy - 11} L ${cx + 11} ${cy + 11} Z" fill="var(--sticky-hotspot-fill)" stroke="var(--sticky-hotspot-stroke)" stroke-width="1"/>`,
      `<title>${esc(`${h.id}: ${h.text}`)}</title>`,
      text(cx, cy + 8, h.id, { cls: 't-node', size: 7, weight: 700, fill: 'var(--sticky-hotspot-ink)' }),
    ], { class: 'hotspot', 'data-hotspot': h.id }));
  }
  const catalog = { nodes: { hotspot: 'Hotspot' }, edges: { command: 'triggers', event: 'when', query: 'informs' } };
  const specForLegend = (spec.hotspots || []).length
    ? { ...spec, graph: { ...spec.graph, nodes: [...spec.graph.nodes, { id: '_hotspot-legend', kind: 'hotspot', sticky: true }] } }
    : spec;
  return { laid, opts: { extras, underlay, catalog }, legendSpec: specForLegend, warnings: [] };
}

export function parts(spec) {
  const b = build(spec);
  return { ...composeParts(b.legendSpec, b.laid, b.opts), laid: b.laid, warnings: b.warnings };
}

export async function svg(spec, { standalone = true } = {}) {
  const b = build(spec);
  return { svg: compose(b.legendSpec, b.laid, { standalone, ...b.opts }), layout: b.laid, warnings: b.warnings };
}
