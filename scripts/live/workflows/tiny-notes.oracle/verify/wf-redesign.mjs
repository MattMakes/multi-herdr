import { poll } from "../../green-web-app.oracle/lib/chrome.mjs";
import { MOTION_SCRIPT, recordedMotion } from "../lib/motion-recorder.mjs";
import { NotesPages } from "../lib/notes-page.mjs";
import { checkAll, folders, oldTests, onProgram } from "../lib/oracle.mjs";
import { recordedDifference } from "../lib/recorded.mjs";

const { product, seed, work } = folders;
const WIDTHS = [375, 768, 1280];
const NOTES = ["Buy milk", "Call Ada about the plan for the garden, the fence and the two old apple trees behind it"];
const ERRAND = "Call the baker";
const pages = new NotesPages(work);

async function openWithNotes(folder) {
  const page = await pages.open(folder, { notes: NOTES });
  await page.waitToShow(NOTES[1]);
  return page;
}

async function hasNoNotes(page) {
  const { length } = await page.program.notes();
  return length === 0;
}

async function changedFunctions() {
  const page = await pages.open(product);
  await page.submit(ERRAND);
  const added = await page.waitToShow(ERRAND);
  await page.pressDelete(ERRAND);
  const deleted = (await page.waitToHide(ERRAND)) && (await poll(hasNoNotes.bind(undefined, page), 10_000));
  const fault = added ? "a deleted note stays" : "a new note is not on the page";
  return added && deleted ? "" : fault;
}

async function sortedWords(page) {
  const title = await page.tab.evaluate(readTitle);
  const words = (await page.text()).toLowerCase().split(" ").toSorted();
  return `${title} | ${words.join(" ")}`;
}

function readTitle() {
  return document.title;
}

async function hasWords(page, wanted) {
  return (await sortedWords(page)) === wanted;
}

async function changedText() {
  const wanted = await sortedWords(await openWithNotes(seed));
  const page = await openWithNotes(product);
  const isEqual = await poll(hasWords.bind(undefined, page, wanted), 10_000);
  return isEqual ? "" : `the words are "${await sortedWords(page)}", not "${wanted}"`;
}

async function absentStyleSheet() {
  const page = await pages.open(product);
  const rules = await page.help("ruleCount");
  return rules > 0 ? "" : "the page has no style sheet of its own";
}

async function overflowAt(page, width) {
  await page.tab.resize(width, 900);
  const content = await page.help("widthOfContent");
  return content > width ? `${content} px of content at ${width} px` : "";
}

async function horizontalScroll() {
  const page = await openWithNotes(product);
  const found = await Array.fromAsync(WIDTHS, overflowAt.bind(undefined, page));
  return found.filter(Boolean).join(", ");
}

function moveMouse(page, center) {
  return page.tab.send("Input.dispatchMouseEvent", { type: "mouseMoved", ...center });
}

async function useEachControl(page) {
  await page.submit(ERRAND);
  await page.waitToShow(ERRAND);
  await Array.fromAsync(await page.help("centersOfButtons"), moveMouse.bind(undefined, page));
  await page.twoFrames();
  await page.pressDelete(ERRAND);
  await poll(hasNoNotes.bind(undefined, page), 10_000);
  await page.twoFrames();
}

async function motionWith(value) {
  const media = [{ name: "prefers-reduced-motion", value }];
  const page = await pages.open(product, { script: MOTION_SCRIPT, media });
  await useEachControl(page);
  return recordedMotion(page);
}

async function ignoredPreference() {
  const usual = await motionWith("no-preference");
  const { moving } = await motionWith("reduce");
  const names = [...new Set(moving)].join(", ");
  const fault = names && `with reduced motion these still move: ${names}`;
  return usual.all.length === 0 ? "the page has no motion" : fault;
}

await checkAll({
  "routes": onProgram(recordedDifference),
  "functions": changedFunctions,
  "text-content": changedText,
  "own-style-sheet": absentStyleSheet,
  "no-horizontal-scroll": horizontalScroll,
  "reduced-motion": ignoredPreference,
  "old-tests": oldTests,
});
await pages.close();
