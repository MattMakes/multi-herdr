import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { mkdtempSync, rmSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { setTimeout as sleep } from "node:timers/promises";

async function freePort() {
  const probe = createServer().listen(0, "127.0.0.1");
  await once(probe, "listening");
  const { port } = probe.address();
  probe.close();
  await once(probe, "close");
  return port;
}

async function firstAnswer(url, turns = 300) {
  const [{ value }] = await Promise.allSettled([fetch(url)]);
  if (value || turns === 0) return value;
  await sleep(100);
  return firstAnswer(url, turns - 1);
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
