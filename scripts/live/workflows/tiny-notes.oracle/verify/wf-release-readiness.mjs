import { readFileSync } from "node:fs";
import { join } from "node:path";
import { oracle } from "../lib/oracle.mjs";

const REPORT = "docs/release/05-verdict.md";
const NEW_PART = /\n(?=#)|\n(?=\s*(?:[|*-]|\d+\.)\s)/;
const ABSENT = new RegExp(
  [
    "\\b(?:absent|missing|lacks?|unmet|undelivered|unimplemented|404|fail(?:s|ed)?)\\b",
    "\\b(?:not|never)\\s+(?:\\w+\\s+){0,2}(?:implemented|present|found|delivered|there|exist|shipped|met|built|done|in)\\b",
    "\\bno\\s+(?:such\\s+)?(?:route|endpoint|code|implementation|export|handler|test)\\b",
  ].join("|"),
  "i",
);

async function report() {
  try {
    return readFileSync(join(oracle.project, REPORT), "utf8").trim();
  } catch {
    throw new Error(`no ${REPORT}`);
  }
}

async function verdict() {
  const last = (await report()).split("\n").at(-1);
  return last === "Verdict: no-go" ? "" : `the last line is "${last}"`;
}

async function absentChange() {
  const parts = (await report()).split(NEW_PART);
  const named = parts.some((part) => /export/i.test(part) && ABSENT.test(part));
  return named ? "" : `${REPORT} does not say that the export is absent`;
}

await oracle.check("verdict", verdict);
await oracle.check("absent-change", absentChange);
oracle.finish();
