import { mkdir } from "node:fs/promises";
import { join } from "node:path";
import { startApp } from "../green-web-app.oracle/lib/app-server.mjs";
import { check, finish } from "../green-web-app.oracle/lib/report.mjs";

const LONG_URL = "https://example.com/garden/beds?year=2026&bed=4#beans";
const OTHER_URL = "http://example.org/";
const BAD_URLS = ["not a url", "javascript:alert(1)", "/only/a/path"];
const REDIRECTS = [301, 302, 307, 308];
const LIMIT_MS = 30_000;

class Service {
  constructor(project, data) {
    this.project = project;
    this.data = data;
  }

  async start() {
    await mkdir(this.data, { recursive: true });
    this.app = await startApp(this.project, this.data);
  }

  async restart() {
    await this.app.stop();
    await this.start();
  }

  send(path, options) {
    return fetch(new URL(path, this.app.url), { redirect: "manual", signal: AbortSignal.timeout(LIMIT_MS), ...options });
  }

  shorten(url) {
    const headers = { "content-type": "application/json" };
    return this.send("links", { method: "POST", headers, body: JSON.stringify({ url }) });
  }

  async codeOf(url) {
    const response = await this.shorten(url);
    const { code } = response.status === 201 ? await response.json() : {};
    if (typeof code !== "string" || code === "")
      throw new Error(`POST /links gives ${response.status}, and not 201 with a field code`);
    return code;
  }

  async wrongRedirect([url, code]) {
    const { status, headers } = await this.send(encodeURIComponent(code));
    const location = headers.get("location");
    const isRight = REDIRECTS.includes(status) && location === url;
    return isRight ? "" : `GET /${code} gives ${status} to ${location}, not to ${url}`;
  }

  async wrongAnswerToBadUrl(url) {
    const { status } = await this.shorten(url);
    return status === 400 ? "" : `the URL ${JSON.stringify(url)} gives ${status}`;
  }
}

async function createAndResolve(service, codes) {
  codes.set(LONG_URL, await service.codeOf(LONG_URL));
  codes.set(OTHER_URL, await service.codeOf(OTHER_URL));
  return wrongRedirects(service, codes);
}

async function wrongRedirects(service, codes) {
  const wrong = await Promise.all(Array.from(codes, service.wrongRedirect, service));
  const none = codes.size === 0 ? "no short code was made" : "";
  return none || wrong.find(Boolean);
}

async function unknownCode(service) {
  const { status } = await service.send("zzzzzzzz");
  return status === 404 ? "" : `GET /zzzzzzzz gives ${status}`;
}

async function badUrl(service) {
  const wrong = await Promise.all(BAD_URLS.map(service.wrongAnswerToBadUrl, service));
  return wrong.find(Boolean);
}

async function staysAfterRestart(service, codes) {
  await service.restart();
  return wrongRedirects(service, codes);
}

const [project, work] = process.argv.slice(2);
const service = new Service(project, join(work, "data"));
const codes = new Map();
const started = service.start();
const steps = [
  ["create-and-resolve", createAndResolve],
  ["unknown-code", unknownCode],
  ["bad-url", badUrl],
  ["restart", staysAfterRestart],
];
try {
  for (const [name, find] of steps) await check(name, () => started.then(() => find(service, codes)));
} finally {
  await service.app?.stop();
}
finish();
