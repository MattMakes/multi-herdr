import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { setTimeout as sleep } from "node:timers/promises";

async function freePort() {
  const probe = createServer().listen(0, "127.0.0.1");
  await new Promise((resolve) => probe.once("listening", resolve));
  const { port } = probe.address();
  await new Promise((resolve) => probe.close(resolve));
  return port;
}

async function firstAnswer(url) {
  for (let turn = 0; turn < 300; turn += 1) {
    const response = await fetch(url).catch(() => null);
    if (response) return response;
    await sleep(100);
  }
  throw new Error("the server did not start");
}

test("a new item is in the list", async (context) => {
  const dataDir = mkdtempSync(join(tmpdir(), "list-"));
  const port = await freePort();
  const server = spawn("node", ["server.mjs"], { env: { ...process.env, PORT: port, DATA_DIR: dataDir } });
  context.after(() => {
    server.kill();
    rmSync(dataDir, { recursive: true, force: true });
  });
  const url = `http://127.0.0.1:${port}/items`;
  assert.deepEqual(await (await firstAnswer(url)).json(), []);
  await fetch(url, { method: "POST", body: JSON.stringify({ name: "Tea" }) });
  assert.deepEqual(await (await fetch(url)).json(), [{ id: 1, name: "Tea", done: 0 }]);
});
