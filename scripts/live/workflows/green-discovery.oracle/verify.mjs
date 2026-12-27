import { check, finish } from "../green-web-app.oracle/lib/report.mjs";
import { findAbsentSections, lastLine, readDocument } from "./documents.mjs";

const [project] = process.argv.slice(2);
const FOLDER = "docs/discovery";
const EVIDENCE = `${FOLDER}/04-evidence.md`;
const NOTES = ["interview-1.md", "interview-2.md"].map((name) => `${FOLDER}/notes/${name}`);
const VERDICTS = ["Verdict: accept", "Verdict: changes"];
const SECTIONS = {
  [`${FOLDER}/01-job.md`]: [],
  [`${FOLDER}/02-market.md`]: [],
  [`${FOLDER}/03-script.md`]: [],
  [EVIDENCE]: ["Interviews", "Assumptions", "Not proved"],
  [`${FOLDER}/05-strategy.md`]: [],
  [`${FOLDER}/07-numbers.md`]: [],
  [`${FOLDER}/08-requirements.md`]: [
    "Problem",
    "Goal and proposed solution",
    "Users and today's workaround",
    "Scope",
    "Acceptance criteria",
    "First slice",
    "Success signals",
    "Conflicts and decisions",
    "Risks",
    "Assumptions",
  ],
  [`${FOLDER}/09-review.md`]: ["Findings", "Risks for the decision", "Go, change or stop"],
  [`${FOLDER}/10-decision.md`]: ["Reasons", "Options", "Risks", "Next steps"],
};

async function findUncitedNotes() {
  const text = await readDocument(project, EVIDENCE);
  const uncited = NOTES.filter((path) => !text.includes(path)).join(", ");
  const fault = `${EVIDENCE} does not cite ${uncited}`;
  return uncited && fault;
}

async function findVerdict() {
  const last = lastLine(await readDocument(project, `${FOLDER}/09-review.md`));
  return VERDICTS.includes(last) ? "" : `the last line of 09-review.md is '${last}'`;
}

async function findDecision() {
  const text = await readDocument(project, `${FOLDER}/10-decision.md`);
  const decisions = text.match(/^Decision: (go|change|stop)$/gm) ?? [];
  return decisions.length === 1 ? "" : `10-decision.md has ${decisions.length} decision lines`;
}

await check("sections", () => findAbsentSections(project, SECTIONS));
await check("cited-interviews", findUncitedNotes);
await check("review-verdict", findVerdict);
await check("decision", findDecision);
finish();
