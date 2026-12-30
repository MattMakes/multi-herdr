import { mkdirSync, readFileSync } from "node:fs";
import { createServer } from "node:http";
import { join } from "node:path";
import { json } from "node:stream/consumers";
import { DatabaseSync } from "node:sqlite";

const dataDir = process.env.DATA_DIR ?? "data";
mkdirSync(dataDir, { recursive: true });
const db = new DatabaseSync(join(dataDir, "list.sqlite"));
db.exec("CREATE TABLE IF NOT EXISTS items (id INTEGER PRIMARY KEY, name TEXT NOT NULL, done INTEGER NOT NULL DEFAULT 0)");
const page = readFileSync(new URL("public/index.html", import.meta.url));

const routes = {
  GET: () => db.prepare("SELECT id, name, done FROM items ORDER BY id").all(),
  POST: (id, body) => db.prepare("INSERT INTO items (name) VALUES (?)").run(body.name.trim()),
  PATCH: (id, body) => db.prepare("UPDATE items SET done = ? WHERE id = ?").run(Number(body.done), id),
  DELETE: (id) => db.prepare("DELETE FROM items WHERE id = ?").run(id),
};

async function handle(request, response) {
  const [, folder, id] = request.url.split("/");
  if (folder !== "items") return response.setHeader("content-type", "text/html").end(page);
  const body = ["POST", "PATCH"].includes(request.method) ? await json(request) : {};
  const result = routes[request.method](id ?? null, body);
  return response.setHeader("content-type", "application/json").end(JSON.stringify(result));
}

function refuse(response) {
  response.writeHead(400).end();
}

function answer(request, response) {
  handle(request, response).catch(refuse.bind(undefined, response));
}

createServer(answer).listen(Number(process.env.PORT ?? 3000), "127.0.0.1");
