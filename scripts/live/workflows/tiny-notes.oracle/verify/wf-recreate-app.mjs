import { mkdirSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { delimiter, dirname, extname, join } from "node:path";
import { checkAll, folders } from "../lib/oracle.mjs";
import { withProgram } from "../lib/program.mjs";
import { recordedDifference } from "../lib/recorded.mjs";

const { product, seed, work } = folders;
const START = join("scripts", "start.sh");
const NO_NODE = "#!/bin/sh\necho 'the rebuild is a Python server and starts no node' >&2\nexit 127\n";

function isVisibleFile(folder, path) {
  return !path.startsWith(".") && statSync(join(folder, path)).isFile();
}

function filesOf(folder) {
  return readdirSync(folder, { recursive: true }).filter(isVisibleFile.bind(undefined, folder));
}

function isStartScript(path) {
  return path.endsWith(START);
}

function byLength(one, other) {
  return one.length - other.length;
}

function pathWithoutNode() {
  const folder = join(work, "no-node");
  mkdirSync(folder, { recursive: true });
  writeFileSync(join(folder, "node"), NO_NODE, { mode: 0o755 });
  return `${folder}${delimiter}${process.env.PATH}`;
}

function rebuildFolder() {
  const [script = START] = filesOf(product).filter(isStartScript).toSorted(byLength);
  const folder = dirname(dirname(join(product, script)));
  const isPython = filesOf(folder).map(extname).includes(".py");
  return isPython ? folder : "";
}

async function onRebuild(find) {
  const folder = rebuildFolder();
  const start = { command: ["sh", START], env: { PATH: pathWithoutNode() } };
  return folder ? withProgram(find, folder, work, start) : `the project has no ${START} of a Python server`;
}

function contentOf(folder, path) {
  return readFileSync(join(folder, path), "utf8").replace(/\s+/g, " ").trim();
}

function isCopy(contents, path) {
  return contents.has(contentOf(product, path));
}

async function copiedFiles(program) {
  const old = filesOf(seed);
  const contents = new Set(old.map(contentOf.bind(undefined, seed)));
  const added = [...new Set(filesOf(product)).difference(new Set(old))];
  const copies = added.filter(isCopy.bind(undefined, contents)).map((path) => `${path} is a copy`);
  const { text } = await program.send("GET", "/");
  const sentPage = text === readFileSync(join(seed, "public/index.html"), "utf8") ? ["GET / sends the page of the seed"] : [];
  return copies.concat(sentPage).join(", ");
}

await checkAll({
  "recorded-requests": onRebuild.bind(undefined, recordedDifference),
  "no-copy": onRebuild.bind(undefined, copiedFiles),
});
