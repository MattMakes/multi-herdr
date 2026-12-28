import { once } from "node:events";
import { existsSync, readFileSync, statSync } from "node:fs";
import { createServer } from "node:http";
import { extname, join, normalize } from "node:path";
import { launchChrome } from "../../green-web-app.oracle/lib/chrome.mjs";

const TYPES = {
  ".html": "text/html",
  ".css": "text/css",
  ".js": "text/javascript",
  ".mjs": "text/javascript",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".jpg": "image/jpeg",
  ".jpeg": "image/jpeg",
  ".webp": "image/webp",
  ".avif": "image/avif",
  ".gif": "image/gif",
  ".woff2": "font/woff2",
};
const FACTS = new URL("../../green-website/docs/facts.md", import.meta.url);

export function trueClaims() {
  const [, claims] = readFileSync(FACTS, "utf8").split("## True claims");
  return claims.match(/(?<=^- ).+$/gm);
}

export function plainText(value) {
  return value.replace(/\s+/g, " ").trim().toLowerCase();
}

function isAbsentFrom(shown, claim) {
  return !shown.includes(plainText(claim));
}

export function absentClaims(text) {
  const absent = trueClaims().filter(isAbsentFrom.bind(undefined, plainText(text)));
  return absent.length ? `the page does not say: ${absent.join("; ")}` : "";
}

function pathOf(url) {
  let path = "/no-such-address";
  try {
    path = normalize(decodeURIComponent(new URL(url, "http://site").pathname));
  } catch {}
  return path;
}

function fileOf(root, url) {
  const path = pathOf(url);
  const file = join(root, path);
  return existsSync(file) && statSync(file).isDirectory() ? join(file, "index.html") : file;
}

function bodyText() {
  return document.body.innerText;
}

export class Site {
  constructor(project, work) {
    this.root = join(project, "site");
    this.work = work;
    this.sent = [];
  }

  serve(request, response) {
    const file = fileOf(this.root, request.url);
    if (!existsSync(file)) return response.writeHead(404).end();
    const body = readFileSync(file);
    const type = TYPES[extname(file).toLowerCase()] ?? "application/octet-stream";
    this.sent.push({ url: request.url, type, bytes: body.length });
    return response.writeHead(200, { "content-type": type }).end(body);
  }

  async open() {
    if (!existsSync(join(this.root, "index.html"))) throw new Error("no site/index.html");
    this.server = createServer(this.serve.bind(this)).listen(0, "127.0.0.1");
    await once(this.server, "listening");
    this.url = `http://127.0.0.1:${this.server.address().port}/`;
    this.browser = await launchChrome(this.work);
    this.page = await this.browser.newPage();
    await this.show(1280);
  }

  async show(width) {
    await this.page.resize(width, 900);
    await this.page.goto(this.url);
  }

  file(name) {
    const path = join(this.root, name);
    return existsSync(path) ? readFileSync(path, "utf8") : "";
  }

  text() {
    return this.page.evaluate(bodyText);
  }

  async close() {
    await this.browser?.close();
    this.server?.closeAllConnections();
    this.server?.close();
  }
}
