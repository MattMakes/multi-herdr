import fs from "node:fs";
import path from "node:path";
import { ExitError, STEPS } from "./manifest.mjs";
import { FOLDER, loadWorkspace } from "./workspace.mjs";
import { decisionRows } from "./render/explorers/decisions.mjs";

const USAGE = "usage: ddd plan <dir> [--mode full|next|strategic|from:<step>|status] [--json]";
const CLI = 'node "$(horch skills path ddd-orchestrate --script scripts/bin/ddd.mjs)"';
const PHASES = [
  { gate: "gate-1", steps: STEPS.slice(0, 4) },
  { gate: "gate-2", steps: STEPS.slice(4, 7) },
  { gate: "handoff", steps: STEPS.slice(7) },
];
const FANOUT = new Set(["define", "code", "contracts"]);
const INCOMPLETE = new Set(["pending", "stale", "draft"]);
const MODES = new Set(["full", "next", "strategic", "status"]);

const phaseOf = (step) => PHASES.find((phase) => phase.steps.includes(step));
const isDict = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
const asList = (v) => (Array.isArray(v) ? v : []);
const notSkipped = (statuses) => (step) => statuses[step] !== "skipped";

function takeValue(argv, i, name) {
  if (i + 1 >= argv.length) throw new ExitError(`${USAGE}\nddd plan: error: ${name} expects a value`, 2);
  return argv[i + 1];
}

function parseArgs(argv) {
  const args = { dir: null, mode: "full", json: false, help: false };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === "-h" || a === "--help") args.help = true;
    else if (a === "--json") args.json = true;
    else if (a === "--mode") args.mode = takeValue(argv, i++, a);
    else if (a.startsWith("--mode=")) args.mode = a.slice("--mode=".length);
    else if (a.startsWith("-") || args.dir !== null) throw new ExitError(`${USAGE}\nddd plan: error: unrecognized argument: ${a}`, 2);
    else args.dir = a;
  }
  return args;
}

function checkMode(mode) {
  if (MODES.has(mode)) return;
  if (!mode.startsWith("from:")) throw new ExitError(`${USAGE}\nddd plan: error: invalid mode '${mode}'`, 2);
  const step = mode.slice("from:".length);
  if (!STEPS.includes(step)) throw new ExitError(`ddd plan: error: invalid step '${step}' in --mode ${mode} (choose from ${STEPS.join(", ")})`, 2);
}

function readWorkspace(dir) {
  const ws = loadWorkspace(dir);
  if (!ws.manifest && fs.existsSync(path.join(ws.dddDir, "manifest.json"))) {
    throw new ExitError(`ddd plan: error: ${path.join(ws.dddDir, "manifest.json")} is not valid JSON`, 1);
  }
  return ws;
}

function stepStatuses(manifest) {
  const steps = isDict(manifest) && isDict(manifest.steps) ? manifest.steps : {};
  return Object.fromEntries(STEPS.map((s) => [s, isDict(steps[s]) && steps[s].status ? steps[s].status : "pending"]));
}

const firstIncomplete = (statuses, steps) => steps.find((s) => INCOMPLETE.has(statuses[s])) ?? null;
const runTwoDone = (dddDir) => fs.existsSync(path.join(dddDir, FOLDER.balance, "balance-final.json"));
const stepsFrom = (step) => phaseOf(step).steps.slice(phaseOf(step).steps.indexOf(step));

function finalOnly(state) {
  return { steps: [], final: !state.runTwoDone, stop_at: "handoff" };
}

function selectFull(state) {
  const first = firstIncomplete(state.statuses, STEPS);
  if (!first) return finalOnly(state);
  const phase = phaseOf(first);
  return { steps: stepsFrom(first).filter(notSkipped(state.statuses)), final: phase.gate === "handoff", stop_at: phase.gate };
}

function selectNext(state) {
  const first = firstIncomplete(state.statuses, STEPS);
  if (!first) return finalOnly(state);
  return { steps: [first], final: false, stop_at: phaseOf(first).gate };
}

function selectStrategic(state) {
  const first = firstIncomplete(state.statuses, PHASES[0].steps);
  const steps = first ? stepsFrom(first).filter(notSkipped(state.statuses)) : [];
  return { steps, final: false, stop_at: "gate-1" };
}

function selectStatus(state) {
  const first = firstIncomplete(state.statuses, STEPS);
  return { steps: [], final: false, stop_at: first ? phaseOf(first).gate : "handoff" };
}

function selectFrom(step) {
  const gate = phaseOf(step).gate;
  return { steps: stepsFrom(step), final: gate === "handoff", stop_at: gate };
}

const SELECTORS = { full: selectFull, next: selectNext, strategic: selectStrategic, status: selectStatus };

