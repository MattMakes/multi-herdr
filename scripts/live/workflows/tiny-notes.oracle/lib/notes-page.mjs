import { launchChrome, poll } from "../../green-web-app.oracle/lib/chrome.mjs";
import { startProgram } from "./program.mjs";

export class NotesPages {
  constructor(work) {
    this.work = work;
    this.programs = [];
  }

  async start() {
    this.browser = await launchChrome(this.work);
    return this;
  }

  async open(folder, { notes = [], script = "", confirmed = true, prepare = async () => {} } = {}) {
    const program = await startProgram(folder, this.work);
    this.programs.push(program);
    await program.add(...notes);
    const page = await this.browser.newPage();
    const source = `(${answerDialogs})(${confirmed});${script}`;
    await page.send("Page.addScriptToEvaluateOnNewDocument", { source });
    await prepare(page);
    await page.goto(program.url);
    return { program, page };
  }

  async close() {
    await this.browser.close();
    for (const program of this.programs) await program.stop();
  }
}

function answerDialogs(confirmed) {
  window.dialogsAsked = 0;
  window.alert = () => {
    window.dialogsAsked += 1;
  };
  window.confirm = () => {
    window.dialogsAsked += 1;
    return confirmed;
  };
}

export async function submitNote(page, text) {
  if (!(await page.evaluate(sendForm, text))) throw new Error("the page has no text field with a button");
}

function sendForm(text) {
  const field = document.querySelector("textarea, input:not([type]), input[type=text]");
  const buttons = [...document.querySelectorAll("button, input[type=submit]")];
  const isAfterField = (button) => field.compareDocumentPosition(button) & Node.DOCUMENT_POSITION_FOLLOWING;
  const button = field && (buttons.find((one) => one.form && one.form === field.form) ?? buttons.find(isAfterField));
  if (!button) return false;
  field.focus();
  field.value = text;
  field.dispatchEvent(new InputEvent("input", { bubbles: true }));
  button.click();
  return true;
}

export async function pressDelete(page, text) {
  const pressed = await poll(() => page.evaluate(clickDelete, text), 10_000);
  if (!pressed) throw new Error(`the page has no button at the note "${text}"`);
}

function clickDelete(text) {
  const holdsNote = (element) => element.textContent.includes(text) && element.querySelector("button");
  const item = [...document.body.querySelectorAll("*")].findLast(holdsNote);
  const buttons = [...(item?.querySelectorAll("button") ?? [])];
  const nameOf = (button) => `${button.ariaLabel ?? ""} ${button.title} ${button.textContent}`;
  const button = buttons.find((one) => /delete|remove/i.test(nameOf(one))) ?? buttons.at(-1);
  button?.click();
  return Boolean(button);
}

export function visibleText(page) {
  return page.evaluate(readVisibleText);
}

function readVisibleText() {
  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  const parts = [];
  while (walker.nextNode()) {
    const range = document.createRange();
    range.selectNodeContents(walker.currentNode);
    const { width, height, right, bottom } = range.getBoundingClientRect();
    const inPage = width > 1 && height > 1 && right + scrollX > 0 && bottom + scrollY > 0;
    const shown = walker.currentNode.parentElement.checkVisibility({ opacityProperty: true, visibilityProperty: true });
    if (inPage && shown) parts.push(walker.currentNode.data);
  }
  return parts.join(" ").replace(/\s+/g, " ").trim();
}

export function waitForText(page, isRight) {
  return poll(async () => isRight(await visibleText(page)), 10_000);
}
