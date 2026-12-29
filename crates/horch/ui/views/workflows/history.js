const DEPTH = 200;

export const startHistory = graph => ({ past: [], present: graph, future: [], group: null });

const pushed = (history, graph, group) => ({ past: [...history.past, history.present].slice(-DEPTH), present: graph, future: [], group });
const merged = (history, graph) => ({ ...history, present: graph, future: [] });
const continues = (history, group) => group !== null && group === history.group;
const changed = (history, graph, group) => continues(history, group) ? merged(history, graph) : pushed(history, graph, group);

export const record = (history, graph, group = null) => graph === history.present ? history : changed(history, graph, group);

export const canUndo = history => history.past.length > 0;
export const canRedo = history => history.future.length > 0;

const back = history => ({ past: history.past.slice(0, -1), present: history.past.at(-1), future: [history.present, ...history.future], group: null });
const forth = history => ({ past: [...history.past, history.present], present: history.future[0], future: history.future.slice(1), group: null });
export const undo = history => canUndo(history) ? back(history) : history;
export const redo = history => canRedo(history) ? forth(history) : history;
