import { spawnSync } from "node:child_process";
import fs from "node:fs";
import util from "node:util";
import vm from "node:vm";
import { Worker } from "node:worker_threads";

const HOST = "ui-prop-tester:host";
const PENDING = Symbol("pending");
const FILLS_CELLS = ["extractLocal", "setCellValues"];
const CONSOLE_METHODS = ["debug", "error", "info", "log", "trace", "warn"];

const SLOTS = { running: 0, limit: 1, nameLength: 2 };

let realm = null;

async function serve() {
  process.on("unhandledRejection", () => {});
  send({ hello: process.versions.node });
  for (let line = readLine(); line !== null; line = readLine()) {
    const { op, limit, ...request } = JSON.parse(line);
    watch.begin(limit);
    const message = await answer(operations[op], request);
    if (watch.end()) {
      send(message);
    }
  }
  process.exit(0);
}

async function answer(operation, request) {
  try {
    return { done: (await operation(request)) ?? null };
  } catch (error) {
    return { failed: describe(error) };
  }
}

const operations = {
  async load({ core, driver, entry }) {
    realm = openRealm();
    await evaluate(moduleNamed(core));
    const driverModule = moduleNamed(driver);
    await evaluate(driverModule);
    const spec = labelled("cannot load the specification", () => moduleNamed(entry));
    await evaluate(spec).catch(relabel("the specification failed to load"));
    if (!vm.runInContext("typeof globalThis.__uiPropTesterEngine === 'object'", realm.context)) {
      throw new Failure("the ui-prop-tester core module did not start");
    }
    return callEngine("install", [spec.namespace, driverModule.namespace]);
  },

  call({ method, args }) {
    try {
      const result = callEngine(method, args);
      return FILLS_CELLS.includes(method) ? callEngine("exportedCells", []) : result;
    } catch (error) {
      const running = callEngine("activity", []);
      throw running === null ? error : new Failure(`${running} threw ${describe(error)}`);
    }
  },

  open() {
    realm = openRealm();
  },

  evaluate({ source, state }) {
    try {
      const program = `JSON.stringify((${source})(JSON.parse(${JSON.stringify(state)})) ?? null)`;
      return { value: run(program, "ui-prop-tester:extractor") ?? "null" };
    } catch (error) {
      return { message: headline(error), stack: frames(error).join("\n") };
    }
  },
};

class Failure extends Error {}

function relabel(label) {
  return (error) => {
    throw new Failure(`${label}: ${describe(error)}`);
  };
}

function labelled(label, work) {
  try {
    return work();
  } catch (error) {
    return relabel(label)(error);
  }
}

function openRealm() {
  watch.nowRunning(null);
  if (realm !== null) {
    realm.open = false;
  }
  const context = vm.createContext(Object.create(null));
  const opened = { context, open: true, modules: new Map(), imports: new Map() };
  const setUp = vm.runInContext(`(${prepareRealm})`, context, { filename: HOST });
  const askTool = (name, args) => (opened.open ? ask(name, args) : closedRealm());
  const print = (value) =>
    typeof value === "string" ? value : util.inspect(value, { customInspect: false });
  const write = (...values) => writeAll(2, `${values.map(print).join(" ")}\n`);
  opened.tool = setUp(askTool, write, watch.nowRunning, CONSOLE_METHODS);
  return opened;
}

const closedRealm = () => JSON.stringify({ kind: "Error", message: "this run has ended" });

function prepareRealm(askTool, write, nowRunning, consoleMethods) {
  const { parse, stringify } = JSON;
  const kinds = { Error, SyntaxError, TypeError };
  const tool = (name) => (...args) => {
    const reply = parse(askTool(name, stringify(args)));
    if (reply.kind !== undefined) {
      throw new kinds[reply.kind](reply.message);
    }
    return reply.value;
  };
  const hidden = (name, value) => Object.defineProperty(globalThis, name, { value, configurable: true });
  const U64_MAX = 2n ** 64n - 1n;
  let numbers = [];
  let used = 0;
  const forgetNumbers = () => {
    const spent = used;
    numbers = [];
    used = 0;
    return spent;
  };
  const nextNumber = () => {
    if (used === numbers.length) {
      numbers = tool("numbers")(forgetNumbers());
    }
    used += 1;
    return BigInt(numbers[used - 1]);
  };
  const below = (bound) => {
    if (!Number.isFinite(bound) || bound < 1) {
      return 0;
    }
    const wanted = BigInt(Math.trunc(bound));
    const size = wanted > U64_MAX ? U64_MAX : wanted;
    const zone = U64_MAX - (U64_MAX % size);
    let number = nextNumber();
    while (number >= zone) {
      number = nextNumber();
    }
    return Number(number % size);
  };
  hidden("__uiPropTesterNative", {
    below,
    unit: () => Number(nextNumber() >> 11n) / 2 ** 53,
    regex: (pattern) => tool("regex")(forgetNumbers(), pattern),
    text: (min, max) => tool("text")(forgetNumbers(), min, max),
    email: () => tool("email")(forgetNumbers()),
    checkRegex: tool("checkRegex"),
    nowRunning: (name) => void nowRunning(name),
  });
  const console = {};
  for (let index = 0; index < consoleMethods.length; index += 1) {
    console[consoleMethods[index]] = (...values) => void write(...values);
  }
  hidden("console", console);
  let nextCall = null;
  hidden("__uiPropTesterCall", () => nextCall());
  const prepareCall = (method, ...args) => {
    nextCall = () => globalThis.__uiPropTesterEngine[method](...args);
  };
  return { resolve: tool("resolve"), source: tool("source"), prepareCall, ownError: (message) => new Error(message) };
}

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
  try {
    return new vm.SourceTextModule(source, options);
  } catch (error) {
    throw new Failure(`${headline(error)}${syntaxErrorPosition(name, source)}`);
  }
}

