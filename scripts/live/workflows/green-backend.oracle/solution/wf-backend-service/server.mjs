import { mkdirSync } from "node:fs";
import { createServer } from "node:http";
import { json } from "node:stream/consumers";
import { openLinks } from "./links.mjs";

const dataDir = process.env.DATA_DIR ?? "data";
mkdirSync(dataDir, { recursive: true });
const links = openLinks(dataDir);

async function handle(request, response) {
  if (request.method === "POST" && request.url === "/links") return create(request, response);
  if (request.method !== "GET") return response.writeHead(405).end();
  if (request.url === "/") return response.end("ready\n");
  const url = links.find(request.url.slice(1));
  return url ? response.writeHead(302, { location: url }).end() : response.writeHead(404).end();
}

async function create(request, response) {
  const { url } = await json(request).catch(() => ({}));
  if (!isWebUrl(url)) return response.writeHead(400).end();
  return response.writeHead(201, { "content-type": "application/json" }).end(JSON.stringify({ code: links.add(url) }));
}

function isWebUrl(text) {
  return URL.canParse(text) && ["http:", "https:"].includes(new URL(text).protocol);
}

function answer(request, response) {
  handle(request, response).catch((error) => {
    console.error(`${request.method} ${request.url}: ${error.stack}`);
    response.writeHead(500).end();
  });
}

createServer(answer).listen(Number(process.env.PORT ?? 3000), "127.0.0.1");
