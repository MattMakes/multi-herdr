import { mkdir } from "node:fs/promises";
import { join } from "node:path";
import { startApp } from "./app-server.mjs";
import { launchChrome, poll } from "./chrome.mjs";
import { check } from "./report.mjs";

export const MILK = "Oat milk";
export const BREAD = "Rye bread";

export class Shopping {
  constructor(project, work) {
    this.project = project;
    this.work = work;
    this.data = join(work, "data");
  }

  async open() {
    await mkdir(this.data, { recursive: true });
    this.app = await startApp(this.project, this.data);
    this.browser = await launchChrome(this.work);
    this.page = await this.visit();
  }

  async visit() {
    const page = await this.browser.newPage();
    await page.goto(this.app.url);
    return page;
  }

  async restart() {
    await this.app.stop();
    this.app = await startApp(this.project, this.data);
  }

  async close() {
    await this.browser?.close();
    await this.app?.stop();
  }
}

async function itemState(page, name) {
  const box = await page.controlNow("checkbox", name);
  if (!box) return "absent";
  const checked = box.properties.find((property) => property.name === "checked");
  return checked?.value.value === "true" ? "ticked" : "open";
}

async function difference(page, wanted) {
  const found = {};
  for (const name of Object.keys(wanted)) found[name] = await itemState(page, name);
  const [shown, expected] = [JSON.stringify(found), JSON.stringify(wanted)];
  return shown === expected ? "" : `the page shows ${shown}, not ${expected}`;
}

export async function expectItems(page, wanted) {
  let found;
  await poll(async () => {
    found = await difference(page, wanted);
    return !found;
  }, 10_000);
  return found;
}

export async function expectAfterReload(page, url, wanted) {
  let found;
  await poll(async () => {
    await page.goto(url);
    found = await poll(async () => !(await difference(page, wanted)), 1_000);
    return found;
  }, 10_000);
  return found ? "" : difference(page, wanted);
}

export async function addItem(page, name) {
  await page.type("New item", name);
  await page.press("button", "Add item");
}

async function addTwo({ page }) {
  await addItem(page, MILK);
  const first = await expectItems(page, { [MILK]: "open" });
  await addItem(page, BREAD);
  return first || expectItems(page, { [MILK]: "open", [BREAD]: "open" });
}

async function expectSaved(shopping, wanted) {
  const shown = await expectItems(shopping.page, wanted);
  return shown || expectAfterReload(await shopping.visit(), shopping.app.url, wanted);
}

async function tickMilk(shopping) {
  await shopping.page.press("checkbox", MILK);
  return expectSaved(shopping, { [MILK]: "ticked", [BREAD]: "open" });
}

async function removeBread(shopping) {
  await shopping.page.press("button", `Remove ${BREAD}`);
  return expectSaved(shopping, { [MILK]: "ticked", [BREAD]: "absent" });
}

export async function checkShopping(shopping, last) {
  const opened = shopping.open();
  const step = (find) => () => opened.then(() => find(shopping));
  try {
    await check("add", step(addTwo));
    await check("tick", step(tickMilk));
    await check("remove", step(removeBread));
    await check(last.name, step(last.find));
  } finally {
    await shopping.close();
  }
}
