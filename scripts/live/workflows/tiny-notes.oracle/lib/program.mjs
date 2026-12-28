import { spawn } from "node:child_process";
import { once } from "node:events";
import { mkdtemp } from "node:fs/promises";
import { request } from "node:http";
import { createServer } from "node:net";
import { join } from "node:path";
import { text } from "node:stream/consumers";
import { poll, stopChild } from "../../green-web-app.oracle/lib/chrome.mjs";

const START_LIMIT_MS = 60_000;
const REQUEST_LIMIT_MS = 30_000;
const NODE = [process.execPath, "server.mjs"];

export async function startProgram(folder, work, { command = NODE, env = {} } = {}) {
  const port = await freePort();
  const place = { PORT: String(port), DATA_FILE: await newDataFile(work) };
  const program = new Program(port, command, { cwd: folder, env: { ...process.env, ...env, ...place } });
  return program.whenReady();
}

export async function withProgram(use, ...start) {
  const program = await startProgram(...start);
  return use(program).finally(program.stop.bind(program));
}

class Program {
  constructor(port, command, options) {
    this.port = port;
    this.url = `http://127.0.0.1:${port}/`;
    this.command = command.join(" ");
    this.child = spawn(command[0], command.slice(1), { ...options, stdio: ["ignore", "ignore", "pipe"], detached: true });
    this.errors = text(this.child.stderr);
  }

  async whenReady() {
    const state = await poll(this.state.bind(this), START_LIMIT_MS);
    return state === "ready" ? this : this.giveUp();
  }

  async state() {
    const [{ value }] = await Promise.allSettled([this.send("GET", "/")]);
    return this.child.exitCode === null ? value && "ready" : "exited";
  }

  async giveUp() {
    await this.stop();
    const reason = (await this.errors).trim().split("\n").at(-1);
    throw new Error(`${this.command} does not answer on PORT: ${reason}`);
  }

  async send(method, path, { body, headers = {} } = {}) {
    const signal = AbortSignal.timeout(REQUEST_LIMIT_MS);
    const target = { host: "127.0.0.1", port: this.port, method, path, headers, agent: false, signal };
    const call = request(target).end(body && JSON.stringify(body));
    const [response] = await once(call, "response");
    return { status: response.statusCode, text: await text(response) };
  }

  async call(method, path, body) {
    const headers = body ? { "content-type": "application/json" } : {};
    const answer = await this.send(method, path, { body, headers });
    const [{ value = answer.text }] = await Promise.allSettled([new Response(answer.text).json()]);
    return { status: answer.status, body: value };
  }

  addNote(words) {
    return this.call("POST", "/api/notes", { text: words });
  }

  addNotes(texts) {
    return Array.fromAsync(texts, this.addNote, this);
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
    await stopChild(this.child, this.child.kill.bind(this.child, "SIGKILL"));
    await Promise.try(process.kill, -this.child.pid, "SIGKILL").catch(ignoreAbsent);
  }
}

function ignoreAbsent(error) { if (error.code !== "ESRCH") throw error; }

async function newDataFile(work) {
  const folder = await mkdtemp(join(work, "data-"));
  return join(folder, "notes.db");
}

async function freePort() {
  const probe = createServer().listen(0, "127.0.0.1");
  await once(probe, "listening");
  const { port } = probe.address();
  probe.close();
  await once(probe, "close");
  return port;
}
