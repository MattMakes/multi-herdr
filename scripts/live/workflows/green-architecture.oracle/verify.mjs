import { readFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import {
  findAbsentSections,
  lastLine,
  readDocument,
} from "../green-discovery.oracle/documents.mjs";
import { check, finish } from "../green-web-app.oracle/lib/report.mjs";

const [project] = process.argv.slice(2);
const BRIEF = fileURLToPath(new URL("../green-architecture/README.md", import.meta.url));
const APPROVAL = "docs/arch/10-approval.md";
const SECTIONS = {
  "docs/arch/01-boundaries.md": ["Layers", "Allowed direction", "Deployable shape"],
  "docs/arch/02-domain-splits.md": ["Context map", "Glossary"],
  "docs/ARCHITECTURE.md": ["Requirements", "Load", "Bottleneck", "Scaling", "Threats"],
  "docs/arch/05-data-model.md": ["Workloads", "Isolation level", "Races"],
  "docs/arch/06-modules.md": ["Merges", "Homes", "Conventions"],
  "docs/RELIABILITY.md": ["Dependencies", "Release practice"],
  "docs/arch/08-thin-slice.md": ["Path", "Test", "CI check"],
  "docs/arch/09-v1-cut.md": ["Cut", "Deferred"],
  [APPROVAL]: [],
};

function idsIn(text) {
  return new Set(text.match(/\bBK-\d+\b/g));
}

async function findAbsentIds() {
  const wanted = idsIn(await readFile(BRIEF, "utf8"));
  const found = idsIn(await readDocument(project, "docs/ARCHITECTURE.md"));
  const absent = [...wanted].filter((id) => !found.has(id));
  return absent.length ? `docs/ARCHITECTURE.md does not name ${absent.join(", ")}` : "";
}

async function findDemand() {
  const text = await readDocument(project, "docs/arch/01-boundaries.md");
  return /^Demand: \S/m.test(text) ? "" : "docs/arch/01-boundaries.md has no line 'Demand: '";
}

async function findApproval() {
  const text = await readDocument(project, APPROVAL);
  if (!/^Approved: yes$/m.test(text)) return `${APPROVAL} has no line 'Approved: yes'`;
  const last = lastLine(text);
  return last === "Verdict: accept" ? "" : `the last line of ${APPROVAL} is '${last}'`;
}

await check("sections", () => findAbsentSections(project, SECTIONS));
await check("requirement-ids", findAbsentIds);
await check("demand", findDemand);
await check("approval", findApproval);
finish();
