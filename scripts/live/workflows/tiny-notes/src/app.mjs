import { createServer } from "node:http";
import { json } from "node:stream/consumers";
import { pageFile } from "./page.mjs";

const ROUTES = {
  "GET /api/notes": listNotes,
  "POST /api/notes": addNote,
  "GET /api/count": countNotes,
};
const NOTE_PATH = /^\/api\/notes\/(\d+)$/;

export function createApp(store) {
  return createServer(handle.bind(undefined, store));
}

async function handle(store, request, response) {
  const { status, type = "application/json", body } = await answer(store, request);
  response.writeHead(status, { "content-type": type });
  response.end(type === "application/json" ? JSON.stringify(body) : body);
}

function answer(store, request) {
  const [pathname] = request.url.split("?");
  const other = request.method === "DELETE" ? removeNote : sendPage;
  const route = ROUTES[`${request.method} ${pathname}`] ?? other;
  return route(store, { request, pathname });
}

function listNotes(store) {
  return { status: 200, body: { notes: store.list() } };
}

async function addNote(store, { request }) {
  const [{ value }] = await Promise.allSettled([json(request)]);
  const text = typeof value?.text === "string" ? value.text.trim() : "";
  return text ? { status: 201, body: store.add(text) } : refuse(400, "a note needs a text");
}

function removeNote(store, { pathname }) {
  const id = Number(NOTE_PATH.exec(pathname)?.[1]);
  return store.remove(id) ? { status: 200, body: { deleted: id } } : refuse(404, "no note has this id");
}

function countNotes(store) {
  return { status: 200, body: { count: store.count() } };
}

function sendPage(store, { pathname }) {
  return pageFile(pathname) ?? refuse(404, "nothing is at this address");
}

function refuse(status, error) {
  return { status, body: { error } };
}