function syntaxErrorPosition(name, source) {
  const { stderr } = spawnSync(process.execPath, ["--input-type=module", "-"], { input: source, timeout: 10000 });
  const report = /\[eval1\]:(\d+)\n.*\n( *)\^/.exec(String(stderr));
  return report === null ? "" : `\n    at ${name}:${report[1]}:${report[2].length + 1}`;
}

async function importLater(home, specifier, referrer) {
  const name = home.tool.resolve(specifier, referrer);
  try {
    if (!home.imports.has(name)) {
      home.imports.set(name, evaluateImported(moduleNamed(name)));
    }
    return await home.imports.get(name);
  } catch (error) {
    throw error instanceof Error ? home.tool.ownError(describe(error)) : error;
  }
}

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

async function evaluate(module) {
  const idle = new Promise((resolve) => setImmediate(resolve, PENDING));
  if ((await Promise.race([evaluateImported(module), idle])) === PENDING) {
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
  try {
    if (typeof error?.stack !== "string") {
      return JSON.stringify(error) ?? String(error);
    }
    return Error.prototype.toString.call(error);
  } catch {
    return "a value that cannot be printed";
  }
}

function causes(error) {
  const seen = new Set([error]);
  let text = "";
  for (let cause = error?.cause; cause !== undefined && !seen.has(cause); cause = cause?.cause) {
    seen.add(cause);
    text += ` (caused by ${headline(cause).split("\n")[0]})`;
  }
  return text;
}

function frames(error) {
  if (typeof error?.stack !== "string") {
    return [];
  }
  return error.stack.split("\n").filter((line) => /^ {4}at /.test(line) && !/ui-prop-tester:host|node:|\[eval/.test(line));
}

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

const chunk = Buffer.alloc(65536);
let received = [];

function readLine() {
  for (;;) {
    const size = readChunk();
    if (size === 0) {
      return null;
    }
    received.push(Buffer.from(chunk.subarray(0, size)));
    if (chunk[size - 1] === 10) {
      const line = Buffer.concat(received).toString("utf8");
      received = [];
      return line;
    }
  }
}

function readChunk() {
  try {
    return fs.readSync(0, chunk);
  } catch (error) {
    if (error.code === "EOF") {
      return 0;
    }
    throw error;
  }
}

function startWatch() {
  const shared = { control: new Int32Array(new SharedArrayBuffer(12)), name: Buffer.from(new SharedArrayBuffer(1024)) };
  const { control, name } = shared;
  let serial = 0;
  new Worker(`(${watchMainThread})(${Number(process.argv[1])})`, {
    eval: true,
    execArgv: [],
    workerData: { ...shared, slots: SLOTS },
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

function watchMainThread(tool) {
  const { workerData } = require("node:worker_threads");
  const { writeSync } = require("node:fs");
  const { control, slots } = workerData;
  const TICK = 100;
  let seen = 0;
  let waited = 0;
  const reportHang = () => {
    const name = Buffer.from(workerData.name.slice(0, control[slots.nameLength])).toString();
    writeSync(1, `${JSON.stringify({ hung: name || null })}\n`);
  };
  const checkRequest = () => {
    const running = Atomics.load(control, slots.running);
    waited = running > 0 && running === seen ? waited + TICK : 0;
    seen = running;
    if (waited >= control[slots.limit] && waited > 0 && Atomics.compareExchange(control, slots.running, running, -1) === running) {
      reportHang();
    }
  };
  const checkTool = () => {
    try {
      process.kill(tool, 0);
    } catch (error) {
      if (error.code === "ESRCH") {
        process.kill(process.pid, "SIGKILL");
      }
    }
  };
  setInterval(checkRequest, TICK);
  setInterval(checkTool, 1000);
}

const watch = startWatch();
await serve();
