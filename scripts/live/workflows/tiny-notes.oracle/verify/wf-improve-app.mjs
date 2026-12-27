import { poll } from "../../green-web-app.oracle/lib/chrome.mjs";
import { NotesPages, pressDelete, submitNote, visibleText, waitForText } from "../lib/notes-page.mjs";
import { oracle } from "../lib/oracle.mjs";

const MILK = "Buy milk";
const WORD = /\p{L}{3}/u;
const pages = new NotesPages(oracle.work).start();
const open = async (options) => (await pages).open(oracle.product, options);

async function newNoteIsHidden() {
  const { page } = await open();
  await submitNote(page, MILK);
  return (await waitForText(page, (text) => text.includes(MILK))) ? "" : "a new note is not on the page before a reload";
}

function pressUndo() {
  const nameOf = (button) => `${button.ariaLabel ?? ""} ${button.textContent}`;
  const undo = [...document.querySelectorAll("button, a")].find((one) => /undo|restore|bring back/i.test(nameOf(one)));
  undo?.click();
  return Boolean(undo);
}

async function deleteIsFinal() {
  const { page, program } = await open({ notes: [MILK], confirmed: false });
  await waitForText(page, (text) => text.includes(MILK));
  const before = await visibleText(page);
  await pressDelete(page, MILK);
  const dialogs = () => page.evaluate(() => window.dialogsAsked);
  const answered = await poll(async () => (await dialogs()) || (await visibleText(page)) !== before, 10_000);
  if (!answered) return "the button of a note does nothing";
  const isKept = async () => (await program.notes()).length === 1;
  const isGone = await poll(async () => !(await isKept()), 1_500);
  if (!isGone) return "";
  if (!(await page.evaluate(pressUndo))) return "1 press deletes a note, with no question and no way back";
  return (await poll(isKept, 10_000)) ? "" : "the way back does not bring the note back";
}

async function unclearNames() {
  const { page } = await open({ notes: [MILK] });
  await waitForText(page, (text) => text.includes(MILK));
  const { nodes } = await page.send("Accessibility.getFullAXTree");
  const controls = nodes.filter(({ ignored, role }) => !ignored && ["textbox", "button"].includes(role.value));
  const unclear = controls.filter(({ name }) => !WORD.test(name.value));
  if (controls.length < 3) return `the page has ${controls.length} controls`;
  return unclear.map(({ role, name }) => `a ${role.value} has the name "${name.value}"`).join(", ");
}

function refusesEmptyField() {
  const field = document.querySelector("textarea, input:not([type]), input[type=text]");
  const button = field.form?.querySelector("button, input[type=submit]");
  const browserTells = field.matches(":invalid") && !field.form?.noValidate;
  return browserTells || Boolean(button?.disabled) || window.dialogsAsked > 0;
}

async function emptyNoteIsSilent() {
  const { page } = await open();
  const before = await visibleText(page);
  await submitNote(page, "");
  const told = async () => (await page.evaluate(refusesEmptyField)) || (await visibleText(page)) !== before;
  return (await poll(told, 5_000)) ? "" : "the page says nothing after an empty note";
}

try {
  await oracle.check("new-note-appears", newNoteIsHidden);
  await oracle.check("delete-has-a-way-back", deleteIsFinal);
  await oracle.check("controls-have-names", unclearNames);
  await oracle.check("empty-note-is-answered", emptyNoteIsSilent);
  await oracle.checkOldTests();
} finally {
  await (await pages).close();
}
oracle.finish();
