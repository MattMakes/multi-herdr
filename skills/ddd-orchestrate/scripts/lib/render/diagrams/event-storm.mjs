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

function stormPhases(discover) {
  return [...(discover.phases || [])].sort(compareStormPhases);
}

function compareStormPhases(a, b) {
  return (a.order ?? 0) - (b.order ?? 0) || (a.id < b.id ? -1 : 1);
}

function stormPhaseLane(phase) {
  return { id: phase.id, label: phase.name || titleCase(phase.id) };
}

function stormLanes(phases, orphan) {
  const lanes = phases.map(stormPhaseLane);
  orphan.length && lanes.push({ id: '_unphased', label: 'No phase' });
  return lanes;
}

function byStormId(items = []) {
  return new Map((items || []).map(stormIdEntry));
}

function stormIdEntry(item) {
  return [item.id, item];
}

function stormSources(d, events) {
  return {
    actors: byStormId(d.actors),
    externals: byStormId(d.external_systems),
    pivotal: new Set([...(d.pivotal_events || []), ...events.filter((e) => e.pivotal).map((e) => e.id)]),
  };
}

function stormTimeline(lanes) {
  return {
    nodes: [], edges: [], usedCommands: new Set(), slotOf: new Map(),
    laneCounts: new Map(lanes.map((l) => [l.id, 0])),
  };
}

function addTimelineEvent(state, phaseIds, addSlot, commands, event) {
  const lane = phaseIds.has(event.phase) ? event.phase : '_unphased';
  const command = event.triggered_by ? commands.get(event.triggered_by) : null;
  addSlot(lane, event, command && !state.usedCommands.has(command.id) ? command : null);
  appendEventCommandEdge(state, event, command);
}

function appendEventCommandEdge(state, event, command) {
  const used = command && state.usedCommands.has(command.id);
  used && addCommandEdgeUnlessNodeExists(state, command, event);
}

function addCommandEdgeUnlessNodeExists(state, command, event) {
  const connection = stormCommandEdge(command.id, event.id);
  state.nodes.some(hasStormId.bind(undefined, connection.id)) || state.edges.push(connection);
}

function hasStormId(id, node) {
  return node.id === id;
}

function ownerCommandLane(state, owner) {
  const phases = (owner?.owns_events || []).map(stormEventLane.bind(undefined, state.slotOf)).filter(Boolean);
  return phases.length ? phases[phases.length - 1] : null;
}

function stormEventLane(slots, eventId) {
  return slots.get(eventId)?.lane;
}

function remainingCommandLane(state, sources, command) {
  const policy = sources.policies.find(stormPolicyFires.bind(undefined, command.id));
  const when = policy ? state.slotOf.get(policy.when) : null;
  const owner = sources.contexts.find(stormOwnsCommand.bind(undefined, command.id));
  const ownerLane = ownerCommandLane(state, owner);
  return when ? when.lane : ownerLane || sources.lanes[sources.lanes.length - 1].id;
}

function stormPolicyFires(command, policy) {
  return (policy.then || []).includes(command);
}

function stormOwnsCommand(command, context) {
  return (context.owns_commands || []).includes(command);
}

function addRemainingStormCommand(state, addSlot, sources, command) {
  state.usedCommands.has(command.id) || addSlot(remainingCommandLane(state, sources, command), null, command);
}

function addStormPolicy(state, discover, policy) {
  const at = state.slotOf.get(policy.when);
  if (!at) return;
  state.nodes.push(stormPolicyNode(policy, discover, at));
  state.edges.push({ id: `${policy.when}->${policy.id}`, from: policy.when, to: policy.id, kind: 'event' });
  (policy.then || []).forEach(addStormPolicyEdge.bind(undefined, state, policy.id));
}

function stormPolicyNode(policy, discover, at) {
  return { id: policy.id, ...policyText(policy, discover), kind: 'policy', sticky: true, lane: at.lane, slot: at.index, row: 'policy', searchText: policy.id };
}

function addStormPolicyEdge(state, policy, command) {
  state.usedCommands.has(command) && state.edges.push(stormCommandEdge(policy, command));
}

function readModelCommand(model, n) {
  return n.id === model.informs && n.row === 'command';
}

function addStormReadModel(state, model) {
  const command = state.nodes.find(readModelCommand.bind(undefined, model));
  if (!command) return;
  state.nodes.push(stormReadModelNode(model, command));
  state.edges.push({ id: `${model.id}->${model.informs}`, from: model.id, to: model.informs, kind: 'query' });
}

function stormReadModelNode(model, command) {
  return { id: model.id, ...stickyText(model.name || titleCase(model.id)), kind: 'read-model', sticky: true, lane: command.lane, slot: command.slot, row: 'read-model' };
}

function stormGraph(workspace, timeline) {
  const d = workspace.steps.discover;
  const state = stormTimeline(timeline.lanes);
  populateStormSlots(workspace, state, timeline);
  (d.policies || []).forEach(addStormPolicy.bind(undefined, state, d));
  (d.read_models || []).forEach(addStormReadModel.bind(undefined, state));
  return { nodes: state.nodes, edges: state.edges, groups: [] };
}

function populateStormSlots(workspace, state, timeline) {
  const d = workspace.steps.discover;
  const addSlot = pushSlot.bind(undefined, state, stormSources(d, timeline.events));
  const commands = byStormId(d.commands);
  timeline.events.forEach(addTimelineEvent.bind(undefined, state, timeline.phaseIds, addSlot, commands));
  commands.forEach(addRemainingStormCommand.bind(undefined, state, addSlot, remainingCommandSources(workspace, timeline.lanes)));
}

function remainingCommandSources(workspace, lanes) {
  return { policies: workspace.steps.discover.policies || [], contexts: workspace.steps.decompose?.bounded_contexts || [], lanes };
}

function stormHotspot({ id, text, near, kind }) {
  return { id, text, near, kind };
}

function stormHotspotNote(h) {
  return `${h.id} (${h.kind || 'hotspot'}) near ${h.near}: ${h.text}`;
}

function stormNotes(orphan, hotspots) {
  const notes = orphan.length ? [`${orphan.length} event(s) have no phase and sit in the "No phase" column.`] : [];
  return notes.concat(hotspots.map(stormHotspotNote));
}

function stormSpec(workspace, graph, lanes, orphan) {
  const hotspots = (workspace.steps.discover.hotspots || []).map(stormHotspot);
  return makeSpec({
    id: ID, kind: 'timeline',
    title: `Event storm · ${workspace.steps.understand?.system?.name || workspace.manifest?.title || 'big picture'}`,
    step: 'discover', graph, notes: stormNotes(orphan, hotspots), extra: { lanes, hotspots, wrap: WRAP },
  });
}

export function spec(workspace) {
  const timeline = planStormLanes(workspace.steps.discover);
  return stormSpec(workspace, stormGraph(workspace, timeline), timeline.lanes, timeline.orphan);
}

function planStormLanes(discover) {
  const phases = stormPhases(discover);
  const phaseIds = new Set(phases.map(stormId));
  const events = [...(discover.events || [])].sort(bySeq);
  const orphan = events.filter(unphasedStormEvent.bind(undefined, phaseIds));
  const lanes = stormLanes(phases, orphan);
  return { events, phaseIds, lanes, orphan };
}

function stormId(item) {
  return item.id;
}

function unphasedStormEvent(phaseIds, event) {
  return !phaseIds.has(event.phase);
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
