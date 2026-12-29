import { spawnSync } from "node:child_process";
import fs from "node:fs";
import { setImmediate as whenIdle } from "node:timers/promises";
import util from "node:util";
import vm from "node:vm";
import { Worker } from "node:worker_threads";

const HOST = "ui-prop-tester:host";
const PENDING = Symbol("pending");
const FILLS_CELLS = ["extractLocal", "setCellValues"];
const RUN_HAS_ENDED = JSON.stringify({ kind: "Error", message: "this run has ended" });
const HOST_FRAME = /ui-prop-tester:host|node:|\[eval/;
const TICK = 100;

const SLOTS = { running: 0, limit: 1, nameLength: 2 };

let realm = null;

async function serve() {
  process.on("unhandledRejection", () => {});
  send({ hello: process.versions.node });
  let line = readLine();
  while (line !== null) {
    await serveRequest(JSON.parse(line));
    line = readLine();
  }
  process.exit(0);
}

async function serveRequest({ op, limit, ...request }) {
  watch.begin(limit);
  const message = await Promise.resolve(request).then(operations[op]).then(done, failed);
  if (watch.end()) {
    send(message);
  }
}

const done = (value) => ({ done: value ?? null });

const failed = (error) => ({ failed: describe(error) });

const operations = { load, call, open, evaluate };

async function load({ core, driver, entry }) {
  open();
  await finishLoading(moduleNamed(core));
  const driverModule = moduleNamed(driver);
  await finishLoading(driverModule);
  const spec = await Promise.resolve(entry).then(moduleNamed).catch(failWith.bind(null, "cannot load the specification"));
  await finishLoading(spec).catch(failWith.bind(null, "the specification failed to load"));
  if (!vm.runInContext("typeof globalThis.__uiPropTesterEngine === 'object'", realm.context)) {
    throw new Failure("the ui-prop-tester core module did not start");
  }
  return callEngine("install", [spec.namespace, driverModule.namespace]);
}

function call(request) {
  return Promise.resolve(request).then(callAndReadCells).catch(blameActivity);
}

function callAndReadCells({ method, args }) {
  const result = callEngine(method, args);
  return FILLS_CELLS.includes(method) ? callEngine("exportedCells", []) : result;
}

function blameActivity(error) {
  const running = callEngine("activity", []);
  throw running === null ? error : new Failure(`${running} threw ${describe(error)}`);
}

function open() {
  if (realm !== null) {
    realm.open = false;
  }
  realm = openRealm();
}

function evaluate(request) {
  return Promise.resolve(request).then(evaluateExtractor).catch(thrownByExtractor);
}

function evaluateExtractor({ source, state }) {
  const program = `JSON.stringify((${source})(JSON.parse(${JSON.stringify(state)})) ?? null)`;
  return { value: run(program, "ui-prop-tester:extractor") ?? "null" };
}

const thrownByExtractor = (error) => ({ message: headline(error), stack: frames(error).join("\n") });

class Failure extends Error {}

function failWith(label, error) {
  throw new Failure(`${label}: ${describe(error)}`);
}

function openRealm() {
  watch.nowRunning(null);
  const context = vm.createContext(Object.create(null));
  const opened = { context, open: true, modules: new Map(), imports: new Map() };
  const prepare = vm.runInContext(REALM_SOURCE, context, { filename: HOST });
  const askTool = (name, args) => (opened.open ? ask(name, args) : RUN_HAS_ENDED);
  opened.tool = prepare({ askTool, printLine, nowRunning: watch.nowRunning });
  return opened;
}

function printLine(...values) {
  writeAll(2, `${values.map(printable).join(" ")}\n`);
}

const printable = (value) =>
  typeof value === "string" ? value : util.inspect(value, { customInspect: false });

class Tool {
  constructor(askTool) {
    this.askTool = askTool;
  }

  ask(name, ...args) {
    const reply = JSON.parse(this.askTool(name, JSON.stringify(args)));
    if (reply.kind !== undefined) {
      throw new { Error, SyntaxError, TypeError }[reply.kind](reply.message);
    }
    return reply.value;
  }
}

class SeededNumbers {
  constructor(tool) {
    this.tool = tool;
    this.ahead = [];
    this.used = 0;
  }

  forget() {
    const spent = this.used;
    this.ahead = [];
    this.used = 0;
    return spent;
  }

  next() {
    if (this.used === this.ahead.length) {
      this.ahead = this.tool.ask("numbers", this.forget());
    }
    this.used += 1;
    return BigInt(this.ahead[this.used - 1]);
  }

  below(bound) {
    const isUsable = Number.isFinite(bound) && bound >= 1;
    return isUsable ? this.belowInteger(BigInt(Math.trunc(bound))) : 0;
  }

  belowInteger(wanted) {
    const most = 2n ** 64n - 1n;
    const size = wanted > most ? most : wanted;
    const zone = most - (most % size);
    let number = this.next();
    while (number >= zone) {
      number = this.next();
    }
    return Number(number % size);
  }

  unit() {
    return Number(this.next() >> 11n) / 2 ** 53;
  }

  sample(kind, ...args) {
    return this.tool.ask(kind, this.forget(), ...args);
  }
}

function hide(name, value) {
  Object.defineProperty(globalThis, name, { value, configurable: true });
}

function relay(outer, ...values) {
  outer(...values);
}

function nativeCalls(tool, nowRunning) {
  const numbers = new SeededNumbers(tool);
  return {
    below: numbers.below.bind(numbers),
    unit: numbers.unit.bind(numbers),
    regex: numbers.sample.bind(numbers, "regex"),
    text: numbers.sample.bind(numbers, "text"),
    email: numbers.sample.bind(numbers, "email"),
    checkRegex: tool.ask.bind(tool, "checkRegex"),
    nowRunning,
  };
}

class EngineCall {
  prepare(method, ...args) {
    this.method = method;
    this.args = args;
  }

  run() {
    return globalThis.__uiPropTesterEngine[this.method](...this.args);
  }
}

function prepareRealm({ askTool, printLine, nowRunning }) {
  const tool = new Tool(askTool);
  const engineCall = new EngineCall();
  const print = relay.bind(null, printLine);
  hide("__uiPropTesterNative", nativeCalls(tool, relay.bind(null, nowRunning)));
  hide("console", { debug: print, error: print, info: print, log: print, trace: print, warn: print });
  hide("__uiPropTesterCall", engineCall.run.bind(engineCall));
  return hostCalls(tool, engineCall);
}

function hostCalls(tool, engineCall) {
  return {
    resolve: tool.ask.bind(tool, "resolve"),
    source: tool.ask.bind(tool, "source"),
    prepareCall: engineCall.prepare.bind(engineCall),
    ownError: Reflect.construct.bind(null, Error),
  };
}

const REALM_PARTS = [Tool, SeededNumbers, EngineCall, relay, hide, nativeCalls, hostCalls, prepareRealm];
const REALM_SOURCE = `(() => {${REALM_PARTS.join("\n")}\nreturn prepareRealm;})()`;

function moduleNamed(name) {
  const home = realm;
  const known = home.modules.get(name);
  if (known !== undefined) {
    return known;
  }
  const module = parseModule(name, home.tool.source(name), {
    context: home.context,
    identifier: name,
    importModuleDynamically: (specifier) => importLater(home, specifier, name),
  });
  home.modules.set(name, module);
  return module;
}

function parseModule(name, source, options) {
  let module = null;
  try {
    module = new vm.SourceTextModule(source, options);
  } catch (error) {
    throw new Failure(`${headline(error)}${syntaxErrorPosition(name, source)}`);
  }
  return module;
}

function syntaxErrorPosition(name, source) {
  const { stderr } = spawnSync(process.execPath, ["--input-type=module", "-"], { input: source, timeout: 10000 });
  const report = /\[eval1\]:(\d+)\n.*\n( *)\^/.exec(String(stderr));
  return report === null ? "" : `\n    at ${name}:${report[1]}:${report[2].length + 1}`;
}

function importLater(home, specifier, referrer) {
  const name = home.tool.resolve(specifier, referrer);
  const imported = home.imports.get(name) ?? Promise.resolve(name).then(moduleNamed).then(evaluateImported);
  home.imports.set(name, imported);
  return imported.catch((error) => Promise.reject(ownErrorOf(home, error)));
}

const ownErrorOf = (home, error) =>
  error instanceof Error ? home.tool.ownError([describe(error)]) : error;

async function evaluateImported(module) {
  if (module.status === "unlinked") {
    await module.link(linked);
  }
  if (module.status === "linked") {
    await module.evaluate();
  }
  return module;
}

const linked = (specifier, referrer) => moduleNamed(realm.tool.resolve(specifier, referrer.identifier));

async function finishLoading(module) {
  const outcome = await Promise.race([evaluateImported(module), whenIdle(PENDING)]);
  if (outcome === PENDING) {
    throw new Error("a module did not finish loading");
  }
}

function callEngine(method, args) {
  realm.tool.prepareCall(method, ...args);
  return run("__uiPropTesterCall()", HOST);
}

function run(source, filename) {
  return vm.runInContext(source, realm.context, { filename });
}

function describe(error) {
  if (error instanceof Failure) {
    return error.message;
  }
  return [headline(error) + causes(error), ...frames(error)].join("\n");
}

function headline(error) {
  let text = "a value that cannot be printed";
  try {
    text = hasStack(error) ? Error.prototype.toString.call(error) : (JSON.stringify(error) ?? String(error));
  } catch {}
  return text;
}

const hasStack = (error) => typeof error?.stack === "string";

function causes(error) {
  const seen = new Set([error]);
  let text = "";
  for (let cause = error?.cause; cause !== undefined && !seen.has(cause); cause = cause?.cause) {
    seen.add(cause);
    text += ` (caused by ${headline(cause).split("\n")[0]})`;
  }
  return text;
}

const frames = (error) => (hasStack(error) ? error.stack.split("\n").filter(isSpecFrame) : []);

const isSpecFrame = (line) => line.startsWith("    at ") && !HOST_FRAME.test(line);

function ask(name, args) {
  send({ ask: { name, args: JSON.parse(args) } });
  return readLine() ?? process.exit(0);
}

function send(message) {
  writeAll(1, `${JSON.stringify(message)}\n`);
}

function writeAll(descriptor, text) {
  const bytes = Buffer.from(text);
  for (let start = 0; start < bytes.length; ) {
    start += fs.writeSync(descriptor, bytes, start);
  }
}

const NEWLINE = 10;
const chunk = Buffer.alloc(65536);

function readLine() {
  const received = [];
  let size = readChunk();
  while (size > 0 && chunk[size - 1] !== NEWLINE) {
    received.push(Buffer.from(chunk.subarray(0, size)));
    size = readChunk();
  }
  received.push(chunk.subarray(0, size));
  return size === 0 ? null : Buffer.concat(received).toString("utf8");
}

function readChunk() {
  let size = 0;
  try {
    size = fs.readSync(0, chunk);
  } catch (error) {
    size = sizeAtEnd(error);
  }
  return size;
}

function sizeAtEnd(error) {
  const isEnd = error.code === "EOF";
  if (!isEnd) {
    throw error;
  }
  return 0;
}

function startWatch() {
  const control = new Int32Array(new SharedArrayBuffer(12));
  const name = Buffer.from(new SharedArrayBuffer(1024));
  let serial = 0;
  new Worker(WATCH_SOURCE, {
    eval: true,
    execArgv: [],
    workerData: { control, name, slots: SLOTS, tick: TICK, tool: Number(process.argv[1]) },
  }).unref();
  return {
    begin(limit) {
      serial += 1;
      control[SLOTS.limit] = limit;
      Atomics.store(control, SLOTS.running, serial);
    },
    end: () => Atomics.compareExchange(control, SLOTS.running, serial, 0) === serial,
    nowRunning(text) {
      control[SLOTS.nameLength] = text === null ? 0 : name.write(text);
    },
  };
}

class RequestWatch {
  constructor({ control, name, slots, tick }) {
    Object.assign(this, { control, name, slots, tick, seen: 0, waited: 0 });
  }

  check() {
    const running = Atomics.load(this.control, this.slots.running);
    this.waited = running > 0 && running === this.seen ? this.waited + this.tick : 0;
    this.seen = running;
    if (this.waited > 0 && this.waited >= this.control[this.slots.limit] && this.stop(running)) {
      this.report();
    }
  }

  stop(running) {
    return Atomics.compareExchange(this.control, this.slots.running, running, -1) === running;
  }

  report() {
    const name = Buffer.from(this.name.slice(0, this.control[this.slots.nameLength])).toString();
    require("node:fs").writeSync(1, `${JSON.stringify({ hung: name || null })}\n`);
  }
}

function endWithoutTool(tool) {
  let failure = null;
  try {
    process.kill(tool, 0);
  } catch (error) {
    failure = error.code;
  }
  const toolIsGone = failure === "ESRCH";
  return toolIsGone && process.kill(process.pid, "SIGKILL");
}

function watchMainThread({ workerData }) {
  const requests = new RequestWatch(workerData);
  setInterval(requests.check.bind(requests), workerData.tick);
  setInterval(endWithoutTool, 1000, workerData.tool);
}

const WATCH_PARTS = [RequestWatch, endWithoutTool, watchMainThread];
const WATCH_SOURCE = `${WATCH_PARTS.join("\n")}\nwatchMainThread(require("node:worker_threads"));`;

const watch = startWatch();
await serve();
