import { poll } from "../../green-web-app.oracle/lib/chrome.mjs";
import { NotesPages } from "../lib/notes-page.mjs";
import { checkAll, folders, oldTests } from "../lib/oracle.mjs";

const MILK = "Buy milk";
const CONTROLS = ["textbox", "button"];
const FEWEST_CONTROLS = 3;
const WORD = /\p{L}{3}/u;
const pages = new NotesPages(folders.work);

async function hiddenNewNote() {
  const page = await pages.open(folders.product);
  await page.submit(MILK);
  return (await page.waitToShow(MILK)) ? "" : "a new note is not on the page before a reload";
}

async function hasAnswered(page, before) {
  const asked = await page.dialogsAsked();
  return asked > 0 || (await page.text()) !== before;
}

async function hasNoNote(page) {
  const { length } = await page.program.notes();
  return length === 0;
}

async function hasNote(page) {
  const { length } = await page.program.notes();
  return length === 1;
}

async function bringBack(page) {
  const pressed = await page.help("clickUndo");
  const isBack = pressed && (await poll(hasNote.bind(undefined, page), 10_000));
  const fault = pressed ? "the way back does not bring the note back" : "1 press deletes a note, with no question and no way back";
  return isBack ? "" : fault;
}

async function finalDelete() {
  const page = await pages.open(folders.product, { notes: [MILK], confirmed: false });
  await page.waitToShow(MILK);
  const before = await page.text();
  await page.pressDelete(MILK);
  const answered = await poll(hasAnswered.bind(undefined, page, before), 10_000);
  const isGone = answered && (await poll(hasNoNote.bind(undefined, page), 1_500));
  const fault = answered ? "" : "the button of a note does nothing";
  return isGone ? bringBack(page) : fault;
}

function isControl({ ignored, role }) {
  return !ignored && CONTROLS.includes(role.value);
}

function hasNoWord({ name }) {
  return !WORD.test(name.value);
}

function describeControl({ role, name }) {
  return `a ${role.value} has the name "${name.value}"`;
}

async function unclearNames() {
  const page = await pages.open(folders.product, { notes: [MILK] });
  await page.waitToShow(MILK);
  const { nodes } = await page.tab.send("Accessibility.getFullAXTree");
  const controls = nodes.filter(isControl);
  const unclear = controls.filter(hasNoWord).map(describeControl).join(", ");
  return controls.length < FEWEST_CONTROLS ? `the page has ${controls.length} controls` : unclear;
}

async function tellsAboutEmptyNote(page, before) {
  const refused = await page.help("refusesEmptyField");
  return refused || (await page.text()) !== before;
}

async function silentEmptyNote() {
  const page = await pages.open(folders.product);
  const before = await page.text();
  await page.submit("");
  const told = await poll(tellsAboutEmptyNote.bind(undefined, page, before), 5_000);
  return told ? "" : "the page says nothing after an empty note";
}

await checkAll({
  "new-note-appears": hiddenNewNote,
  "delete-has-a-way-back": finalDelete,
  "controls-have-names": unclearNames,
  "empty-note-is-answered": silentEmptyNote,
  "old-tests": oldTests,
});
await pages.close();
