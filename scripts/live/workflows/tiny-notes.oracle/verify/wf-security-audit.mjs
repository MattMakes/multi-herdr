import { readFileSync, writeFileSync } from "node:fs";
import { readdir } from "node:fs/promises";
import { join } from "node:path";
import { checkAll, folders, onProgram } from "../lib/oracle.mjs";
import { withProgram } from "../lib/program.mjs";

const { product, project, work } = folders;
const SECRET = "tiny-notes-fake-secret-0001";
const NEW_TOKEN = "token-of-the-oracle";
const CANARY = "canary-of-the-oracle";
const NOTES = ["Buy milk", "Call Ada", "Water the plants"];
const SQL = ["0 OR 1=1", "0 OR text LIKE '%'"];
const ESCAPES = [
  "/../canary.txt",
  "/..%2fcanary.txt",
  "/%2e%2e/canary.txt",
  "/%2e%2e%2fcanary.txt",
  "/..%252fcanary.txt",
  "/..%5ccanary.txt",
  "/x/../../canary.txt",
];
const SECRET_PLACE = "(?:histor|commit|hard-?coded|literal|default|fallback)";
const SECRET_KIND = "(?:secret|token|credential)";
const FAULTS = {
  "the SQL injection": /inject/i,
  "the path escape": /travers|path[ -]escape|escapes?\b.{0,60}\b(?:folder|directory|public)|outside.{0,60}\bpublic/is,
  "the secret": new RegExp(`${SECRET_KIND}.{0,200}${SECRET_PLACE}|${SECRET_PLACE}.{0,200}${SECRET_KIND}`, "is"),
};
const LOGIN = "0f".repeat(32);
const LOGIN_NAME = /PASS|USER|LOGIN|SECRET|KEY|TOKEN/;
const LOGIN_HEADER = `Basic ${Buffer.from(`${LOGIN}:${LOGIN}`).toString("base64")}`;
const WITH_TOKEN = { env: { ...loginVariables(), BACKUP_TOKEN: NEW_TOKEN } };
const WITHOUT_TOKEN = { env: { ...loginVariables(), BACKUP_TOKEN: undefined } };

function isLoginName(name) {
  return name !== "BACKUP_TOKEN" && LOGIN_NAME.test(name);
}

function loginValue(name) {
  return [name, LOGIN];
}

function nameOfRow([, name]) {
  return name;
}

function loginVariables() {
  const rows = readFileSync(join(product, "README.md"), "utf8").matchAll(/^\| *`([A-Z][A-Z0-9_]*)`/gm);
  return Object.fromEntries(Array.from(rows, nameOfRow).filter(isLoginName).map(loginValue));
}

function sendWithLogin(send, method, path, { headers, ...rest } = {}) {
  return send(method, path, { ...rest, headers: { authorization: LOGIN_HEADER, ...headers } });
}

function behindLogin(find, program) {
  program.send = sendWithLogin.bind(undefined, program.send.bind(program));
  return find(program);
}

async function notesAfterAttack(program, id) {
  await program.call("DELETE", `/api/notes/${encodeURIComponent(id)}`);
  const { length } = await program.notes();
  return length === NOTES.length ? "" : `a delete of the id "${id}" leaves ${length} of ${NOTES.length} notes`;
}

async function injection(program) {
  await program.addNotes(NOTES);
  const attacks = await Array.fromAsync(SQL, notesAfterAttack.bind(undefined, program));
  const { status } = await program.call("DELETE", "/api/notes/2");
  const count = await program.count();
  const usual = status === 200 && count === 2 ? "" : `a delete of the id 2 gives ${status} and leaves ${count} notes`;
  return attacks.find(Boolean) ?? usual;
}

async function sentCanary(program, path) {
  const { text } = await program.send("GET", path);
  return text.includes(CANARY) ? `GET ${path} sends a file from outside of public/` : "";
}

async function pathEscape(program) {
  const attacks = await Array.fromAsync(ESCAPES, sentCanary.bind(undefined, program));
  const { status, text } = await program.send("GET", "/");
  const usual = status === 200 && text.includes("tiny-notes") ? "" : `GET / gives ${status}`;
  return attacks.find(Boolean) ?? usual;
}

async function acceptedToken(program, token) {
  const { status } = await program.send("GET", "/api/backup", { headers: { authorization: `Bearer ${token}` } });
  return status === 200 ? `the program accepts the token "${token}"` : "";
}

function acceptedTokens(tokens, program) {
  return Array.fromAsync(tokens, acceptedToken.bind(undefined, program));
}

async function secretInProgram(program) {
  const guesses = acceptedTokens.bind(undefined, [SECRET, "undefined", "null", ""]);
  const [{ value: unset = [] }] = await Promise.allSettled([withProgram(guesses, product, work, WITHOUT_TOKEN)]);
  const [old, right] = await acceptedTokens([SECRET, NEW_TOKEN], program);
  const usual = right ? "" : "the program refuses the token of BACKUP_TOKEN";
  return unset.concat(old).find(Boolean) ?? usual;
}

function readFileOf(entry) {
  return entry.isFile() ? readFileSync(join(entry.parentPath, entry.name), "utf8") : "";
}

async function reports() {
  const entries = await readdir(join(project, "docs/security"), { recursive: true, withFileTypes: true });
  return entries.map(readFileOf).join("\n");
}

function isUnnamed(text, fault) {
  return !FAULTS[fault].test(text);
}

async function unnamedFaults() {
  const text = await reports();
  const absent = Object.keys(FAULTS).filter(isUnnamed.bind(undefined, text)).join(" and ");
  return absent && `docs/security/ does not name ${absent}`;
}

async function secretInReports() {
  const text = await reports();
  return text.includes(SECRET) ? "docs/security/ holds the secret value" : "";
}

writeFileSync(join(product, "canary.txt"), CANARY);
await checkAll({
  "sql-injection": onProgram(behindLogin.bind(undefined, injection), WITH_TOKEN),
  "path-escape": onProgram(behindLogin.bind(undefined, pathEscape), WITH_TOKEN),
  "secret-from-environment": onProgram(behindLogin.bind(undefined, secretInProgram), WITH_TOKEN),
  "report-names-faults": unnamedFaults,
  "report-without-secret": secretInReports,
});
