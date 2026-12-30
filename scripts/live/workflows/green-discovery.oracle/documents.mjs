import { readFile } from "node:fs/promises";
import { join } from "node:path";

function noText() {
  return "";
}

export function readDocument(project, path) {
  return readFile(join(project, path), "utf8").catch(noText);
}

export function lastLine(text) {
  return text.trimEnd().split("\n").at(-1);
}

function plain(text) {
  return text.replaceAll("’", "'").toLowerCase();
}

function isHeading(line) {
  return /^#{2,6} /.test(line);
}

function headingsOf(text) {
  return plain(text).split("\n").filter(isHeading).join("\n");
}

async function faultOfDocument(project, [path, wanted]) {
  const text = await readDocument(project, path);
  const headings = headingsOf(text);
  const absent = wanted.filter((name) => !headings.includes(plain(name))).join(", ");
  const fault = absent && `${path} has no heading for: ${absent}`;
  return text.trim() ? fault : `${path} is absent or empty`;
}

export async function findAbsentSections(project, sections) {
  const faults = await Promise.all(
    Object.entries(sections).map((entry) => faultOfDocument(project, entry)),
  );
  return faults.filter(Boolean).join("; ");
}
