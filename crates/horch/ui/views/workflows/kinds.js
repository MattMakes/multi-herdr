import { NODE_H, NODE_W } from '../../canvas/layout.js';
import { isOwn } from './runs-on.js';

const RUNS_LINE = 28;
const ORCHESTRATOR_H = 148;

export const kindOf = node => ['orchestrator', 'team'].find(kind => node[kind]) ?? 'step';
export const isStep = node => kindOf(node) === 'step';

const NAMES = { orchestrator: 'Orchestrator', team: 'Team' };
export const titleOf = node => node.title ?? node.skill ?? NAMES[kindOf(node)];
export const skillsOf = work => work.skills ?? [work.skill].filter(Boolean);

const SIZES = {
  step: node => ({ w: NODE_W, h: NODE_H + (isOwn(node.runs_on) ? RUNS_LINE : 0) }),
  orchestrator: () => ({ w: NODE_W, h: ORCHESTRATOR_H })
};
export const sizeOf = node => SIZES[kindOf(node)](node);
export const sized = node => ({ ...node, ...sizeOf(node) });

const MISSING = {
  step: () => [],
  orchestrator: ({ orchestrator: { prompt } }) => prompt.trim() ? [] : ['write the prompt of the orchestrator']
};
const asProblem = node => text => ({ node: node.id, text });
export const missingIn = graph => graph.nodes.flatMap(node => MISSING[kindOf(node)](node).map(asProblem(node)));
