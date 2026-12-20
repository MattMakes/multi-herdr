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

function safe<T>(get: () => T): T | undefined {
  try {
    return get();
  } catch {
    return undefined;
  }
}

function body(ctx: any, fields: Fields): string {
  return JSON.stringify({
    ...fields,
    session_id: safe(() => ctx.sessionManager.getSessionId()),
    cwd: safe(() => ctx.cwd),
    model: safe(() => ctx.model.id),
  });
}

function launch(kind: string, input: string, done: () => void): boolean {
  const args = ["hook", "--harness", "pi", "--event", kind, ...EXTRA];
  const child = spawn(HORCH, args, { detached: true, stdio: ["pipe", "ignore", "ignore"] });
  child.on("error", done);
  child.on("exit", done);
  child.stdin?.on("error", done);
  child.stdin?.end(input);
  child.unref();
  return true;
}

function send(rule: Rule, event: any, ctx: any): Promise<void> {
  if (safe(() => rule.skip?.(event) === true) !== false) return Promise.resolve();
  const fields = safe(() => rule.fields(event)) ?? {};
  return new Promise((resolve) => {
    if (!safe(() => launch(rule.kind, body(ctx, fields), () => resolve()))) resolve();
  });
}

function capped(work: Promise<void>): Promise<void> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const cap = new Promise<void>((resolve) => {
    timer = setTimeout(resolve, SHUTDOWN_CAP_MS);
  });
  return Promise.race([work, cap])
    .catch(() => undefined)
    .finally(() => clearTimeout(timer));
}

export default function horchJournal(pi: any): void {
  for (const [name, rule] of Object.entries(RULES)) {
    pi.on(name, (event: any, ctx: any) => {
      send(rule, event, ctx).catch(() => undefined);
    });
  }
  pi.on("session_shutdown", (event: any, ctx: any) => capped(send(SHUTDOWN, event, ctx)));
}
