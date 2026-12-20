import { variant } from './workspaces.mjs';

const KINDS = ['event', 'command', 'query', 'response', 'notice'];

const context = (id) => ({ id, name: `Context ${id}`, subdomains: [], owns_events: [], owns_commands: [], owns_aggregates: [] });

function nextSeed(seed) {
  return (seed * 1103515245 + 12345) % 2147483648;
}

function pick(list, seed) {
  return list[seed % list.length];
}

function consumersFor(parties, seed) {
  const first = pick(parties, seed >> 3);
  return seed % 4 === 0 ? [first, pick(parties, seed >> 7)] : [first];
}

const appendSeed = (seeds) => [...seeds, nextSeed(seeds[seeds.length - 1])];

function seedChain(start, count) {
  return Array.from({ length: count }).reduce(appendSeed, [start]).slice(1);
}

const randomMessage = (parties) => (seed, i) => ({
  id: `m${String(i).padStart(2, '0')}`,
  kind: pick(KINDS, seed >> 5),
  producer: pick(parties, seed >> 11),
  consumers: consumersFor(parties, seed >> 13),
});

function randomMessages(parties, count, start) {
  return seedChain(start, count).map(randomMessage(parties));
}

function applyGraph(steps, { contexts, deployables, messages }) {
  steps.decompose = { ...steps.decompose, bounded_contexts: contexts.map(context), relationships: [] };
  steps.organise = { ...steps.organise, deployables };
  steps.connect = { ...steps.connect, messages, flows: [] };
}

const graphWorkspace = (graph) => variant((steps) => applyGraph(steps, graph));

const DENSE_CONTEXTS = ['c1', 'c2', 'c3', 'c4', 'c5', 'c6', 'c7', 'c8'];
const DENSE_PARTIES = [...DENSE_CONTEXTS, 'subscriber', 'packer', 'stripe', 'courier'];
const DENSE_BASE = {
  contexts: DENSE_CONTEXTS,
  deployables: [
    { id: 'd1', name: 'One', contexts: ['c1', 'c2', 'c3'], data_store: 'own' },
    { id: 'd2', contexts: ['c4', 'c5'], data_store: 'shared' },
    { id: 'd3', name: 'Three', contexts: ['c6'], data_store: 'own' },
  ],
};

export function denseWorkspace(start) {
  return graphWorkspace({ ...DENSE_BASE, messages: randomMessages(DENSE_PARTIES, 22, start) });
}

const CHAIN = Array.from({ length: 14 }, (_, i) => `k${String(i + 1).padStart(2, '0')}`);

const chainLink = (id, i) => ({ id: `link-${id}`, kind: 'event', producer: id, consumers: [CHAIN[i + 1]] });

const WIDE_GRAPH = {
  contexts: CHAIN,
  deployables: [{ id: 'front', contexts: ['k01', 'k02', 'k05'], data_store: 'own' }, { id: 'back', contexts: ['k13', 'k14'] }],
  messages: [
    ...CHAIN.slice(0, -1).map(chainLink),
    { id: 'start', kind: 'command', producer: 'subscriber', consumers: ['k01'] },
    { id: 'down', kind: 'event', producer: 'k01', consumers: ['k13'] },
    { id: 'down-again', kind: 'query', producer: 'k01', consumers: ['k13'] },
    { id: 'side', kind: 'event', producer: 'k02', consumers: ['k14', 'k13'] },
    { id: 'skip', kind: 'command', producer: 'subscriber', consumers: ['k13'] },
    { id: 'fan', kind: 'event', producer: 'k05', consumers: ['k08', 'k09', 'k10', 'k11', 'k12'] },
    { id: 'pay', kind: 'command', producer: 'k07', consumers: ['stripe'] },
    { id: 'ship', kind: 'command', producer: 'k14', consumers: ['courier'] },
  ],
};

export const wideWorkspace = () => graphWorkspace(WIDE_GRAPH);

const band = (prefix) => [1, 2, 3, 4, 5].map((n) => `${prefix}${n}`);
const STACK = [...band('a'), ...band('b'), ...band('c')];
const stackLink = (id, i) => ({ id: `s-${id}`, kind: 'event', producer: id, consumers: [STACK[i + 1]] });

const STACK_GRAPH = {
  contexts: STACK,
  deployables: [{ id: 'ga', contexts: band('a') }, { id: 'gb', contexts: band('b') }, { id: 'gc', contexts: band('c') }],
  messages: [
    ...STACK.slice(0, -1).map(stackLink),
    { id: 'last-ab', kind: 'command', producer: 'a5', consumers: ['b5'] },
    { id: 'last-bc', kind: 'command', producer: 'b5', consumers: ['c5'] },
    { id: 'last-ac', kind: 'command', producer: 'a5', consumers: ['c5'] },
    { id: 'first-ab', kind: 'command', producer: 'a1', consumers: ['b1'] },
    { id: 'first-ac', kind: 'command', producer: 'a1', consumers: ['c1'] },
    { id: 'across', kind: 'query', producer: 'a1', consumers: ['a4'] },
    { id: 'top-across', kind: 'query', producer: 'b1', consumers: ['b4'] },
  ],
};

export const stackWorkspace = () => graphWorkspace(STACK_GRAPH);

const WARNING_GRAPH = {
  contexts: ['alpha', 'beta', 'gamma'],
  deployables: [
    { id: 'zeta', name: 'Zeta', contexts: ['alpha', 'alpha', 'nowhere'], data_store: 'own' },
    { id: 'empty', contexts: ['nowhere'] },
    { id: 'beta-box', contexts: ['beta'], data_store: 'shared' },
    { contexts: ['gamma'] },
  ],
  messages: [
    { id: 'self', kind: 'event', producer: 'alpha', consumers: ['alpha'] },
    { id: 'ghost', kind: 'event', producer: 'alpha', consumers: ['phantom'] },
    { id: 'fan', name: 'Fan out', kind: 'event', producer: 'alpha', consumers: ['gamma', 'beta', 'gamma'] },
    { id: 'ask', kind: 'query', producer: 'subscriber', consumers: ['beta'] },
    { id: 'card', kind: 'command', producer: 'beta', consumers: ['stripe'] },
    { id: 'mystery', kind: 'event', producer: 'courier', consumers: 'beta' },
    { id: 'orphan', kind: 'event', consumers: ['beta'] },
    { kind: 'event', producer: 'alpha', consumers: ['beta'] },
  ],
};

export const warningWorkspace = () => graphWorkspace(WARNING_GRAPH);

function untitle(steps, ws) {
  ws.manifest = {};
  delete steps.understand;
  steps.organise = { ...steps.organise, deployables: [] };
}

export const untitledWorkspace = () => variant(untitle);
