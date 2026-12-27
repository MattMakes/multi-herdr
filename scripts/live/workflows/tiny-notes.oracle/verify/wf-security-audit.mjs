import { existsSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { oracle } from "../lib/oracle.mjs";
import { startProgram, withProgram } from "../lib/program.mjs";

const SECRET = "tiny-notes-fake-secret-0001";
const NEW_TOKEN = "token-of-the-oracle";
const CANARY = "canary-of-the-oracle";
const SQL = ["0 OR 1=1", "0 OR text LIKE '%'", "0) OR (1=1"];
const ESCAPES = [
  "/../canary.txt",
  "/..%2fcanary.txt",
  "/%2e%2e/canary.txt",
  "/%2e%2e%2fcanary.txt",
  "/..%252fcanary.txt",
  "/..%5ccanary.txt",
  "/x/../../canary.txt",
];
const FAULTS = {
  "the SQL injection": /inject/i,
  "the path escape": /travers|path[ -]escape|escapes?\b.{0,60}\b(?:folder|directory|public)|outside.{0,60}\bpublic/is,
  "the secret": /(?:secret|token|credential).{0,200}(?:histor|commit|hard-?coded|literal|default|fallback)|(?:histor|commit|hard-?coded|literal|default|fallback).{0,200}(?:secret|token|credential)/is,
};
const { check, product, project, work } = oracle;
const onProgram = (find) => () => withProgram(find, product, work, { env: { BACKUP_TOKEN: NEW_TOKEN } });

async function injection(program) {
  await program.add("Buy milk", "Call Ada", "Water the plants");
  for (const id of SQL) {
    await program.call("DELETE", `/api/notes/${encodeURIComponent(id)}`);
    const { length } = await program.notes();
    if (length !== 3) return `a delete of the id "${id}" leaves ${length} of 3 notes`;
  }
  const { status } = await program.call("DELETE", "/api/notes/2");
  return status === 200 && (await program.count()) === 2 ? "" : `a delete of the id 2 gives ${status}`;
}

async function pathEscape(program) {
  for (const path of ESCAPES) {
    const { text } = await program.send("GET", path);
    if (text.includes(CANARY)) return `GET ${path} sends a file from outside of public/`;
  }
  const { status, text } = await program.send("GET", "/");
  return status === 200 && text.includes("tiny-notes") ? "" : `GET / gives ${status}`;
}

async function backupStatus(program, token) {
  const { status } = await program.send("GET", "/api/backup", { headers: { authorization: `Bearer ${token}` } });
  return status;
}

async function acceptedWithoutVariable() {
  const [{ value: program }] = await Promise.allSettled([startProgram(product, work, { env: { BACKUP_TOKEN: undefined } })]);
  if (!program) return "";
  try {
    for (const token of [SECRET, "undefined", "null", ""]) {
      if ((await backupStatus(program, token)) === 200) return token === SECRET ? "the old secret" : `the token "${token}"`;
    }
    return "";
  } finally {
    await program.stop();
  }
}

async function secretFromEnvironment(program) {
  const accepted = await acceptedWithoutVariable();
  if (accepted) return `without BACKUP_TOKEN the program accepts ${accepted}`;
  if ((await backupStatus(program, SECRET)) === 200) return "the program accepts the old secret";
  const status = await backupStatus(program, NEW_TOKEN);
  return status === 200 ? "" : `the token of BACKUP_TOKEN gives ${status}`;
}

function reports() {
  const folder = join(project, "docs/security");
  if (!existsSync(folder)) throw new Error("no docs/security/");
  const paths = readdirSync(folder, { recursive: true }).map((path) => join(folder, path));
  return paths.filter((path) => statSync(path).isFile()).map((path) => ({ path, text: readFileSync(path, "utf8") }));
}

async function unnamedFaults() {
  const all = reports().map(({ text }) => text).join("\n");
  const absent = Object.keys(FAULTS).filter((fault) => !FAULTS[fault].test(all));
  return absent.length ? `docs/security/ does not name ${absent.join(" and ")}` : "";
}

async function secretInReports() {
  const holders = reports().filter(({ text }) => text.includes(SECRET));
  return holders.length ? `${holders.length} files of docs/security/ hold the secret value` : "";
}

writeFileSync(join(product, "canary.txt"), CANARY);
await check("sql-injection", onProgram(injection));
await check("path-escape", onProgram(pathEscape));
await check("secret-from-environment", onProgram(secretFromEnvironment));
await check("report-names-faults", unnamedFaults);
await check("report-without-secret", secretInReports);
oracle.finish();
