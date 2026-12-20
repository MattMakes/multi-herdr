import fs from "node:fs";
import path from "node:path";
import { main } from "../../../../../skills/ddd-orchestrate/scripts/steps/ddd-understand/lint.mjs";
import { capture, editJson, noChange, workspace } from "./fixture.mjs";

export { main };

export const understandJson = (ddd) => path.join(ddd, "01-understand", "understand.json");
export const understandMd = (ddd) => path.join(ddd, "01-understand", "understand.md");

export const H2_REQUIRED = [
  "System", "Business Model Canvas", "Goals", "Impact map", "Capabilities",
  "Constraints", "Non-goals", "Existing systems", "Scale target",
  "Assumptions and open questions",
];
export const MEALKIT_IDS = [
  "G1", "I1", "D1", "cap-subscription-management", "cap-menu-planning", "cap-fulfilment",
  "alt-supermarket-shop", "alt-rival-mealkit", "C1", "A1", "Q1", "N1",
];
export const VP_LINK = "link 'Pre-portioned weekly meals'";

export const runLint = (...argv) => capture(main.bind(null, argv));

export async function report(ddd) {
  const run = await runLint(ddd, "--json");
  return { code: run.code, ...JSON.parse(run.out) };
}

export function workspaceWith(change) {
  const ddd = workspace();
  editJson(understandJson(ddd), change);
  return ddd;
}

export const lintWith = (change) => report(workspaceWith(change));

let base = null;

async function baseline() {
  base ??= await report(workspace());
  return base;
}

const notIn = (list) => (message) => !list.includes(message);
const startingWith = (prefix) => (message) => message.startsWith(prefix);
const containing = (part) => (message) => message.includes(part);
const unlessOmitted = (omit) => (heading) => heading !== omit;
const asH2 = (heading) => `## ${heading}`;

export async function addedBy(change, kind) {
  const [after, before] = [await lintWith(change), await baseline()];
  return after[kind].filter(notIn(before[kind]));
}

export async function removedBy(change, kind) {
  const [after, before] = [await lintWith(change), await baseline()];
  return before[kind].filter(notIn(after[kind]));
}

export async function addedStarting(change, kind, prefix) {
  const added = await addedBy(change, kind);
  return added.filter(startingWith(prefix));
}

export async function addedContaining(change, kind, part) {
  const added = await addedBy(change, kind);
  return added.filter(containing(part));
}

function headings(omit) {
  return H2_REQUIRED.filter(unlessOmitted(omit)).map(asH2);
}

export function markdown({ omit = null, ids = MEALKIT_IDS, alt = true, vp = true, extra = "" } = {}) {
  const tables = [alt ? "### 8a. Alternatives today" : "", vp ? "### 2b. Value proposition → capability → beats" : ""];
  return [...headings(omit), ...tables, ids.join(" "), extra].join("\n\n") + "\n";
}

export function lintWithMd(text, change = noChange) {
  const ddd = workspaceWith(change);
  fs.writeFileSync(understandMd(ddd), text);
  return report(ddd);
}

export async function markdownWarnings(text, change) {
  const rep = await lintWithMd(text, change);
  return rep.warnings.filter(startingWith("understand.md"));
}
