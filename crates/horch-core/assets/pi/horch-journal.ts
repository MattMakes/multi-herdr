import { spawn } from "node:child_process";

const HORCH: string = __HORCH__;
const EXTRA: string[] = __HORCH_EXTRA__;
const SHUTDOWN_CAP_MS = 500;

type Fields = Record<string, unknown>;
type Rule = { kind: string; skip?: (event: any) => boolean; fields: (event: any) => Fields };

const RULES: Record<string, Rule> = {
  session_start: {
    kind: "session_start",
    skip: (e) => e?.reason === "reload",
    fields: (e) => ({ type: "session_start", reason: e?.reason }),
  },
  input: {
    kind: "prompt",
    skip: (e) => e?.source === "extension",
    fields: (e) => ({ type: "input", text: e?.text }),
  },
  tool_execution_start: {
    kind: "tool_start",
    fields: (e) => ({ type: "tool_execution_start", tool_call_id: e?.toolCallId, tool_name: e?.toolName }),
  },
  tool_execution_end: {
    kind: "tool_end",
    fields: (e) => ({
      type: "tool_execution_end",
      tool_call_id: e?.toolCallId,
      tool_name: e?.toolName,
      is_error: e?.isError === true,
    }),
  },
  agent_settled: {
    kind: "turn_end",
    fields: (e) => ({ type: "agent_settled", aborted: e?.aborted === true }),
  },
};

const SHUTDOWN: Rule = {
  kind: "session_end",
  skip: (e) => e?.reason === "reload",
  fields: (e) => ({ type: "session_shutdown", reason: e?.reason }),
};

function body(ctx: any, fields: Fields): string {
  const session = { session_id: ctx?.sessionManager?.getSessionId?.(), cwd: ctx?.cwd, model: ctx?.model?.id };
  return JSON.stringify({ ...fields, ...session });
}

function ignore(): void {}

function launch(kind: string, input: string, done: () => void): void {
  const args = ["hook", "record", "--harness", "pi", "--event", kind, ...EXTRA];
  const child = spawn(HORCH, args, { detached: true, stdio: ["pipe", "ignore", "ignore"] });
  child.on("error", done);
  child.on("exit", done);
  child.stdin?.on("error", done);
  child.stdin?.end(input);
  child.unref();
}

function send(rule: Rule, event: any, ctx: any): Promise<void> {
  const skipped = rule.skip?.(event) === true;
  return skipped ? Promise.resolve() : new Promise(launch.bind(null, rule.kind, body(ctx, rule.fields(event))));
}

function guarded(rule: Rule, event: any, ctx: any): Promise<void> {
  return Promise.resolve().then(send.bind(null, rule, event, ctx)).catch(ignore);
}

function arm(timer: { id?: ReturnType<typeof setTimeout> }, resolve: () => void): void {
  timer.id = setTimeout(resolve, SHUTDOWN_CAP_MS);
}

function capped(work: Promise<void>): Promise<void> {
  const timer: { id?: ReturnType<typeof setTimeout> } = {};
  const cap = new Promise<void>(arm.bind(null, timer));
  return Promise.race([work, cap]).finally(clearTimeout.bind(null, timer.id));
}

function fire(rule: Rule, event: any, ctx: any): void {
  guarded(rule, event, ctx);
}

function shutdown(event: any, ctx: any): Promise<void> {
  return capped(guarded(SHUTDOWN, event, ctx));
}

export default function horchJournal(pi: any): void {
  pi.on("session_start", fire.bind(null, RULES.session_start));
  pi.on("input", fire.bind(null, RULES.input));
  pi.on("tool_execution_start", fire.bind(null, RULES.tool_execution_start));
  pi.on("tool_execution_end", fire.bind(null, RULES.tool_execution_end));
  pi.on("agent_settled", fire.bind(null, RULES.agent_settled));
  pi.on("session_shutdown", shutdown);
}
