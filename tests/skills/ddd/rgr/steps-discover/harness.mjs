import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { after } from "node:test";
import { MEALKIT_DDD } from "../../paths.mjs";

const ROOT = fs.mkdtempSync(path.join(os.tmpdir(), "rgr-discover-"));
const FIXTURE_JSON = path.join(MEALKIT_DDD, "02-discover", "discover.json");
export const FIXTURE_STORM = fs.readFileSync(path.join(MEALKIT_DDD, "02-discover", "event-storm.md"), "utf8");

function removeRoot() {
  fs.rmSync(ROOT, { recursive: true, force: true });
}

after(removeRoot);

const applyChange = (doc, change) => {
  change(doc);
  return doc;
};

export function mealkit(...changes) {
  return changes.reduce(applyChange, JSON.parse(fs.readFileSync(FIXTURE_JSON, "utf8")));
}

export function writeDiscover(doc) {
  const ddd = path.join(fs.mkdtempSync(path.join(ROOT, "ws-")), "ddd");
  const dir = path.join(ddd, "02-discover");
  fs.mkdirSync(dir, { recursive: true });
  fs.copyFileSync(path.join(MEALKIT_DDD, "manifest.json"), path.join(ddd, "manifest.json"));
  const file = path.join(dir, "discover.json");
  fs.writeFileSync(file, JSON.stringify(doc, null, 2));
  return file;
}

export const setKey = (key, value) => (doc) => { doc[key] = value; };
export const pushTo = (key, ...items) => (doc) => { doc[key].push(...items); };
export const setIn = (key, id, fields) => (doc) => { Object.assign(doc[key].find((x) => x.id === id), fields); };
export const setAt = (key, index, fields) => (doc) => { Object.assign(doc[key][index], fields); };

function extraEvent(pivotal, sequence) {
  return {
    id: `extra-${sequence}`, name: `Extra ${sequence} Done`, phase: "fulfilling", sequence,
    actor: "packer", triggered_by: "pack-box", pivotal, data: ["boxId"],
  };
}

const eventId = (event) => event.id;
const isPivotal = (event) => event.pivotal;

const offsetBy = (first) => (_, i) => first + i;

function newEvents(count, first, pivotal) {
  return Array.from({ length: count }, offsetBy(first)).map(extraEvent.bind(null, pivotal));
}

export const extraEvents = (count, first, pivotal) => (doc) => {
  const added = newEvents(count, first, pivotal);
  doc.events.push(...added);
  doc.pivotal_events.push(...added.filter(isPivotal).map(eventId));
};

function collector(chunks) {
  return function write(text) {
    chunks.push(String(text));
    return true;
  };
}

export async function capture(run) {
  const out = [];
  const err = [];
  const saved = [process.stdout.write, process.stderr.write];
  process.stdout.write = collector(out);
  process.stderr.write = collector(err);
  try {
    return { code: await run(), out: out.join(""), err: err.join("") };
  } finally {
    [process.stdout.write, process.stderr.write] = saved;
  }
}
