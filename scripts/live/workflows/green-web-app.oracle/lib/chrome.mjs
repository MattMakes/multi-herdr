import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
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
const STOP_MS = 10_000;
const CONTROL_MS = 10_000;
const SPACE = { key: " ", code: "Space", windowsVirtualKeyCode: 32 };

export function chromePath() {
  return CHROMES.filter(Boolean).find(existsSync);
}

export async function poll(read, limitMs = LIMIT_MS, done = Boolean) {
  const end = Date.now() + limitMs;
  let value = await read();
  while (!done(value) && Date.now() < end) {
    await sleep(100);
    value = await read();
  }
  return value;
}

export function isEmpty(text) {
  return text === "";
}

function within(work, name) {
  const late = sleep(LIMIT_MS, undefined, { ref: false }).then(() => {
    throw new Error(`no answer to ${name} in ${LIMIT_MS} ms`);
  });
  return Promise.race([work, late]);
}

function ignoreLate() {}

function rejectClosed(waiter) {
  waiter.reject(new Error("Chrome closed the connection"));
}

class Connection {
  constructor(socket) {
    this.socket = socket;
    this.nextId = 1;
    this.pending = new Map();
    socket.addEventListener("message", (event) => this.receive(JSON.parse(event.data)));
    socket.addEventListener("close", () => this.abandon());
  }

  static async open(url) {
    const socket = new WebSocket(url);
    await within(Promise.race([once(socket, "open"), once(socket, "error")]), "the connection");
    if (socket.readyState !== WebSocket.OPEN) throw new Error("Chrome refused the connection");
    return new Connection(socket);
  }

  receive(message) {
    const key = message.id ?? `${message.method} ${message.sessionId}`;
    this.pending.get(key)?.resolve(message);
    this.pending.delete(key);
  }

  abandon() {
    this.pending.forEach(rejectClosed);
    this.pending.clear();
  }

  arrival(key, name) {
    const waiter = Promise.withResolvers();
    this.pending.set(key, waiter);
    return within(waiter.promise, name);
  }

  async send(method, params = {}, sessionId = undefined) {
    const id = this.nextId++;
    const answer = this.arrival(id, method);
    this.socket.send(JSON.stringify({ id, method, params, sessionId }));
    const { error, result } = await answer;
    if (error) throw new Error(error.message);
    return result;
  }

  event(method, sessionId) {
    return this.arrival(`${method} ${sessionId}`, method);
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
    loaded.catch(ignoreLate);
    const { errorText } = await this.send("Page.navigate", { url });
    if (errorText) throw new Error(`${url} gives ${errorText}`);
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

  async controlNow(role, name) {
    const [{ value }] = await Promise.allSettled([this.control(role, name)]);
    return value;
  }

  async faultOfFocus(role, name) {
    const found = await this.controlNow(role, name);
    if (!found) return `the page has no ${role} "${name}"`;
    const focused = this.send("DOM.focus", { backendNodeId: found.backendDOMNodeId });
    const [{ reason }] = await Promise.allSettled([focused]);
    return reason ? `the ${role} "${name}" takes no focus: ${reason.message}` : "";
  }

  async focus(role, name) {
    const read = this.faultOfFocus.bind(this, role, name);
    const fault = await poll(read, CONTROL_MS, isEmpty);
    assert.equal(fault, "", fault);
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
  constructor(child, profile) {
    this.child = child;
    this.profile = profile;
  }

  async connect() {
    await once(this.child, "spawn");
    this.connection = await Connection.open(await endpointOf(this.profile, this.child));
  }

  async abort(error) {
    await this.close();
    throw error;
  }

  async openTab() {
    const { browserContextId } = await this.connection.send("Target.createBrowserContext");
    const { targetId } = await this.connection.send("Target.createTarget", {
      url: "about:blank",
      browserContextId,
    });
    const { sessionId } = await this.connection.send("Target.attachToTarget", {
      targetId,
      flatten: true,
    });
    return sessionId;
  }

  async newPage() {
    const page = new Page(this.connection, await this.openTab());
    await page.send("Page.enable");
    await page.send("Accessibility.enable");
    await page.send("Emulation.setFocusEmulationEnabled", { enabled: true });
    return page;
  }

  async close() {
    this.connection?.socket.close();
    await stopChild(this.child, this.child.kill.bind(this.child, "SIGKILL"));
    await rm(this.profile, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
  }
}

export async function stopChild(child, kill) {
  const isAbsent = child.pid === undefined || child.exitCode !== null || child.signalCode !== null;
  if (isAbsent) return;
  const gone = once(child, "exit");
  const late = setTimeout(child.kill.bind(child, "SIGKILL"), STOP_MS);
  await kill();
  await gone;
  clearTimeout(late);
}

async function endpointNow(file, child) {
  if (child.exitCode !== null) throw new Error("Chrome did not start");
  const [{ value = "" }] = await Promise.allSettled([readFile(file, "utf8")]);
  const [port, path] = value.split("\n");
  return path ? `ws://127.0.0.1:${port}${path}` : "";
}

async function endpointOf(profile, child) {
  const file = join(profile, "DevToolsActivePort");
  const endpoint = await poll(endpointNow.bind(undefined, file, child), 60_000);
  if (!endpoint) throw new Error("Chrome gave no port in 60 s");
  return endpoint;
}

export async function launchChrome(work) {
  const profile = await mkdtemp(join(work, "chrome-"));
  const child = spawn(chromePath(), [...FLAGS, `--user-data-dir=${profile}`, "about:blank"], {
    stdio: "ignore",
  });
  const browser = new Browser(child, profile);
  await browser.connect().catch(browser.abort.bind(browser));
  return browser;
}
