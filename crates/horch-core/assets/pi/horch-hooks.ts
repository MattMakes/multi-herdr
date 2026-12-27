import { spawn } from "node:child_process";
import { homedir } from "node:os";
import { resolve } from "node:path";

const RUNNER_LIMIT_MS = 15_000;

type NativeEvent = "pre_tool" | "post_tool" | "turn_end";
type Entry = { type: "custom_message"; customType: string; content: string; display: boolean };
type Answer = { block?: boolean; reason?: string; continue?: boolean; entries?: Entry[] };

export default function horchHooks(pi: any): void {
  const commands: Partial<Record<NativeEvent, string>> = JSON.parse(process.env.HORCH_PI_HOOKS ?? "{}");
  const { pre_tool, post_tool, turn_end } = commands;
  if (pre_tool) pi.on("tool_call", (event: any, ctx: any) => failOpen(() => beforeTool(pi, pre_tool, event, ctx)));
  if (post_tool) pi.on("tool_result", (event: any, ctx: any) => failOpen(() => afterTool(pi, post_tool, event, ctx)));
  if (turn_end) refuseStopsOncePerPrompt(pi, turn_end);
}

async function beforeTool(pi: any, command: string, event: any, ctx: any): Promise<unknown> {
  const answer = await ask(command, toolInput(event, ctx));
  if (answer?.block) return { block: true, reason: answer.reason };
  tell(pi, answer);
  return undefined;
}

async function afterTool(pi: any, command: string, event: any, ctx: any): Promise<void> {
  tell(pi, await ask(command, toolInput(event, ctx)));
}

function refuseStopsOncePerPrompt(pi: any, command: string): void {
  let stopHookActive = false;
  pi.on("input", () => {
    stopHookActive = false;
  });
  pi.on("agent_before_settle", (event: any) =>
    failOpen(async () => {
      const answer = await ask(command, { stopHookActive });
      if (!answer) return undefined;
      const refused = answer.continue === true && !stopHookActive;
      if (refused) stopHookActive = true;
      const entries = [...event.entries, ...(answer.entries ?? [])];
      return refused ? { entries, continue: true } : { entries };
    }),
  );
}

async function failOpen<T>(hook: () => Promise<T>): Promise<T | undefined> {
  try {
    return await hook();
  } catch {
    return undefined;
  }
}

function toolInput(event: any, ctx: any): object {
  const { command, path } = event.input ?? {};
  return { toolName: event.toolName, input: { command, path: absolute(path, ctx.cwd) } };
}

function absolute(path: unknown, cwd: string): string | undefined {
  if (typeof path !== "string") return undefined;
  return resolve(cwd, path.replace(/^~(?=\/|$)/, homedir()));
}

function tell(pi: any, answer: Answer | undefined): void {
  for (const { customType, content, display } of answer?.entries ?? []) {
    pi.sendMessage({ customType, content, display }, { deliverAs: "steer" });
  }
}

async function ask(command: string, input: object): Promise<Answer | undefined> {
  const text = (await run(command, JSON.stringify(input))).trim();
  return text ? JSON.parse(text) : undefined;
}

function run(command: string, input: string): Promise<string> {
  return new Promise((done, failed) => {
    const child = spawn("/bin/sh", ["-c", command], { detached: true, stdio: ["pipe", "pipe", "ignore"] });
    const limit = setTimeout(() => {
      stopGroup(child.pid);
      child.stdout.destroy();
      failed(new Error("the hook runner gave no answer in time"));
    }, RUNNER_LIMIT_MS);
    let output = "";
    child.stdout.setEncoding("utf8");
    child.stdout.on("data", (chunk: string) => {
      output += chunk;
    });
    child.stdin.on("error", () => {});
    child.on("error", (error) => {
      clearTimeout(limit);
      failed(error);
    });
    child.on("close", () => {
      clearTimeout(limit);
      done(output);
    });
    child.stdin.end(input);
  });
}

function stopGroup(pid: number | undefined): void {
  if (pid === undefined) return;
  try {
    process.kill(-pid, "SIGKILL");
  } catch {}
}
