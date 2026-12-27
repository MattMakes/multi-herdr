import { spawn, spawnSync } from "node:child_process";
import { existsSync } from "node:fs";
import { createServer } from "node:net";
import { join } from "node:path";
import { poll, stopChild } from "./chrome.mjs";

const CHECK_LIMIT_MS = 600_000;

function freePort() {
  const probe = createServer();
  return new Promise((resolve) => {
    probe.listen(0, "127.0.0.1", () => {
      const { port } = probe.address();
      probe.close(() => resolve(port));
    });
  });
}

function answers(url) {
  return fetch(url).then(
    (response) => response.ok,
    () => false,
  );
}

function killGroup(pid, signal) {
  try {
    process.kill(-pid, signal);
  } catch (error) {
    if (error.code !== "ESRCH") throw error;
  }
}

export async function startApp(project, dataDir) {
  if (!existsSync(join(project, "scripts/start.sh"))) throw new Error("no scripts/start.sh");
  const port = await freePort();
  const url = `http://127.0.0.1:${port}/`;
  const child = spawn("sh", ["scripts/start.sh"], {
    cwd: project,
    env: { ...process.env, PORT: String(port), DATA_DIR: dataDir },
    stdio: "ignore",
    detached: true,
  });
  const stop = async () => {
    await stopChild(child, () => killGroup(child.pid, "SIGTERM"));
    killGroup(child.pid, "SIGKILL");
  };
  const state = await poll(async () => (child.exitCode !== null ? "exited" : await answers(url)), 60_000);
  if (state !== true) {
    await stop();
    throw new Error(`scripts/start.sh does not answer on PORT (${state || "60 s"})`);
  }
  return { url, stop };
}

export function runCheckScript(project) {
  if (!existsSync(join(project, "scripts/check.sh"))) return "no scripts/check.sh";
  const { status, signal, stdout } = spawnSync("sh", ["scripts/check.sh"], {
    cwd: project,
    encoding: "utf8",
    timeout: CHECK_LIMIT_MS,
  });
  return status === 0 ? "" : `exit ${status ?? signal}: ${stdout.trim().split("\n").at(-1)}`;
}
