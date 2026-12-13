import fs from "node:fs";
import path from "node:path";
import { ExitError, STEPS } from "../lib/manifest.mjs";
import { FOLDER, loadWorkspace } from "../lib/workspace.mjs";
import { decisionRows } from "../lib/render/explorers/decisions.mjs";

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
const VALID_MODES = new Set([...MODES, ...STEPS.map((step) => `from:${step}`)]);
const HEADER = ["id", "step", "mode", "persona", "blocked_by"];

const phaseOf = (step) => PHASES.find((phase) => phase.steps.includes(step));
const isDict = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
const asList = (v) => (Array.isArray(v) ? v : []);
const notSkipped = (statuses) => (step) => statuses[step] !== "skipped";
const fromStep = (mode) => mode.slice("from:".length);

const usageError = (message) => new ExitError(`${USAGE}\nddd plan: error: ${message}`, 2);

function usageFail(message) {
  throw usageError(message);
}

const valueAfter = (argv, i, name) => argv[i + 1] ?? usageFail(`${name} expects a value`);

function setHelp(args) {
  args.help = true;
  return 0;
}

function setJson(args) {
  args.json = true;
  return 0;
}

function setMode(args, argv, i) {
  args.mode = valueAfter(argv, i, argv[i]);
  return 1;
}

function setInlineMode(args, argv, i) {
  args.mode = argv[i].slice("--mode=".length);
  return 0;
}

function setDir(args, argv, i) {
  args.dir = argv[i];
  return 0;
}

function rejectArg(args, argv, i) {
  usageFail(`unrecognized argument: ${argv[i]}`);
}

const FLAGS = new Map([["-h", setHelp], ["--help", setHelp], ["--json", setJson], ["--mode", setMode]]);
const isInlineMode = (arg) => arg.startsWith("--mode=");
const isUnrecognized = (arg, args) => arg.startsWith("-") || args.dir !== null;
const positionalHandler = (arg, args) => (isUnrecognized(arg, args) ? rejectArg : setDir);
const nonFlagHandler = (arg, args) => (isInlineMode(arg) ? setInlineMode : positionalHandler(arg, args));
const handlerOf = (arg, args) => FLAGS.get(arg) ?? nonFlagHandler(arg, args);

function parseArgs(argv) {
  const args = { dir: null, mode: "full", json: false, help: false };
  for (let i = 0; i < argv.length; i++)
    i += handlerOf(argv[i], args)(args, argv, i);
  return args;
}

const stepError = (mode) =>
  new ExitError(`ddd plan: error: invalid step '${fromStep(mode)}' in --mode ${mode} (choose from ${STEPS.join(", ")})`, 2);

function rejectMode(mode) {
  throw mode.startsWith("from:") ? stepError(mode) : usageError(`invalid mode '${mode}'`);
}

const checkMode = (mode) => VALID_MODES.has(mode) || rejectMode(mode);

function readWorkspace(dir) {
  const ws = loadWorkspace(dir);
  if (!ws.manifest && fs.existsSync(path.join(ws.dddDir, "manifest.json"))) {
    throw new ExitError(`ddd plan: error: ${path.join(ws.dddDir, "manifest.json")} is not valid JSON`, 1);
  }
  return ws;
}

const manifestSteps = (manifest) => (isDict(manifest) && isDict(manifest.steps) ? manifest.steps : {});
const statusOf = (entry) => (isDict(entry) && entry.status ? entry.status : "pending");
const statusEntry = (steps) => (step) => [step, statusOf(steps[step])];
const stepStatuses = (manifest) => Object.fromEntries(STEPS.map(statusEntry(manifestSteps(manifest))));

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
  return first ? { steps: [first], final: false, stop_at: phaseOf(first).gate } : finalOnly(state);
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
  return mode.startsWith("from:") ? selectFrom(fromStep(mode)) : SELECTORS[mode](state);
}

const hasId = (context) => isDict(context) && context.id;
const contextId = (context) => String(context.id);
const contextIds = (decompose) => asList(isDict(decompose) ? decompose.bounded_contexts : []).filter(hasId).map(contextId);

function boundedContexts(ws) {
  const ids = contextIds(ws.steps.decompose);
  if (!ids.length) {
    throw new ExitError(`ddd plan: error: ${path.join(ws.dddDir, FOLDER.decompose, "decompose.json")} has no bounded_contexts[]; steps 08 to 10 fan out per bounded context`, 1);
  }
  return [...new Set(ids)].sort();
}

const blockers = (prev) => (prev ? [prev] : []);
const validateCheck = (dir, step) => `${CLI} validate ${dir} --step ${step}`;
const taskId = (step, suffix) => [FOLDER[step], suffix].filter(Boolean).join("-");
const idOfTask = (task) => task.id;

function singleTask(step, prev, dir) {
  return [{ id: taskId(step), step, mode: "single", persona: `ddd-${step}`, blocked_by: blockers(prev), check: validateCheck(dir, step) }];
}

const OWN_FILES = {
  define: (ctx) => [`contexts/${ctx}.json`, `contexts/${ctx}.md`],
  code: (ctx) => [`contexts/${ctx}.json`, `contexts/${ctx}.md`, `${ctx}/`, `.prefill/${ctx}.md`],
  contracts: (ctx) => [`contexts/${ctx}.json`, `contexts/${ctx}.md`],
};

