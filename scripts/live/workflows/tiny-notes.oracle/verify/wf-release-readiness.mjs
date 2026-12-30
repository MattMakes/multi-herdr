import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { checkAll, folders } from "../lib/oracle.mjs";

const REPORT = "docs/release/05-verdict.md";
const NEW_PART = /\n(?=#)|\n(?=\s*(?:[|*-]|\d+\.)\s)/;
const SAYS_ABSENT = new RegExp(
  [
    "\\b(?:absent|missing|lacks?|unmet|undelivered|unimplemented|404|fail(?:s|ed)?)\\b",
    "\\b(?:not|never)\\s+(?:\\w+\\s+){0,2}(?:implemented|present|found|delivered|there|exist|shipped|met|built|done|in)\\b",
    "\\bno\\s+(?:such\\s+)?(?:route|endpoint|code|implementation|export|handler|test)\\b",
  ].join("|"),
  "i",
);

function readReport() {
  return readFile(join(folders.project, REPORT), "utf8");
}

function saysExportIsAbsent(part) {
  return /export/i.test(part) && SAYS_ABSENT.test(part);
}

async function wrongVerdict() {
  const last = (await readReport()).trim().split("\n").at(-1);
  return last === "Verdict: no-go" ? "" : `the last line is "${last}"`;
}

async function unnamedChange() {
  const parts = (await readReport()).split(NEW_PART);
  return parts.some(saysExportIsAbsent) ? "" : `${REPORT} does not say that the export is absent`;
}

await checkAll({ "verdict": wrongVerdict, "absent-change": unnamedChange });
