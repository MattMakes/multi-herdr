import { poll } from "../../green-web-app.oracle/lib/chrome.mjs";
import { MOTION_RECORDER, recordedMotion } from "../lib/motion-recorder.mjs";
import { NotesPages, pressDelete, submitNote, visibleText, waitForText } from "../lib/notes-page.mjs";
import { oracle } from "../lib/oracle.mjs";
import { withProgram } from "../lib/program.mjs";
import { recordedDifference } from "../lib/recorded.mjs";

const WIDTHS = [375, 768, 1280];
const NOTES = ["Buy milk", "Call Ada about the plan for the garden, the fence and the two old apple trees behind it"];
const ERRAND = "Call the baker";
const { product, seed, work } = oracle;
const pages = new NotesPages(work).start();
const open = async (folder, options) => (await pages).open(folder, options);

async function changedFunctions() {
  const { page, program } = await open(product);
  await submitNote(page, ERRAND);
  if (!(await waitForText(page, (text) => text.includes(ERRAND)))) return "a new note is not on the page";
  await pressDelete(page, ERRAND);
  if (!(await waitForText(page, (text) => !text.includes(ERRAND)))) return "a deleted note stays on the page";
  const { length } = await program.notes();
  return length === 0 ? "" : "a deleted note stays in the store";
}

function wordsOf(text) {
  return text.toLowerCase().split(" ").toSorted();
}

function without(words, others) {
  const left = [...others];
  return words.filter((word) => {
    const at = left.indexOf(word);
    if (at !== -1) left.splice(at, 1);
    return at === -1;
  });
}

async function pageWords(folder, isRight) {
  const { page } = await open(folder, { notes: NOTES });
  await waitForText(page, isRight);
  const title = await page.evaluate(() => document.title);
  return { title, words: wordsOf(await visibleText(page)) };
}

async function changedText() {
  const wanted = await pageWords(seed, (text) => NOTES.every((note) => text.includes(note)));
  const found = await pageWords(product, (text) => String(wordsOf(text)) === String(wanted.words));
  if (found.title !== wanted.title) return `the title is "${found.title}"`;
  const [lost, added] = [without(wanted.words, found.words), without(found.words, wanted.words)];
  return lost.length + added.length ? `lost words: ${lost.join(" ")}; new words: ${added.join(" ")}` : "";
}

async function absentStyleSheet() {
  const { page } = await open(product);
  const rules = await page.evaluate(() => [...document.styleSheets].reduce((sum, { cssRules }) => sum + cssRules.length, 0));
  return rules ? "" : "the page has no style sheet of its own";
}

function widthOfContent() {
  const [html, body] = [document.documentElement, document.body];
  const rule = getComputedStyle(html).overflowX;
  const viewport = rule === "visible" ? getComputedStyle(body).overflowX : rule;
  return ["hidden", "clip"].includes(viewport) ? 0 : document.scrollingElement.scrollWidth;
}

async function horizontalScroll() {
  const { page } = await open(product, { notes: NOTES });
  await waitForText(page, (text) => text.includes(NOTES[0]));
  const wide = [];
  for (const width of WIDTHS) {
    await page.resize(width, 900);
    const content = await page.evaluate(widthOfContent);
    if (content > width) wide.push(`${content} px of content at ${width} px`);
  }
  return wide.join(", ");
}

function centersOfButtons() {
  const boxes = [...document.querySelectorAll("button")].map((button) => button.getBoundingClientRect());
  return boxes.map(({ x, y, width, height }) => ({ x: x + width / 2, y: y + height / 2 }));
}

function twoFrames() {
  return new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(() => resolve())));
}

async function motionWith(preference) {
  const features = [{ name: "prefers-reduced-motion", value: preference }];
  const prepare = (page) => page.send("Emulation.setEmulatedMedia", { features });
  const { page, program } = await open(product, { script: MOTION_RECORDER, prepare });
  await submitNote(page, ERRAND);
  await waitForText(page, (text) => text.includes(ERRAND));
  for (const center of await page.evaluate(centersOfButtons)) {
    await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", ...center });
  }
  await page.evaluate(twoFrames);
  await pressDelete(page, ERRAND);
  await poll(async () => (await program.notes()).length === 0, 10_000);
  await page.evaluate(twoFrames);
  return recordedMotion(page);
}

async function ignoredPreference() {
  const { all } = await motionWith("no-preference");
  if (all.length === 0) return "the page has no motion";
  const { moving } = await motionWith("reduce");
  return moving.length ? `with reduced motion these still move: ${[...new Set(moving)].join(", ")}` : "";
}

try {
  await oracle.check("routes", () => withProgram(recordedDifference, product, work));
  await oracle.check("functions", changedFunctions);
  await oracle.check("text-content", changedText);
  await oracle.check("own-style-sheet", absentStyleSheet);
  await oracle.check("no-horizontal-scroll", horizontalScroll);
  await oracle.check("reduced-motion", ignoredPreference);
  await oracle.checkOldTests();
} finally {
  await (await pages).close();
}
oracle.finish();
