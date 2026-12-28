import { launchChrome, poll } from "../../green-web-app.oracle/lib/chrome.mjs";
import { callHelper, helperScript } from "./page-helpers.mjs";
import { startProgram } from "./program.mjs";

const LIMIT_MS = 10_000;

export class NotesPages {
  constructor(work) {
    this.work = work;
    this.programs = [];
    this.browser = launchChrome(work);
    this.browser.catch(ignoreUntilUse);
  }

  async open(folder, { notes = [], script = "", confirmed = true, media = [] } = {}) {
    const program = await startProgram(folder, this.work);
    this.programs.push(program);
    await program.addNotes(notes);
    const tab = await (await this.browser).newPage();
    await tab.send("Page.addScriptToEvaluateOnNewDocument", { source: helperScript(confirmed) + script });
    await tab.send("Emulation.setEmulatedMedia", { features: media });
    await tab.goto(program.url);
    return new NotesPage(tab, program);
  }

  async close() {
    await Promise.allSettled([this.browser.then(closeBrowser), ...this.programs.map(stopProgram)]);
  }
}

class NotesPage {
  constructor(tab, program) {
    this.tab = tab;
    this.program = program;
  }

  help(name, ...values) {
    return this.tab.evaluate(callHelper, name, ...values);
  }

  submit(text) {
    return this.help("sendForm", text);
  }

  async pressDelete(text) {
    const pressed = await poll(this.help.bind(this, "clickDelete", text), LIMIT_MS);
    if (!pressed) throw new Error(`the page has no button at the note "${text}"`);
    await this.twoFrames();
    return pressed;
  }

  twoFrames() {
    return this.tab.evaluate(nextFrame).then(this.tab.evaluate.bind(this.tab, nextFrame));
  }

  text() {
    return this.help("visibleText");
  }

  dialogsAsked() {
    return this.tab.evaluate(countDialogs);
  }

  async shows(text) {
    const shown = await this.text();
    return shown.includes(text);
  }

  async hides(text) {
    const shown = await this.text();
    return !shown.includes(text);
  }

  waitToShow(text) {
    return poll(this.shows.bind(this, text), LIMIT_MS);
  }

  waitToHide(text) {
    return poll(this.hides.bind(this, text), LIMIT_MS);
  }
}

function ignoreUntilUse() {}

function closeBrowser(browser) {
  return browser.close();
}

function stopProgram(program) {
  return program.stop();
}

function nextFrame() {
  return new Promise(requestAnimationFrame);
}

function countDialogs() {
  return window.dialogsAsked;
}
