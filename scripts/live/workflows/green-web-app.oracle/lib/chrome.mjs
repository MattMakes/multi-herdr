import { spawn } from "node:child_process";
import { existsSync } from "node:fs";
import { mkdtemp, readFile, rm } from "node:fs/promises";
import { join } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";

const CHROMES = [
  process.env.HORCH_BROWSER_CHROME,
  "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  "/usr/bin/google-chrome",
];
const FLAGS = [
  "--headless=new",
  "--remote-debugging-port=0",
  "--no-first-run",
  "--no-default-browser-check",
  "--disable-background-networking",
  "--disable-component-update",
  "--disable-sync",
  "--use-mock-keychain",
  "--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1",
];
const LIMIT_MS = 30_000;
const CONTROL_MS = 10_000;
const SPACE = { key: " ", code: "Space", windowsVirtualKeyCode: 32 };

export function chromePath() {
  return CHROMES.find((path) => path && existsSync(path));
}

export async function poll(read, limitMs = LIMIT_MS) {
  const end = Date.now() + limitMs;
  let value = await read();
  while (!value && Date.now() < end) {
    await sleep(100);
    value = await read();
  }
  return value;
}

function within(work, name) {
  const late = sleep(LIMIT_MS, undefined, { ref: false }).then(() => {
    throw new Error(`no answer to ${name} in ${LIMIT_MS} ms`);
  });
  return Promise.race([work, late]);
}

class Connection {
  constructor(socket) {
    this.socket = socket;
    this.nextId = 1;
    this.pending = new Map();
    this.waiting = [];
    socket.addEventListener("message", (event) => this.receive(JSON.parse(event.data)));
    socket.addEventListener("close", () => this.abandon());
  }

  static open(url) {
    const socket = new WebSocket(url);
    return new Promise((resolve, reject) => {
      socket.addEventListener("open", () => resolve(new Connection(socket)));
      socket.addEventListener("error", () => reject(new Error("Chrome refused the connection")));
    });
  }

  receive(message) {
    if (message.id) this.settle(message);
    else this.announce(message);
  }

  settle(message) {
    const { resolve, reject } = this.pending.get(message.id);
    this.pending.delete(message.id);
    if (message.error) reject(new Error(message.error.message));
    else resolve(message.result);
  }

  abandon() {
    this.pending.forEach(({ reject }) => reject(new Error("Chrome closed the connection")));
    this.pending.clear();
  }

  announce(message) {
    const matches = (one) => one.method === message.method && one.sessionId === message.sessionId;
    this.waiting.filter(matches).forEach((one) => one.resolve(message.params));
    this.waiting = this.waiting.filter((one) => !matches(one));
  }

  send(method, params = {}, sessionId = undefined) {
    const id = this.nextId++;
    this.socket.send(JSON.stringify({ id, method, params, sessionId }));
    const answer = new Promise((resolve, reject) => this.pending.set(id, { resolve, reject }));
    return within(answer, method);
  }

  event(method, sessionId) {
    const arrival = new Promise((resolve) => this.waiting.push({ method, sessionId, resolve }));
    return within(arrival, method);
  }
}

class Page {
  constructor(connection, sessionId) {
    this.connection = connection;
    this.sessionId = sessionId;
  }

  send(method, params) {
    return this.connection.send(method, params, this.sessionId);
  }

  async goto(url) {
    const loaded = this.connection.event("Page.loadEventFired", this.sessionId);
    const { errorText } = await this.send("Page.navigate", { url });
    if (errorText) {
      loaded.catch(() => {});
      throw new Error(`${url} gives ${errorText}`);
    }
    await loaded;
  }

  async resize(width, height) {
    await this.send("Emulation.setDeviceMetricsOverride", {
      width,
      height,
      deviceScaleFactor: 1,
      mobile: true,
    });
  }

  async evaluate(run, ...args) {
    const { result, exceptionDetails } = await this.send("Runtime.evaluate", {
      expression: `(${run})(...${JSON.stringify(args)})`,
      awaitPromise: true,
      returnByValue: true,
    });
    if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? "page error");
    return result.value;
  }

  async control(role, accessibleName) {
    const { root } = await this.send("DOM.getDocument", { depth: 0 });
    const { nodes } = await this.send("Accessibility.queryAXTree", {
      backendNodeId: root.backendNodeId,
      role,
      accessibleName,
    });
    return nodes.find((node) => !node.ignored);
  }

  controlNow(role, name) {
    return this.control(role, name).catch(() => undefined);
  }

  async focus(role, name) {
    const found = await poll(() => this.controlNow(role, name), CONTROL_MS);
    if (!found) throw new Error(`the page has no ${role} "${name}"`);
    await this.send("DOM.focus", { backendNodeId: found.backendDOMNodeId });
  }

  async press(role, name) {
    await this.focus(role, name);
    await this.send("Input.dispatchKeyEvent", { type: "keyDown", text: " ", ...SPACE });
    await this.send("Input.dispatchKeyEvent", { type: "keyUp", ...SPACE });
  }

  async type(name, text) {
    await this.focus("textbox", name);
    await this.send("Input.insertText", { text });
  }

  async screenshot(clip) {
    const { data } = await this.send("Page.captureScreenshot", {
      format: "png",
      clip: { ...clip, scale: 1 },
      captureBeyondViewport: true,
    });
    return data;
  }
}

class Browser {
  constructor(child, profile, connection) {
    this.child = child;
    this.profile = profile;
    this.connection = connection;
  }

  async newPage() {
    const { browserContextId } = await this.connection.send("Target.createBrowserContext");
    const { targetId } = await this.connection.send("Target.createTarget", {
      url: "about:blank",
      browserContextId,
    });
    const { sessionId } = await this.connection.send("Target.attachToTarget", {
      targetId,
      flatten: true,
    });
    const page = new Page(this.connection, sessionId);
    await page.send("Page.enable");
    await page.send("Accessibility.enable");
    await page.send("Emulation.setFocusEmulationEnabled", { enabled: true });
    return page;
  }

  async close() {
    this.connection.socket.close();
    await stopChild(this.child, () => this.child.kill("SIGKILL"));
    await rm(this.profile, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
  }
}

export async function stopChild(child, kill) {
  if (child.exitCode !== null || child.signalCode !== null) return;
  const gone = new Promise((resolve) => child.once("exit", resolve));
  kill();
  await gone;
}

async function endpointOf(profile, child) {
  const file = join(profile, "DevToolsActivePort");
  const ready = await poll(() => child.exitCode !== null || existsSync(file), 60_000);
  if (!ready || !existsSync(file)) throw new Error("Chrome did not start");
  const text = await poll(async () => {
    const [port, path] = (await readFile(file, "utf8")).split("\n");
    return path && `ws://127.0.0.1:${port}${path}`;
  });
  return text;
}

export async function launchChrome(work) {
  const profile = await mkdtemp(join(work, "chrome-"));
  const child = spawn(chromePath(), [...FLAGS, `--user-data-dir=${profile}`, "about:blank"], {
    stdio: "ignore",
  });
  try {
    return new Browser(child, profile, await Connection.open(await endpointOf(profile, child)));
  } catch (error) {
    child.kill("SIGKILL");
    throw error;
  }
}
