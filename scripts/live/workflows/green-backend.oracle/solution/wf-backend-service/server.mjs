import { mkdirSync } from "node:fs";
import { createServer } from "node:http";
import { json } from "node:stream/consumers";
import { openLinks } from "./links.mjs";

const dataDir = process.env.DATA_DIR ?? "data";
mkdirSync(dataDir, { recursive: true });
const links = openLinks(dataDir);

async function ready(_request, response) {
  response.end("ready\n");
}

async function follow(request, response) {
  const url = links.find(request.url.slice(1));
  const [status, headers] = url ? [302, { location: url }] : [404, {}];
  response.writeHead(status, headers).end();
}

async function refuse(_request, response) {
  response.writeHead(405).end();
}

function noBody() {
  return {};
}

function isWebUrl(text) {
  return URL.canParse(text) && ["http:", "https:"].includes(new URL(text).protocol);
}

async function create(request, response) {
  const { url } = await json(request).catch(noBody);
  const [status, body] = isWebUrl(url)
    ? [201, { code: links.add(url) }]
    : [400, { error: "url is not an absolute http or https URL" }];
  response.writeHead(status, { "content-type": "application/json" }).end(JSON.stringify(body));
}

const ROUTES = { "POST /links": create, "GET /": ready };

function routeOf({ method, url }) {
  return ROUTES[`${method} ${url}`] ?? (method === "GET" ? follow : refuse);
}

function reportFault(request, response, error) {
  console.error(`${request.method} ${request.url}: ${error.stack}`);
  response.writeHead(500).end();
}

function answer(request, response) {
  const onFault = reportFault.bind(null, request, response);
  routeOf(request)(request, response).catch(onFault);
}

createServer(answer).listen(Number(process.env.PORT ?? 3000), "127.0.0.1");
