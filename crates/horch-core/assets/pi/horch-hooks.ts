import { spawn } from "node:child_process";
import { homedir } from "node:os";
import { resolve } from "node:path";
import { text } from "node:stream/consumers";

const RUNNER_LIMIT_MS = 15_000;

type Entry = { type: "custom_message"; customType: string; content: string; display: boolean };
type Answer = { block?: boolean; reason?: string; continue?: boolean; entries?: Entry[] };
type Hook = (pi: any, command: string, event: any, ctx: any) => Promise<unknown>;

export default function horchHooks(pi: any): void {
  const { pre_tool, post_tool, turn_end } = JSON.parse(process.env.HORCH_PI_HOOKS ?? "{}");
  const stops = new StopGate();
  const hooks: [string, string | undefined, Hook][] = [
    ["tool_call", pre_tool, beforeTool],
    ["tool_result", post_tool, afterTool],
    ["input", turn_end, stops.startPrompt.bind(stops)],
    ["agent_before_settle", turn_end, stops.beforeSettle.bind(stops)],
  ];
  const declared = hooks.filter(([, command]) => command);
  declared.forEach(([name, command, hook]) => pi.on(name, failOpen.bind(null, hook, pi, command!)));
}

function failOpen(hook: Hook, pi: any, command: string, event: any, ctx: any): Promise<unknown> {
  return hook(pi, command, event, ctx).catch(ignore);
}

function ignore(): void {}

async function beforeTool(pi: any, command: string, event: any, ctx: any): Promise<unknown> {
  const answer = await ask(command, toolInput(event, ctx));
  if (answer.block) return { block: true, reason: answer.reason };
  tell(pi, answer);
  return undefined;
}

async function afterTool(pi: any, command: string, event: any, ctx: any): Promise<void> {
  tell(pi, await ask(command, toolInput(event, ctx)));
}

class StopGate {
  stopHookActive = false;

  async startPrompt(): Promise<void> {
    this.stopHookActive = false;
  }

  async beforeSettle(_pi: any, command: string, event: any): Promise<unknown> {
    const { stopHookActive } = this;
    const answer = await ask(command, { stopHookActive });
    const refused = answer.continue === true && !stopHookActive;
    this.stopHookActive ||= refused;
    const entries = [...event.entries, ...(answer.entries ?? [])];
    return { entries, continue: event.continue || refused };
  }
}

function toolInput(event: any, ctx: any): object {
  const { command, path } = event.input ?? {};
  return { toolName: event.toolName, input: { command, path: absolute(path, ctx.cwd) } };
}

function absolute(path: unknown, cwd: string): string | undefined {
  const home = homedir();
  const isPath = typeof path === "string";
  return isPath ? resolve(cwd, path.replace(/^~(?=\/|$)/, home)) : undefined;
}

function tell(pi: any, answer: Answer): void {
  const entries = answer.entries ?? [];
  const send = ({ customType, content, display }: Entry) =>
    pi.sendMessage({ customType, content, display }, { deliverAs: "steer" });
  entries.forEach(send);
}

async function ask(command: string, input: object): Promise<Answer> {
  const answer = await run(command, JSON.stringify(input));
  return JSON.parse(answer.trim() || "{}");
}

async function run(command: string, input: string): Promise<string> {
  const child = spawn("/bin/sh", ["-c", command], { detached: true, stdio: ["pipe", "pipe", "ignore"] });
  const limit = setTimeout(stop, RUNNER_LIMIT_MS, child);
  child.on("error", ignore);
  child.stdin.on("error", ignore);
  child.stdin.end(input);
  const output = text(child.stdout);
  return output.finally(() => clearTimeout(limit));
}

function stop(child: any): void {
  const group = -child.pid;
  child.stdout.destroy();
  try {
    process.kill(group, "SIGKILL");
  } catch {}
}
