import { mkdir } from "node:fs/promises";
import { join } from "node:path";
import { startApp } from "./app-server.mjs";
import { isEmpty, launchChrome, poll } from "./chrome.mjs";
import { check } from "./report.mjs";

export const MILK = "Oat milk";
export const BREAD = "Rye bread";
const FIELD = "New item";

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
    await Promise.allSettled([this.browser?.close(), this.app?.stop()]);
  }
}

function isCheckedState(property) {
  return property.name === "checked";
}

async function itemState(page, name) {
  const box = await page.controlNow("checkbox", name);
  if (!box) return "absent";
  const checked = box.properties.find(isCheckedState);
  return checked?.value.value === "true" ? "ticked" : "open";
}

async function difference(page, wanted) {
  const found = {};
  for (const name of Object.keys(wanted)) found[name] = await itemState(page, name);
  const [shown, expected] = [JSON.stringify(found), JSON.stringify(wanted)];
  return shown === expected ? "" : `the page shows ${shown}, not ${expected}`;
}

export function expectItems(page, wanted, limitMs = 10_000) {
  return poll(difference.bind(undefined, page, wanted), limitMs, isEmpty);
}

async function differenceAfterReload(page, url, wanted) {
  await page.goto(url);
  return expectItems(page, wanted, 1_000);
}

export function expectAfterReload(page, url, wanted) {
  return poll(differenceAfterReload.bind(undefined, page, url, wanted), 10_000, isEmpty);
}

async function textOfField(page) {
  const field = await page.controlNow("textbox", FIELD);
  return field?.value?.value ?? "";
}

export async function addItem(page, name) {
  await poll(textOfField.bind(undefined, page), 10_000, isEmpty);
  await page.type(FIELD, name);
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

async function findWhenOpen(opened, find, shopping) {
  await opened;
  return find(shopping);
}

export async function checkShopping(shopping, last) {
  const opened = shopping.open();
  const steps = [
    { name: "add", find: addTwo },
    { name: "tick", find: tickMilk },
    { name: "remove", find: removeBread },
    last,
  ];
  try {
    for (const { name, find } of steps) await check(name, findWhenOpen.bind(undefined, opened, find, shopping));
  } finally {
    await shopping.close();
  }
}