function selectSteps(mode, state) {
  if (mode.startsWith("from:")) return selectFrom(mode.slice("from:".length));
  return SELECTORS[mode](state);
}

function boundedContexts(ws) {
  const decompose = ws.steps.decompose;
  const ids = asList(isDict(decompose) ? decompose.bounded_contexts : []).filter((c) => isDict(c) && c.id).map((c) => String(c.id));
  if (!ids.length) {
    throw new ExitError(`ddd plan: error: ${path.join(ws.dddDir, FOLDER.decompose, "decompose.json")} has no bounded_contexts[]; steps 08 to 10 fan out per bounded context`, 1);
  }
  return [...new Set(ids)].sort();
}

const blockers = (prev) => (prev ? [prev] : []);
const validateCheck = (dir, step) => `${CLI} validate ${dir} --step ${step}`;
const taskId = (step, suffix) => [FOLDER[step], suffix].filter(Boolean).join("-");

function singleTask(step, prev, dir) {
  return [{ id: taskId(step), step, mode: "single", persona: `ddd-${step}`, blocked_by: blockers(prev), check: validateCheck(dir, step) }];
}

function fanoutTasks(step, prev, dir, contexts) {
  const perContext = contexts.map((context) => ({
    id: taskId(step, context), step, mode: "context", context, persona: `ddd-${step}`, blocked_by: blockers(prev),
    check: `${CLI} ${step} check-context ${dir} --context ${context}`,
  }));
  const merge = {
    id: taskId(step, "merge"), step, mode: "merge", persona: `ddd-${step}`,
    blocked_by: perContext.map((t) => t.id), check: validateCheck(dir, step),
  };
  return [...perContext, merge];
}

function finalTask(prev, dir) {
  return { id: taskId("balance", "final"), step: "balance", mode: "final", persona: "ddd-balance", blocked_by: blockers(prev), check: `${CLI} balance final ${dir}` };
}

function buildTasks(selection, dir, contextsOf) {
  const tasks = [];
  for (const step of selection.steps) {
    const prev = tasks.at(-1)?.id;
    tasks.push(...(FANOUT.has(step) ? fanoutTasks(step, prev, dir, contextsOf()) : singleTask(step, prev, dir)));
  }
  if (selection.final) tasks.push(finalTask(tasks.at(-1)?.id, dir));
  return tasks;
}

function blockingQuestionCount(ws) {
  const questions = Object.values(ws.steps).flatMap((doc) => asList(isDict(doc) ? doc.open_questions : []));
  return questions.filter((q) => isDict(q) && q.blocking).length;
}

function nextStep(state) {
  return firstIncomplete(state.statuses, STEPS) ?? (state.runTwoDone ? null : "balance");
}

function planRun(dir, mode) {
  checkMode(mode);
  const ws = readWorkspace(dir);
  const state = { statuses: stepStatuses(ws.manifest), runTwoDone: runTwoDone(ws.dddDir) };
  const selection = selectSteps(mode, state);
  return {
    ddd_dir: dir,
    mode,
    stop_at: selection.stop_at,
    next_step: nextStep(state),
    tasks: buildTasks(selection, dir, () => boundedContexts(ws)),
    statuses: STEPS.map((step) => ({ step, status: state.statuses[step] })),
    open_decisions: decisionRows(ws).filter((row) => row.open).length,
    blocking_questions: blockingQuestionCount(ws),
  };
}

function taskRow(task) {
  const what = task.context ? `${task.mode}:${task.context}` : task.mode;
  return [task.id, task.step, what, task.persona, task.blocked_by.join(",") || "-"];
}

function renderText(result) {
  const header = ["id", "step", "mode", "persona", "blocked_by"];
  const rows = [header, ...result.tasks.map(taskRow)];
  const widths = header.map((_, i) => Math.max(...rows.map((r) => r[i].length)));
  const lines = [`ddd plan ${result.ddd_dir} (mode ${result.mode})`, `next: ${result.next_step ?? "-"}`, ""];
  if (result.tasks.length) lines.push(...rows.map((r) => r.map((cell, i) => cell.padEnd(widths[i])).join("  ").trimEnd()));
  else lines.push("no tasks to queue");
  lines.push("", `stop at: ${result.stop_at}`, `open decisions: ${result.open_decisions}, blocking questions: ${result.blocking_questions}`);
  return lines.join("\n") + "\n";
}

export function main(argv) {
  const args = parseArgs(argv);
  if (args.help) { process.stdout.write(`${USAGE}\n`); return 0; }
  if (args.dir === null) throw new ExitError(`${USAGE}\nddd plan: error: the following arguments are required: dir`, 2);
  const result = planRun(args.dir, args.mode);
  process.stdout.write(args.json ? JSON.stringify(result, null, 2) + "\n" : renderText(result));
  return 0;
}