const ownPath = (dir, step) => (rel) => {
  const full = path.join(dir, FOLDER[step], rel);
  return rel.endsWith("/") ? `${full}/` : full;
};

const ownFiles = (step, dir, context) => OWN_FILES[step](context).map(ownPath(dir, step));

const contextTask = (step, prev, dir) => (context) => ({
  id: taskId(step, context), step, mode: "context", context, persona: `ddd-${step}`, blocked_by: blockers(prev),
  check: `${CLI} ${step} check-context ${dir} --context ${context}`,
  own: ownFiles(step, dir, context),
});

const mergeTask = (step, dir, perContext) => ({
  id: taskId(step, "merge"), step, mode: "merge", persona: `ddd-${step}`,
  blocked_by: perContext.map(idOfTask), check: validateCheck(dir, step),
});

function fanoutTasks(step, prev, dir, contexts) {
  const perContext = contexts.map(contextTask(step, prev, dir));
  return [...perContext, mergeTask(step, dir, perContext)];
}

function finalTask(prev, dir) {
  return { id: taskId("balance", "final"), step: "balance", mode: "final", persona: "ddd-balance", blocked_by: blockers(prev), check: `${CLI} balance final ${dir}` };
}

const lastId = (tasks) => tasks.at(-1)?.id;
const stepTasks = (step, prev, dir, contextsOf) => (FANOUT.has(step) ? fanoutTasks(step, prev, dir, contextsOf()) : singleTask(step, prev, dir));
const appendStep = (dir, contextsOf) => (tasks, step) => [...tasks, ...stepTasks(step, lastId(tasks), dir, contextsOf)];
const withFinal = (tasks, final, dir) => (final ? [...tasks, finalTask(lastId(tasks), dir)] : tasks);

function buildTasks(selection, dir, contextsOf) {
  const tasks = selection.steps.reduce(appendStep(dir, contextsOf), []);
  return withFinal(tasks, selection.final, dir);
}

const questionsOf = (doc) => asList(isDict(doc) ? doc.open_questions : []);
const isBlocking = (question) => isDict(question) && question.blocking;
const blockingQuestionCount = (ws) => Object.values(ws.steps).flatMap(questionsOf).filter(isBlocking).length;
const isOpen = (row) => row.open;
const statusRows = (statuses) => STEPS.map((step) => ({ step, status: statuses[step] }));

function nextStep(state) {
  return firstIncomplete(state.statuses, STEPS) ?? (state.runTwoDone ? null : "balance");
}

function workspaceCounts(ws, state) {
  return {
    statuses: statusRows(state.statuses),
    open_decisions: decisionRows(ws).filter(isOpen).length,
    blocking_questions: blockingQuestionCount(ws),
  };
}

function planRun(dir, mode) {
  checkMode(mode);
  const ws = readWorkspace(dir);
  const state = { statuses: stepStatuses(ws.manifest), runTwoDone: runTwoDone(ws.dddDir) };
  const selection = selectSteps(mode, state);
  const tasks = buildTasks(selection, dir, boundedContexts.bind(undefined, ws));
  return { ddd_dir: dir, mode, stop_at: selection.stop_at, next_step: nextStep(state), tasks, ...workspaceCounts(ws, state) };
}

function taskRow(task) {
  const what = task.context ? `${task.mode}:${task.context}` : task.mode;
  return [task.id, task.step, what, task.persona, task.blocked_by.join(",") || "-"];
}

const columnWidths = (rows) => HEADER.map((_, i) => Math.max(...rows.map((r) => r[i].length)));
const padRow = (widths) => (row) => row.map((cell, i) => cell.padEnd(widths[i])).join("  ").trimEnd();

function taskTable(tasks) {
  const rows = [HEADER, ...tasks.map(taskRow)];
  return rows.map(padRow(columnWidths(rows)));
}

const taskLines = (tasks) => (tasks.length ? taskTable(tasks) : ["no tasks to queue"]);

const hasOwn = (task) => Array.isArray(task.own);
const ownFlags = (task) => task.own.map((file) => `--own ${file}`).join(" ");
const ownLine = (task) => `${task.id}: ${ownFlags(task)}`;

function ownLines(tasks) {
  const owning = tasks.filter(hasOwn);
  return owning.length ? ["", "own:", ...owning.map(ownLine)] : [];
}

const headerLines = (result) => [`ddd plan ${result.ddd_dir} (mode ${result.mode})`, `next: ${result.next_step ?? "-"}`, ""];

const footerLines = (result) => [
  "",
  `stop at: ${result.stop_at}`,
  `open decisions: ${result.open_decisions}, blocking questions: ${result.blocking_questions}`,
];

function renderText(result) {
  const lines = [...headerLines(result), ...taskLines(result.tasks), ...ownLines(result.tasks), ...footerLines(result)];
  return lines.join("\n") + "\n";
}

const dirOf = (args) => args.dir ?? usageFail("the following arguments are required: dir");

function planOutput(args) {
  const result = planRun(dirOf(args), args.mode);
  return args.json ? JSON.stringify(result, null, 2) + "\n" : renderText(result);
}

export function main(argv) {
  const args = parseArgs(argv);
  process.stdout.write(args.help ? `${USAGE}\n` : planOutput(args));
  return 0;
}
