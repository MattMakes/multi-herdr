import { NODE_H, NODE_W } from '../../canvas/layout.js';
import { isOwn } from './runs-on.js';

const RUNS_LINE = 28;

export const sizeOf = node => ({ w: NODE_W, h: NODE_H + (isOwn(node.runs_on) ? RUNS_LINE : 0) });
export const sized = node => ({ ...node, ...sizeOf(node) });
