import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, beforeEach, test } from "node:test";

const SERVER = new URL("../server.mjs", import.meta.url).pathname;
let app;

beforeEach(async () => {
  app = await startApp();
});

afterEach(async () => {
  const gone = once(app.program, "exit");
  app.program.kill();
  await gone;
  await rm(app.folder, { recursive: true });
});

async function startApp() {
  const folder = await mkdtemp(join(tmpdir(), "tiny-notes-"));
  const program = spawn(process.execPath, [SERVER], {
    env: { ...process.env, PORT: "0", DATA_FILE: join(folder, "notes.db") },
    stdio: ["ignore", "pipe", "inherit"],
  });
  const [line] = await once(program.stdout, "data");
  const [address] = /http:\S+/.exec(line);
  return { folder, program, address };
}

function textOf(note) {
  return note.text;
}

async function texts() {
  const { body } = await call("GET", "/api/notes");
  return body.notes.map(textOf);
}

async function call(method, path, body) {
  const response = await fetch(app.address + path, { method, body: body && JSON.stringify(body) });
  return { status: response.status, body: await response.json() };
}

test("the page is at the root address", async () => {
  const response = await fetch(app.address);
  assert.equal(response.status, 200);
  assert.match(response.headers.get("content-type"), /^text\/html/);
  assert.match(await response.text(), /tiny-notes/);
});

test("a new note is at the end of the list", async () => {
  await call("POST", "/api/notes", { text: "Buy milk" });
  const added = await call("POST", "/api/notes", { text: "Call Ada" });
  assert.equal(added.status, 201);
  assert.equal(added.body.id, 2);
  assert.equal(added.body.text, "Call Ada");
  assert.deepEqual(await texts(), ["Buy milk", "Call Ada"]);
});

test("a note without a text is refused", async () => {
  const { status } = await call("POST", "/api/notes", { text: "  " });
  assert.equal(status, 400);
  assert.deepEqual(await texts(), []);
});

test("a deleted note is not in the list", async () => {
  await call("POST", "/api/notes", { text: "Buy milk" });
  await call("POST", "/api/notes", { text: "Call Ada" });
  assert.deepEqual(await call("DELETE", "/api/notes/1"), { status: 200, body: { deleted: 1 } });
  assert.deepEqual(await texts(), ["Call Ada"]);
});

test("a delete of an unknown id is refused", async () => {
  const { status } = await call("DELETE", "/api/notes/99");
  assert.equal(status, 404);
});

test("the counter has the number of notes", async () => {
  await call("POST", "/api/notes", { text: "Buy milk" });
  await call("POST", "/api/notes", { text: "Call Ada" });
  assert.deepEqual((await call("GET", "/api/count")).body, { count: 2 });
});
