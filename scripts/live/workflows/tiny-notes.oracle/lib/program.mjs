import { spawn } from "node:child_process";
import { once } from "node:events";
import { mkdtemp } from "node:fs/promises";
import { request } from "node:http";
import { createServer } from "node:net";
import { join } from "node:path";
import { text } from "node:stream/consumers";
import { poll, stopChild } from "../../green-web-app.oracle/lib/chrome.mjs";

const START_LIMIT_MS = 60_000;
const NODE = [process.execPath, "server.mjs"];

export async function startProgram(folder, work, { command = NODE, env = {} } = {}) {
  const port = await freePort();
  const data = await mkdtemp(join(work, "data-"));
  const child = spawn(command[0], command.slice(1), {
    cwd: folder,
    env: { ...process.env, PORT: String(port), DATA_FILE: join(data, "notes.db"), ...env },
    stdio: ["ignore", "ignore", "pipe"],
    detached: true,
  });
  const program = new Program(child, port);
  await program.waitUntilReady(command);
  return program;
}

export async function withProgram(use, ...start) {
  const program = await startProgram(...start);
  try {
    return await use(program);
  } finally {
    await program.stop();
  }
}

class Program {
  constructor(child, port) {
    this.child = child;
    this.port = port;
    this.url = `http://127.0.0.1:${port}/`;
    this.errors = "";
    child.stderr.setEncoding("utf8").on("data", (part) => (this.errors += part));
  }

  async waitUntilReady(command) {
    if ((await poll(() => this.state(), START_LIMIT_MS)) === "ready") return;
    await this.stop();
    const reason = this.errors.trim().split("\n").at(-1);
    throw new Error(`${command.join(" ")} does not answer on PORT: ${reason}`);
  }

  async state() {
    if (this.child.exitCode !== null) return "exited";
    const answer = await this.send("GET", "/").catch(() => undefined);
    return answer && "ready";
  }

  send(method, path, { body, headers = {} } = {}) {
    const { promise, resolve, reject } = Promise.withResolvers();
    const options = { host: "127.0.0.1", port: this.port, method, path, headers, agent: false };
    request(options, async (response) => resolve({ status: response.statusCode, text: await text(response) }))
      .on("error", reject)
      .end(body && JSON.stringify(body));
    return promise;
  }

  async call(method, path, body) {
    const headers = body ? { "content-type": "application/json" } : {};
    const answer = await this.send(method, path, { body, headers });
    return { status: answer.status, body: parsed(answer.text) };
  }

  async add(...texts) {
    for (const words of texts) await this.call("POST", "/api/notes", { text: words });
  }

  async notes(filter = "") {
    const { body } = await this.call("GET", `/api/notes${filter}`);
    return body.notes;
  }

  async count() {
    const { body } = await this.call("GET", "/api/count");
    return body.count;
  }

  async stop() {
    await stopChild(this.child, () => this.child.kill("SIGKILL"));
    this.stopGroup();
  }

  stopGroup() {
    try {
      process.kill(-this.child.pid, "SIGKILL");
    } catch (error) {
      if (error.code !== "ESRCH") throw error;
    }
  }
}

function parsed(source) {
  try {
    return JSON.parse(source);
  } catch {
    return source;
  }
}

async function freePort() {
  const probe = createServer().listen(0, "127.0.0.1");
  await once(probe, "listening");
  const { port } = probe.address();
  probe.close();
  await once(probe, "close");
  return port;
}
