import { COLUMN, GRID, NODE_W, PORT_Y, ROW, columnAfter, freePlace, snap, sourcesOf, targetsOf } from '../../canvas/layout.js';
import { makeRoom } from '../../canvas/spread.js';
import { sizeOf, sized, withSkills } from './kinds.js';

export const LIMITS = Object.freeze({ nodes: 60, edges: 400, name: 80, description: 500, instructions: 4000, prompt: 4000, skills: 3 });

export const emptyGraph = () => ({ version: 1, id: '', name: '', description: '', nodes: [], edges: [] });

export const SLUG_LENGTH = 63;
export const slugOf = name => name.toLowerCase().normalize('NFKD').replace(/[^a-z0-9]+/g, ' ').trim().replaceAll(' ', '-').slice(0, SLUG_LENGTH);

const idNumber = node => Number(/^n(\d+)$/.exec(node.id)?.[1] ?? 0);
export const nextId = graph => `n${Math.max(0, ...graph.nodes.map(idNumber)) + 1}`;
const isFull = graph => graph.nodes.length >= LIMITS.nodes;
const withNode = (graph, fields) => ({ ...graph, nodes: [...graph.nodes, { id: nextId(graph), ...fields }] });
export const addNode = (graph, fields) => isFull(graph) ? graph : withNode(graph, fields);

const patched = (id, patch) => node => node.id === id ? { ...node, ...patch } : node;
export const updateNode = (graph, id, patch) => ({ ...graph, nodes: graph.nodes.map(patched(id, patch)) });
export const nodeOf = (graph, id) => graph.nodes.find(node => node.id === id);
const placedAs = places => (node, index) => ({ ...node, x: places[index].x, y: places[index].y });
export function resized(graph, id, patch) {
  const roomy = makeRoom(graph.nodes.map(sized), id, sizeOf({ ...nodeOf(graph, id), ...patch }));
  return updateNode({ ...graph, nodes: graph.nodes.map(placedAs(roomy)) }, id, patch);
}
export const setSkills = (graph, id, skills) => updateNode(graph, id, withSkills(nodeOf(graph, id), skills));

const touches = id => edge => edge.from === id || edge.to === id;
const isApart = id => edge => !touches(id)(edge);
export const removeNode = (graph, id) => ({ ...graph, nodes: graph.nodes.filter(node => node.id !== id), edges: graph.edges.filter(isApart(id)) });

const isEdge = (from, to) => edge => edge.from === from && edge.to === to;
export const hasEdge = (graph, from, to) => graph.edges.some(isEdge(from, to));
export const disconnect = (graph, from, to) => ({ ...graph, edges: graph.edges.filter(edge => !isEdge(from, to)(edge)) });

export function reaches(graph, from, goal) {
  const seen = new Set([from]);
  for (const id of seen) {
    targetsOf(graph, id).forEach(seen.add, seen);
  }
  return seen.has(goal);
}

const REFUSALS = [
  [(graph, from, to) => from === to, 'A step cannot link to itself.'],
  [hasEdge, 'These 2 steps are already linked.'],
  [graph => graph.edges.length >= LIMITS.edges, `A workflow has at most ${LIMITS.edges} links.`],
  [(graph, from, to) => reaches(graph, to, from), 'This link would close a cycle, and a run needs an end.']
];

export const refusalOf = (graph, from, to) => REFUSALS.find(([applies]) => applies(graph, from, to))?.[1] ?? null;

export function connect(graph, from, to) {
  const refused = refusalOf(graph, from, to);
  return refused ? { graph, refused } : { graph: { ...graph, edges: [...graph.edges, { from, to }] }, refused: null };
}

const without = (graph, old) => old ? disconnect(graph, old.from, old.to) : graph;
export const linkRefusal = (graph, old, { from, to }) => refusalOf(without(graph, old), from, to);

export function link(graph, old, { from, to }) {
  const result = connect(without(graph, old), from, to);
  return result.refused ? { graph, refused: result.refused } : result;
}

const beside = (graph, node, side, size) => side === 'in'
  ? { x: node.x - (COLUMN - NODE_W) - size.w, y: node.y + ROW * sourcesOf(graph, node.id).length }
  : { x: columnAfter(sized(node)), y: node.y + ROW * targetsOf(graph, node.id).length };
const isAtSpot = (near, side) => !side || (near.isWire && side === near.side);
const spotPlace = (spot, side, size) => ({ x: side === 'in' ? spot.x - size.w : spot.x, y: spot.y - PORT_Y });
const wantedPlace = (graph, { near, spot }, side, size) => isAtSpot(near, side) ? spotPlace(spot, side, size) : beside(graph, nodeOf(graph, near.id), side, size);
const snapped = ({ x, y }) => ({ x: snap(x), y: snap(y) });
const placeFor = (graph, pick, side, size) => freePlace(graph.nodes.map(sized), { ...snapped(wantedPlace(graph, pick, side, size)), w: size.w, h: size.h + GRID });
const pairWith = (near, side, id) => side === 'in' ? [id, near.id] : [near.id, id];

export function addWork(graph, work, pick, side) {
  const added = addNode(graph, { ...work, ...placeFor(graph, pick, side, sizeOf(work)) });
  return side ? connect(added, ...pairWith(pick.near, side, added.nodes.at(-1).id)).graph : added;
}
export const addPicked = (graph, row, pick, teammate) => addWork(graph, { skill: row.id, teammate }, pick, row.place ?? pick.near?.side);
