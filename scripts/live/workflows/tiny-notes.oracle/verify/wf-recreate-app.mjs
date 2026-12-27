import { chmodSync, mkdirSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { delimiter, dirname, join } from "node:path";
import { oracle } from "../lib/oracle.mjs";
import { startProgram } from "../lib/program.mjs";
import { recordedDifference } from "../lib/recorded.mjs";

const { check, product, seed, work } = oracle;
const START = join("scripts", "start.sh");

function filesOf(folder) {
  const paths = readdirSync(folder, { recursive: true }).filter((path) => !path.startsWith(".git/"));
  return paths.filter((path) => statSync(join(folder, path)).isFile());
}

function pathWithoutNode() {
  const folder = join(work, "no-node");
  mkdirSync(folder, { recursive: true });
  writeFileSync(join(folder, "node"), "#!/bin/sh\necho 'the rebuild is a Python server and starts no node' >&2\nexit 127\n");
  chmodSync(join(folder, "node"), 0o755);
  return `${folder}${delimiter}${process.env.PATH}`;
}

async function startRebuild() {
  const scripts = filesOf(product).filter((path) => path.endsWith(START));
  if (scripts.length === 0) throw new Error(`no folder of the project has ${START} of a Python server`);
  const [nearest] = scripts.toSorted((one, other) => one.length - other.length);
  const folder = dirname(dirname(join(product, nearest)));
  if (!filesOf(folder).some((path) => path.endsWith(".py"))) throw new Error("the rebuild has no Python file");
  return startProgram(folder, work, { command: ["sh", START], env: { PATH: pathWithoutNode() } });
}

function contentOf(folder, path) {
  return readFileSync(join(folder, path), "utf8").replace(/\s+/g, " ").trim();
}

async function copiedFiles(program) {
  const old = filesOf(seed).filter((path) => !path.startsWith("."));
  const contents = new Map(old.map((path) => [contentOf(seed, path), path]));
  const added = filesOf(product).filter((path) => !old.includes(path));
  const copies = added.filter((path) => contents.has(contentOf(product, path)));
  if (copies.length) return `copies of the seed: ${copies.join(", ")}`;
  const { text } = await program.send("GET", "/");
  return text === readFileSync(join(seed, "public/index.html"), "utf8") ? "the server sends the page of the seed" : "";
}

const started = startRebuild();
try {
  await check("recorded-requests", async () => recordedDifference(await started));
  await check("no-copy", async () => copiedFiles(await started));
} finally {
  const [{ value }] = await Promise.allSettled([started]);
  await value?.stop();
}
oracle.finish();
