import { spawn } from "node:child_process";
import { once } from "node:events";
import { existsSync } from "node:fs";
import { createServer } from "node:net";
import { join } from "node:path";
import { runBounded } from "./bounded.mjs";
import { poll, stopChild } from "./chrome.mjs";

const CHECK_LIMIT_S = 600;
const REQUEST_LIMIT_MS = 30_000;

async function freePort() {
  const probe = createServer().listen(0, "127.0.0.1");
  await once(probe, "listening");
  const { port } = probe.address();
  probe.close();
  await once(probe, "close");
  return port;
}

async function answers(url) {
  const [{ value }] = await Promise.allSettled([fetch(url, { signal: AbortSignal.timeout(REQUEST_LIMIT_MS) })]);
  return value?.ok;
}

function ignoreAbsent(error) { if (error.code !== "ESRCH") throw error; }

function killGroup(pid, signal) {
  return Promise.try(process.kill, -pid, signal).catch(ignoreAbsent);
}

function requireStartScript(project) { if (!existsSync(join(project, "scripts/start.sh"))) throw new Error("no scripts/start.sh"); }

class RunningApp {
  constructor(project, dataDir, port) {
    this.url = `http://127.0.0.1:${port}/`;
    this.child = spawn("sh", ["scripts/start.sh"], {
      cwd: project,
      env: { ...process.env, PORT: String(port), DATA_DIR: dataDir },
      stdio: "ignore",
      detached: true,
    });
  }

  async state() {
    return this.child.exitCode === null ? answers(this.url) : "exited";
  }

  async stop() {
    await stopChild(this.child, killGroup.bind(undefined, this.child.pid, "SIGTERM"));
    await killGroup(this.child.pid, "SIGKILL");
  }
}

export async function startApp(project, dataDir) {
  requireStartScript(project);
  const app = new RunningApp(project, dataDir, await freePort());
  const state = await poll(app.state.bind(app), 60_000);
  if (state === true) return app;
  await app.stop();
  throw new Error(`scripts/start.sh does not answer on PORT (${state || "60 s"})`);
}

function faultOfRun({ status, stdout }) {
  return status === 0 ? "" : `exit ${status}: ${stdout.trim().split("\n").at(-1)}`;
}

export function runCheckScript(project) {
  const hasScript = existsSync(join(project, "scripts/check.sh"));
  const command = ["sh", "scripts/check.sh"];
  return hasScript ? faultOfRun(runBounded(CHECK_LIMIT_S, command, { cwd: project })) : "no scripts/check.sh";
}
