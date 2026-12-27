import { createServer } from "node:http";
import { json } from "node:stream/consumers";
import { pageFile } from "./page.mjs";

const NOTE_PATH = /^\/api\/notes\/(\d+)$/;

export function createApp(store) {
  return createServer(async (request, response) => {
    const [pathname] = request.url.split("?");
    const { status, type = "application/json", body } = await answer(store, request, pathname);
    response.writeHead(status, { "content-type": type });
    response.end(type === "application/json" ? JSON.stringify(body) : body);
  });
}

function answer(store, request, pathname) {
  const route = `${request.method} ${pathname}`;
  if (route === "GET /api/notes") return { status: 200, body: { notes: store.list() } };
  if (route === "POST /api/notes") return addNote(store, request);
  if (route === "GET /api/count") return { status: 200, body: { count: store.count() } };
  if (request.method === "DELETE") return removeNote(store, pathname);
  return pageFile(pathname) ?? refuse(404, "nothing is at this address");
}

async function addNote(store, request) {
  const note = await json(request).catch(() => null);
  const text = typeof note?.text === "string" ? note.text.trim() : "";
  if (!text) return refuse(400, "a note needs a text");
  return { status: 201, body: store.add(text) };
}

function removeNote(store, pathname) {
  const id = Number(NOTE_PATH.exec(pathname)?.[1]);
  if (!store.remove(id)) return refuse(404, "no note has this id");
  return { status: 200, body: { deleted: id } };
}

function refuse(status, error) {
  return { status, body: { error } };
}
