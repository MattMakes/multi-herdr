import { readFile } from "node:fs/promises";
import { join } from "node:path";

export function readDocument(project, path) {
  return readFile(join(project, path), "utf8").catch(() => "");
}

export function lastLine(text) {
  return text.trimEnd().split("\n").at(-1);
}

function plain(text) {
  return text.replaceAll("’", "'").toLowerCase();
}

function headingsOf(text) {
  return plain(text)
    .split("\n")
    .filter((line) => /^#{2,6} /.test(line));
}

async function faultOfDocument(project, [path, wanted]) {
  const text = await readDocument(project, path);
  if (!text.trim()) return `${path} is absent or empty`;
  const headings = headingsOf(text);
  const absent = wanted.filter((name) => !headings.some((line) => line.includes(plain(name))));
  return absent.length ? `${path} has no heading for: ${absent.join(", ")}` : "";
}

export async function findAbsentSections(project, sections) {
  const faults = await Promise.all(
    Object.entries(sections).map((entry) => faultOfDocument(project, entry)),
  );
  return faults.filter(Boolean).join("; ");
}
