import { title } from '../../format.js';

const PARTS = ['harness', 'model', 'effort', 'approved'];
const MIDDLE_EFFORT = 'medium';

const filled = parts => ([key]) => Boolean(parts[key]);
const kept = parts => Object.fromEntries(Object.entries(parts).filter(filled(parts)));
const orNothing = parts => Object.keys(parts).length ? parts : undefined;
const ordered = parts => Object.fromEntries(PARTS.map(key => [key, parts[key]]));
const runsWith = parts => orNothing(kept(ordered(parts)));

export const isOwn = runs => Boolean(runs?.harness || runs?.model || runs?.effort);
export const splitValue = value => {
  const [harness, ...rest] = value.split('/');
  return { harness, model: rest.join('/') };
};

const defaultModel = (base, runs) => (runs.harness ?? base.harness) === base.harness ? base.model : undefined;
export function effective(choices, runs) {
  const base = choices?.default ?? {};
  const own = runs ?? {};
  return { harness: own.harness ?? base.harness, model: own.model ?? defaultModel(base, own), effort: own.effort ?? base.effort };
}
const nextWord = (_, letter) => ` ${letter.toUpperCase()}`;
const readable = id => id.replace(/^claude-/, '').replace(/^gpt-/, 'GPT-').replace(/(\d)-(?=\d{1,2}(?:-|$))/g, '$1.').replace(/([a-z])-(?=\d)/g, '$1 ').replace(/-([a-z])/g, nextWord);
export const modelName = (id = '') => id.includes('/') ? id : title(readable(id));
export const modelText = ({ harness, model }) => [title(harness), modelName(model)].filter(Boolean).join(' · ');
export const chosenText = (choices, runs) => {
  const now = effective(choices, runs);
  return [modelText(now), now.effort].filter(Boolean).join(' · ');
};

const isHarness = id => entry => entry.harness === id;
const isModel = id => entry => entry.model === id;
export const harnessOf = (choices, { harness }) => choices?.harnesses?.find(isHarness(harness));
export const modelOf = (choices, now) => harnessOf(choices, now)?.models.find(isModel(now.model));
export function needsApproval({ choices }, { teammate, runs_on }) {
  const known = choices.get(teammate);
  return Boolean(runs_on?.model && !runs_on.approved && modelOf(known, effective(known, runs_on))?.needs_approval);
}

const SLOTS = {
  run: { read: worker => worker.runs_on, write: (worker, runs) => ({ ...worker, runs_on: runs }) },
  alt: { read: worker => worker.fallback?.runs_on, write: (worker, runs) => ({ ...worker, fallback: orNothing(kept({ ...worker.fallback, runs_on: runs })) }) }
};
export const runsIn = (worker, slot) => SLOTS[slot].read(worker);
const patchRuns = (worker, slot, patch) => SLOTS[slot].write(worker, runsWith({ ...runsIn(worker, slot), ...patch }));

const newEffort = efforts => efforts.includes(MIDDLE_EFFORT) ? MIDDLE_EFFORT : efforts[0];
function effortFor(choices, runs, wanted) {
  const { effort } = effective(choices, runs);
  const efforts = modelOf(choices, wanted)?.efforts ?? [];
  if (!effort || efforts.includes(effort)) return { effort: runs?.effort };
  const next = newEffort(efforts);
  return { effort: next, notice: `${title(wanted.harness)} has no effort “${effort}” for ${modelName(wanted.model)}.${next ? ` The effort is now ${next}.` : ''}` };
}

const DEFAULT_MODEL = { harness: undefined, model: undefined, approved: undefined };
const nameOf = (worker, slot) => slot === 'alt' ? 'The second choice' : worker.teammate;
const isReserved = (choices, wanted) => Boolean(modelOf(choices, wanted)?.needs_approval);
const useDefault = (worker, slot) => ({ worker: patchRuns(worker, slot, DEFAULT_MODEL), notice: `${nameOf(worker, slot)} uses the default model again.` });
const modelNotice = (worker, slot, wanted) => `${nameOf(worker, slot)} runs on ${modelText(wanted)}.`;
function useModel(choices, worker, slot, wanted) {
  const { effort, notice = modelNotice(worker, slot, wanted) } = effortFor(choices, runsIn(worker, slot), wanted);
  return { worker: patchRuns(worker, slot, { ...wanted, effort, approved: isReserved(choices, wanted) }), notice };
}
export const chooseModel = (choices, worker, slot, value) => value ? useModel(choices, worker, slot, splitValue(value)) : useDefault(worker, slot);

export const chooseEffort = (worker, slot, effort) => patchRuns(worker, slot, { effort });
export const approve = (worker, slot) => patchRuns(worker, slot, { approved: true });
export const goToDefault = (worker, slot) => slot === 'alt' ? { ...worker, fallback: undefined } : { ...worker, runs_on: undefined };

const keepsFallback = (worker, teammate) => worker.fallback?.teammate && worker.fallback.teammate !== teammate;
const firstTeammate = (worker, teammate) => ({ ...worker, teammate, runs_on: undefined, fallback: keepsFallback(worker, teammate) ? worker.fallback : undefined });
export const chooseTeammate = (worker, slot, teammate) => slot === 'alt' ? { ...worker, fallback: teammate ? { teammate } : undefined } : firstTeammate(worker, teammate);

export const secondOf = (choices, worker) => worker.fallback?.teammate ?? choices.get(worker.teammate)?.fallback ?? '';
