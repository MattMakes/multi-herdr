import { spawn } from "node:child_process";

const HORCH: string = __HORCH__;
const EXTRA: string[] = __HORCH_EXTRA__;
const SHUTDOWN_CAP_MS = 500;

function sessionId(ctx: any): string | undefined {
  try {
    return ctx?.sessionManager?.getSessionId();
  } catch {
    return undefined;
  }
}

function modelId(ctx: any): string | undefined {
  try {
    return ctx?.model?.id;
  } catch {
    return undefined;
  }
}

function send(kind: string, ctx: any, fields: Record<string, unknown>): Promise<void> {
  return new Promise((resolve) => {
    try {
      const body = JSON.stringify({
        ...fields,
        session_id: sessionId(ctx),
        cwd: ctx?.cwd,
        model: modelId(ctx),
      });
      const child = spawn(HORCH, ["hook", "--harness", "pi", "--event", kind, ...EXTRA], {
        detached: true,
        stdio: ["pipe", "ignore", "ignore"],
      });
      child.on("error", () => resolve());
      child.on("exit", () => resolve());
      child.stdin?.on("error", () => undefined);
      child.stdin?.end(body);
      child.unref();
    } catch {
      resolve();
    }
  });
}

function fire(kind: string, ctx: any, fields: Record<string, unknown>): void {
  send(kind, ctx, fields).catch(() => undefined);
}

function capped(work: Promise<void>): Promise<void> {
  return new Promise((resolve) => {
    const timer = setTimeout(resolve, SHUTDOWN_CAP_MS);
    work
      .catch(() => undefined)
      .then(() => {
        clearTimeout(timer);
        resolve();
      });
  });
}

export default function horchJournal(pi: any): void {
  pi.on("session_start", (event: any, ctx: any) => {
    try {
      if (event?.reason === "reload") return;
      fire("session_start", ctx, { type: "session_start", reason: event?.reason });
    } catch {
      return;
    }
  });

  pi.on("input", (event: any, ctx: any) => {
    try {
      if (event?.source === "extension") return;
      fire("prompt", ctx, { type: "input", text: event?.text });
    } catch {
      return;
    }
  });

  pi.on("tool_execution_start", (event: any, ctx: any) => {
    try {
      fire("tool_start", ctx, {
        type: "tool_execution_start",
        tool_call_id: event?.toolCallId,
        tool_name: event?.toolName,
      });
    } catch {
      return;
    }
  });

  pi.on("tool_execution_end", (event: any, ctx: any) => {
    try {
      fire("tool_end", ctx, {
        type: "tool_execution_end",
        tool_call_id: event?.toolCallId,
        tool_name: event?.toolName,
        is_error: event?.isError === true,
      });
    } catch {
      return;
    }
  });

  pi.on("agent_settled", (event: any, ctx: any) => {
    try {
      fire("turn_end", ctx, { type: "agent_settled", aborted: event?.aborted === true });
    } catch {
      return;
    }
  });

  pi.on("session_shutdown", async (event: any, ctx: any) => {
    try {
      if (event?.reason === "reload") return;
      await capped(send("session_end", ctx, { type: "session_shutdown", reason: event?.reason }));
    } catch {
      return;
    }
  });
}
